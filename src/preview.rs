//! Playing the edit. Sound is the clock: the picture always follows what is being heard, so they
//! can't drift apart. Drawing happens away from the interface, which never waits for it.

use crate::audio::{Samples, Shelf};
use crate::media::Frame;
use crate::project::Project;
use crate::render::Renderer;
use rune::Pixels;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

const RATE: f64 = 48_000.0;
/// Long side of the preview picture.
pub const LONG: f64 = 960.0;

#[derive(Default)]
struct Shared {
    /// What to show, replaced whole on every edit.
    project: Mutex<Arc<Project>>,
    /// Bumped on every edit or jump, so the worker knows to redraw.
    version: AtomicU64,
    /// Where playback is, in sound frames.
    at: AtomicU64,
    playing: AtomicBool,
    looped_end: AtomicU64,
    sound: Mutex<Samples>,
    /// A sound being tried out, and how far through it is.
    trying: Mutex<Option<(Samples, usize)>>,
    wake: Condvar,
    asleep: Mutex<()>,
    closed: AtomicBool,
    /// Play without being heard, while a voice is recorded.
    muted: AtomicBool,
    boxes: Mutex<Vec<(u64, [f32; 4])>>,
    mixing: AtomicBool,
    /// The last edit or jump that has been drawn, and that has its sound.
    drawn: AtomicU64,
    mixed: AtomicU64,
}

pub struct Player {
    shared: Arc<Shared>,
    pub pixels: Pixels,
    device: Option<rune::AudioOutput>,
    /// Without sound hardware, a plain timer drives playback.
    timer: Arc<AtomicBool>,
    live: bool,
    /// Nobody looks at the picture, so none is made.
    unseen: bool,
}

impl Player {
    /// `live` starts the background threads; tests and pictures of the interface draw directly.
    pub fn new(live: bool) -> Player {
        let shared = Arc::new(Shared::default());
        let pixels = Pixels::new();
        let mut p = Player { shared, pixels, device: None, timer: Arc::default(), live, unseen: false };
        if live { p.start(); }
        p
    }
    /// Only remembers what is shown and where, for editing without an interface.
    pub fn unseen() -> Player {
        let mut p = Player::new(false);
        p.unseen = true;
        p
    }

    fn start(&mut self) {
        let (s, px) = (self.shared.clone(), self.pixels.clone());
        std::thread::Builder::new().name("preview".into()).spawn(move || draw_loop(&s, &px)).expect("thread");
        let s = self.shared.clone();
        std::thread::Builder::new().name("mixer".into()).spawn(move || mix_loop(&s)).expect("thread");

        let s = self.shared.clone();
        let spec = rune::AudioOutputSpec::new(rune::SampleFormat::F32, RATE as u32, 2)
            .app_name("Edithelp")
            .on_render(move |out, _| { s.fill(out); out.len() / 2 });
        match rune::AudioOutput::open(spec) {
            Ok(d) => { d.play(); self.device = Some(d); }
            Err(_) => {
                self.timer.store(true, Ordering::Relaxed);
                let (s, on) = (self.shared.clone(), self.timer.clone());
                std::thread::spawn(move || {
                    let mut quiet = vec![0.0; 960];
                    while on.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                        s.fill(&mut quiet);
                    }
                });
            }
        }
    }

    pub fn show(&self, p: &Project) {
        *lock(&self.shared.project) = Arc::new(p.clone());
        let end = (p.len() * RATE) as u64;
        self.shared.looped_end.store(end, Ordering::Relaxed);
        if self.shared.at.load(Ordering::Relaxed) > end { self.shared.at.store(end, Ordering::Relaxed); }
        self.poke();
        if !self.live && !self.unseen { self.draw_now(); }
    }

    fn poke(&self) {
        self.shared.version.fetch_add(1, Ordering::Release);
        let _g = lock(&self.shared.asleep);
        self.shared.wake.notify_all();
    }

    /// Draw on this thread, for pictures of the interface and tests.
    pub fn draw_now(&self) {
        let p = lock(&self.shared.project).clone();
        let (w, h) = Renderer::preview_size(p.shape, LONG);
        let mut r = Renderer::new(w, h);
        let f = r.frame(&p, self.time());
        *lock(&self.shared.boxes) = r.boxes().to_vec();
        self.pixels.replace(f.w as u32, f.h as u32, f.data);
    }

    pub fn time(&self) -> f64 {
        self.shared.at.load(Ordering::Relaxed) as f64 / RATE
    }
    pub fn seek(&self, t: f64) {
        let end = self.shared.looped_end.load(Ordering::Relaxed);
        self.shared.at.store(((t.max(0.0) * RATE) as u64).min(end), Ordering::Relaxed);
        self.poke();
        if !self.live && !self.unseen { self.draw_now(); }
    }
    pub fn playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }
    pub fn play(&self) {
        let end = self.shared.looped_end.load(Ordering::Relaxed);
        if end == 0 { return; }
        if self.shared.at.load(Ordering::Relaxed) + 2400 >= end { self.shared.at.store(0, Ordering::Relaxed); }
        self.shared.playing.store(true, Ordering::Relaxed);
        self.poke();
    }
    pub fn pause(&self) {
        self.shared.playing.store(false, Ordering::Relaxed);
        self.poke();
    }
    /// Hear one sound without adding it.
    pub fn try_sound(&self, s: Option<Samples>) {
        *lock(&self.shared.trying) = s.map(|s| (s, 0));
    }
    pub fn mute(&self, on: bool) { self.shared.muted.store(on, Ordering::Relaxed); }
    pub fn trying(&self) -> bool {
        lock(&self.shared.trying).is_some()
    }
    pub fn boxes(&self) -> Vec<(u64, [f32; 4])> {
        lock(&self.shared.boxes).clone()
    }
    /// The picture is of the moment asked for, not one from before.
    pub fn fresh(&self) -> bool { !self.live || self.shared.drawn.load(Ordering::Acquire) == self.shared.version.load(Ordering::Acquire) }
    /// The sound is ready to play.
    pub fn ready(&self) -> bool { !self.live || self.shared.mixed.load(Ordering::Acquire) == self.shared.version.load(Ordering::Acquire) }
    pub fn mixing(&self) -> bool {
        self.shared.mixing.load(Ordering::Relaxed)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Release);
        self.timer.store(false, Ordering::Relaxed);
        self.poke();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// Called by the sound device for its next few milliseconds.
    fn fill(&self, out: &mut [f32]) {
        let n = (out.len() / 2) as u64;
        out.fill(0.0);
        if self.playing.load(Ordering::Relaxed) {
            let at = self.at.load(Ordering::Relaxed);
            let end = self.looped_end.load(Ordering::Relaxed);
            // Never wait here: a moment of silence is better than a stutter.
            if !self.muted.load(Ordering::Relaxed) && let Ok(s) = self.sound.try_lock() {
                let from = at as usize * 2;
                if let Some(src) = s.get(from..) {
                    let k = src.len().min(out.len());
                    out[..k].copy_from_slice(&src[..k]);
                }
            }
            // Only move on if nobody jumped meanwhile.
            let next = (at + n).min(end);
            let _ = self.at.compare_exchange(at, next, Ordering::Relaxed, Ordering::Relaxed);
            if next >= end { self.playing.store(false, Ordering::Relaxed); }
        }
        if let Ok(mut t) = self.trying.try_lock()
            && let Some((s, pos)) = t.as_mut()
        {
            for v in out.iter_mut() {
                *v = (*v * 0.5 + s.get(*pos).copied().unwrap_or(0.0)).clamp(-1.0, 1.0);
                *pos += 1;
            }
            if *pos >= s.len() { *t = None; }
        }
    }

    fn sleep(&self, seen: u64, ms: u64) {
        let g = lock(&self.asleep);
        if self.version.load(Ordering::Acquire) == seen && !self.closed.load(Ordering::Acquire) {
            let _ = self.wake.wait_timeout(g, std::time::Duration::from_millis(ms));
        }
    }
}

fn draw_loop(s: &Shared, pixels: &Pixels) {
    let mut r = Renderer::new(2, 2);
    let mut drawn = (u64::MAX, u64::MAX);
    while !s.closed.load(Ordering::Acquire) {
        let version = s.version.load(Ordering::Acquire);
        let frame = (s.at.load(Ordering::Relaxed) as f64 / RATE * crate::project::FPS + 1e-3) as u64;
        if (version, frame) == drawn {
            s.sleep(version, if s.playing.load(Ordering::Relaxed) { 4 } else { 500 });
            continue;
        }
        let p = lock(&s.project).clone();
        let (w, h) = Renderer::preview_size(p.shape, LONG);
        r.resize(w, h);
        let f: Frame = r.frame(&p, frame as f64 / crate::project::FPS);
        *lock(&s.boxes) = r.boxes().to_vec();
        pixels.replace(f.w as u32, f.h as u32, f.data);
        s.drawn.store(version, Ordering::Release);
        drawn = (version, frame);
    }
}

fn mix_loop(s: &Shared) {
    let mut shelf = Shelf::default();
    let mut done: Option<Arc<Project>> = None;
    let mut seen = u64::MAX;
    while !s.closed.load(Ordering::Acquire) {
        let version = s.version.load(Ordering::Acquire);
        if version == seen { s.sleep(version, 500); continue; }
        seen = version;
        let p = lock(&s.project).clone();
        // Words and colours don't change the sound.
        if done.as_ref().is_some_and(|d| d.clips == p.clips && d.sounds == p.sounds) { s.mixed.store(version, Ordering::Release); continue; }
        s.mixing.store(true, Ordering::Relaxed);
        let m = Arc::new(shelf.mix(&p, false));
        *lock(&s.sound) = m;
        s.mixing.store(false, Ordering::Relaxed);
        s.mixed.store(version, Ordering::Release);
        done = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Clip, Shape};

    #[test]
    fn sound_drives_the_clock_and_stops_at_the_end() {
        let p = Player::new(false);
        let mut project = Project::new("t", Shape::Tall);
        project.clips.push(Clip { to: 0.05, source_len: 0.05, ..Default::default() });
        *lock(&p.shared.project) = Arc::new(project);
        p.shared.looped_end.store(2400, Ordering::Relaxed);
        p.play();
        let mut out = vec![0.0; 1920];
        p.shared.fill(&mut out);
        assert!((p.time() - 0.02).abs() < 1e-6 && p.playing());
        for _ in 0..3 { p.shared.fill(&mut out); }
        assert!((p.time() - 0.05).abs() < 1e-6 && !p.playing());
        p.play();
        assert_eq!(p.time(), 0.0, "playing again starts over");
    }

    #[test]
    fn a_muted_video_still_moves() {
        let p = Player::new(false);
        *lock(&p.shared.sound) = Arc::new(vec![0.5; 9600]);
        p.shared.looped_end.store(4800, Ordering::Relaxed);
        p.mute(true);
        p.play();
        let mut out = vec![0.0; 960];
        p.shared.fill(&mut out);
        assert!(out.iter().all(|v| *v == 0.0) && p.time() > 0.0);
        p.mute(false);
        p.shared.fill(&mut out);
        assert!(out.iter().all(|v| *v == 0.5));
    }

    #[test]
    fn trying_a_sound_plays_it_once() {
        let p = Player::new(false);
        p.try_sound(Some(Arc::new(vec![0.5; 1000])));
        let mut out = vec![0.0; 800];
        p.shared.fill(&mut out);
        assert!(out.iter().all(|v| *v == 0.5) && p.trying());
        p.shared.fill(&mut out);
        assert!(out[199] == 0.5 && out[200] == 0.0 && !p.trying());
    }
}
