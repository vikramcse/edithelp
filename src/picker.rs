//! Choosing a part of a YouTube video by watching it: a light copy plays straight from YouTube, and
//! small pictures show the whole of it. The part itself is only fetched, in full quality, at the end.

use super::*;
use crate::youtube::Video;

/// The "From YouTube" box.
pub struct Tube {
    pub open: bool,
    pub link: TextEdit,
    pub video: Option<Video>,
    pub error: Option<String>,
    /// What is happening right now, in words.
    pub working: Option<&'static str>,
    /// Small pictures of the whole video, one every `every` seconds.
    pub pictures: Vec<Pixels>,
    pub every: f64,
    /// The part wanted, in seconds.
    pub from: f64,
    pub to: f64,
    /// The window for choosing it, while it is open.
    pub pick: Option<Pick>,
    stop: Arc<AtomicBool>,
    no: u64,
}

impl Default for Tube {
    fn default() -> Self {
        Tube { open: false, link: TextEdit::new(""), video: None, error: None, working: None, pictures: Vec::new(), every: 1.0, from: 0.0, to: 0.0, pick: None, stop: Arc::default(), no: 0 }
    }
}

pub struct Pick {
    /// None until YouTube's light copy has answered, and for good if it can't be watched.
    pub player: Option<Player>,
    /// The moment on screen, in seconds of the whole video.
    pub at: f64,
    /// What the close-up strip shows.
    pub view: (f64, f64),
    /// The stretch the player has. Its sound is fetched in one go, so it is kept short.
    loaded: (f64, f64),
    /// Play as soon as the sound is here.
    pub waiting: bool,
    going: bool,
    /// Where to stop, when only the chosen part is played.
    until: Option<f64>,
    /// Jumping about: show the small picture until the real one is here.
    pub far: bool,
    grab: (f64, f64),
}

/// The longest stretch the player holds.
const STRETCH: f64 = 120.0;
/// The shortest part that can be chosen.
const SHORTEST: f64 = 0.5;

impl Pick {
    pub fn playing(&self) -> bool { self.waiting || self.going }
    /// The real picture of this moment, once it is here.
    pub fn picture(&self) -> Option<&Pixels> { self.player.as_ref().filter(|p| !self.far || p.fresh()).map(|p| &p.pixels) }

    fn load(&mut self, v: &Video, from: f64) {
        let Some(p) = &self.player else { return };
        self.loaded = (from, (from + STRETCH).min(v.secs));
        let shape = if v.aspect < 0.9 { Shape::Tall } else if v.aspect < 1.2 { Shape::Square } else { Shape::Wide };
        let mut show = Project::new("", shape);
        show.clips.push(Clip {
            path: v.stream.clone().unwrap_or_default().into(), media: Media::Video, width: (v.aspect * 360.0) as u32, height: 360, has_audio: true,
            // Said to be long, so that only this stretch of the sound is fetched.
            source_len: v.secs.max(3600.0), from: self.loaded.0, to: self.loaded.1, fit: Fit::Black, ..Default::default()
        });
        p.show(&show);
    }
    fn go(&mut self, v: &Video, t: f64) {
        self.at = t.clamp(0.0, v.secs);
        if self.player.is_none() { return; }
        let (a, b) = self.loaded;
        if self.at < a || (self.at > b - 0.1 && b < v.secs) { self.load(v, (self.at - 20.0).max(0.0)); }
        if let Some(p) = &self.player { p.seek(self.at - self.loaded.0); }
    }
}

impl Tube {
    /// The small picture nearest to a moment.
    pub fn picture(&self, t: f64) -> Option<&Pixels> { self.pictures.get(((t / self.every) as usize).min(self.pictures.len().saturating_sub(1))) }
    /// Something is moving, so keep drawing.
    pub fn restless(&self) -> bool { self.pick.as_ref().is_some_and(|p| p.playing() || p.player.as_ref().is_some_and(|q| !q.fresh())) }
    pub fn playing(&self) -> bool { self.pick.as_ref().is_some_and(Pick::playing) }
    /// The close-up shows the chosen part with room on both sides to make it longer.
    fn frame(&mut self) {
        let (Some(v), Some(p)) = (&self.video, &mut self.pick) else { return };
        let len = ((self.to - self.from) * 2.2).max(12.0).min(v.secs);
        let a = ((self.from + self.to - len) / 2.0).clamp(0.0, (v.secs - len).max(0.0));
        p.view = (a, a + len);
    }
}

impl Ed {
    pub fn tube_look(&mut self) {
        if self.tube.working.is_some() { return; }
        self.tube_forget();
        let Some((id, from)) = youtube::link(&self.tube.link.text) else {
            self.tube.error = Some("That isn't a link to a YouTube video. In YouTube, press Share, then Copy link, and paste it here.".into());
            return;
        };
        self.tube.from = from;
        let tools = self.data.join("tools");
        self.tube.working = Some(if youtube::ready(&tools) { "Finding the video…" } else { "Getting ready for YouTube. This happens once and takes a minute or two…" });
        let (no, stop) = self.tube_job();
        self.job(move || Done::Tube(no, youtube::look(&tools, &id, &stop)));
    }
    fn tube_job(&mut self) -> (u64, Arc<AtomicBool>) {
        self.tube.no += 1;
        self.tube.stop = Arc::default();
        (self.tube.no, self.tube.stop.clone())
    }
    /// Ready for another link.
    pub fn tube_forget(&mut self) {
        let t = &mut self.tube;
        (t.video, t.error, t.pick, t.pictures) = (None, None, None, Vec::new());
    }
    pub(super) fn tube_found(&mut self, no: u64, r: Result<Video, String>) {
        if no != self.tube.no { return; }
        self.tube.working = None;
        match r {
            Err(e) => self.tube.error = Some(e),
            Ok(v) => {
                let from = if self.tube.from < v.secs - 0.5 { self.tube.from } else { 0.0 };
                self.tube.from = from;
                self.tube.to = if v.secs - from < 60.0 { v.secs } else { from + 15.0 };
                self.tube_keep(v);
                // Never in the way of something else: opening it would end a recording, say. The
                // button for it is there afterwards.
                if self.home || self.take.is_some() || self.saving.is_some() { if !self.home { self.say("The YouTube video is ready. Press Choose a part."); } }
                else { self.tube_pick(); }
            }
        }
    }
    /// Open the window for choosing a part, and get its pictures.
    pub fn tube_show(&mut self, v: Video) {
        self.tube_keep(v);
        self.tube_pick();
    }
    fn tube_keep(&mut self, v: Video) {
        self.tube.video = Some(v.clone());
        let folder = self.data.join("youtube");
        self.job(move || { let (every, all) = youtube::pictures(&v, &folder); Done::Pictures(v.id, every, all) });
    }
    /// Choose a part of the video already found.
    pub fn tube_pick(&mut self) {
        let Some(v) = self.tube.video.clone() else { return };
        self.player.pause();
        self.tube.error = None;
        self.tube.pick = Some(Pick { player: None, at: self.tube.from, view: (0.0, 1.0), loaded: (0.0, 0.0), waiting: false, going: false, until: None, far: true, grab: (0.0, 0.0) });
        self.tube.frame();
        let Some(s) = v.stream.clone() else { return };
        // It may refuse, and then the small pictures have to do.
        self.job(move || Done::Watchable(v.id, media::probe(Path::new(&s)).is_ok_and(|i| i.media == Some(Media::Video))));
    }
    pub(super) fn tube_watchable(&mut self, id: &str, yes: bool) {
        let live = self.live;
        let (Some(v), Some(p)) = (self.tube.video.as_ref().filter(|v| v.id == id), &mut self.tube.pick) else { return };
        if !yes || p.player.is_some() { return; }
        p.player = Some(Player::new(live));
        p.load(v, (p.at - 20.0).max(0.0));
        p.go(v, p.at);
    }
    pub(super) fn tube_pictures(&mut self, id: &str, every: f64, all: Vec<Frame>) {
        if self.tube.video.as_ref().is_none_or(|v| v.id != id) { return; }
        self.tube.every = every;
        self.tube.pictures = all.into_iter().map(|f| Pixels::from_rgba(f.w as u32, f.h as u32, f.data)).collect();
    }
    /// Close the window. What is being fetched stops too.
    pub fn tube_leave(&mut self) {
        if self.tube.working.is_some() { self.tube_stop(); }
        self.tube.pick = None;
    }

    fn tube_with(&mut self, f: impl FnOnce(&mut Pick, &Video)) { if let (Some(v), Some(p)) = (&self.tube.video, &mut self.tube.pick) { f(p, v); } }

    /// Go to a moment. Keeps playing if it was.
    pub fn tube_seek(&mut self, t: f64) {
        self.tube_with(|p, v| {
            let on = p.playing();
            if let Some(q) = &p.player { q.pause(); }
            (p.going, p.waiting, p.until, p.far) = (false, on, None, true);
            p.go(v, t);
        });
    }
    /// Take the part, as long as it is, to where a moment was clicked.
    pub fn tube_move(&mut self, t: f64) {
        let Some(v) = &self.tube.video else { return };
        let len = self.tube.to - self.tube.from;
        self.tube.from = t.clamp(0.0, (v.secs - len).max(0.0));
        self.tube.to = self.tube.from + len;
        self.tube.frame();
        self.tube_seek(self.tube.from);
    }
    pub fn tube_play(&mut self) {
        let from = self.tube.from;
        self.tube_with(|p, v| {
            if p.playing() {
                if let Some(q) = &p.player { q.pause(); }
                (p.going, p.waiting, p.until) = (false, false, None);
            } else if p.player.is_some() {
                if p.at > v.secs - 0.2 { p.go(v, from); }
                p.waiting = true;
            }
        });
    }
    /// Play only the chosen part.
    pub fn tube_try(&mut self) {
        let (a, b) = (self.tube.from, self.tube.to);
        self.tube_seek(a);
        self.tube.frame();
        self.tube_with(|p, _| if p.player.is_some() { p.waiting = true; p.until = Some(b); });
    }
    /// Start or end the part at the moment on screen.
    pub fn tube_mark(&mut self, start: bool) {
        let (Some(secs), Some(at)) = (self.tube.video.as_ref().map(|v| v.secs), self.tube.pick.as_ref().map(|p| p.at)) else { return };
        let t = &mut self.tube;
        if start {
            t.from = at.min(secs - SHORTEST).max(0.0);
            if t.to < t.from + SHORTEST { t.to = (t.from + 15.0).min(secs); }
            t.to = t.to.min(t.from + youtube::LONGEST);
        } else {
            t.to = at.max(SHORTEST).min(secs);
            if t.from > t.to - SHORTEST { t.from = (t.to - 15.0).max(0.0); }
            t.from = t.from.max(t.to - youtube::LONGEST);
        }
        t.frame();
    }
    /// An end of the part is being dragged. `by` is seconds since it was picked up.
    pub fn tube_drag(&mut self, start: bool, phase: rune::Phase, by: f64) {
        let t = &mut self.tube;
        let (Some(v), Some(p)) = (&t.video, &mut t.pick) else { return };
        match phase {
            rune::Phase::Down => {
                p.grab = (t.from, t.to);
                if let Some(q) = &p.player { q.pause(); }
                (p.going, p.waiting, p.until) = (false, false, None);
            }
            rune::Phase::Move => {
                let (a, b) = p.grab;
                if start { t.from = (a + by).max(p.view.0).max(b - youtube::LONGEST).min(b - SHORTEST).max(0.0); }
                else { t.to = (b + by).min(p.view.1).min(a + youtube::LONGEST).max(a + SHORTEST).min(v.secs); }
                // The exact picture being cut at.
                p.far = false;
                p.go(v, if start { t.from } else { t.to });
            }
            rune::Phase::Up => t.frame(),
        }
    }

    pub(super) fn tube_tick(&mut self) -> bool {
        let (Some(v), Some(p)) = (&self.tube.video, &mut self.tube.pick) else { return false };
        let Some(q) = &p.player else { return false };
        if p.waiting {
            if !q.ready() { return false; }
            q.play();
            (p.waiting, p.going) = (false, true);
            return true;
        }
        if !p.going { return false; }
        p.at = p.loaded.0 + q.time();
        p.far = false;
        if p.until.is_some_and(|u| p.at >= u) {
            q.pause();
            (p.going, p.until) = (false, None);
        } else if !q.playing() {
            // The end of this stretch, or of the video.
            p.going = false;
            if p.loaded.1 < v.secs - 0.1 { p.waiting = true; let t = p.loaded.1; p.go(v, t); }
        }
        // The close-up turns its page to follow.
        let (a, b) = p.view;
        if p.at > b && b < v.secs { let len = b - a; let to = (p.at + len).min(v.secs); p.view = (to - len, to); }
        true
    }

    pub fn tube_get(&mut self, sound: bool) {
        if self.tube.working.is_some() || (sound && self.need_video()) { return; }
        let Some(v) = self.tube.video.clone() else { return };
        if self.tube.playing() { self.tube_play(); }
        let (from, to) = (self.tube.from, self.tube.to);
        self.tube.error = None;
        self.tube.working = Some(if sound { "Getting the sound…" } else { "Getting the clip in full quality…" });
        let (no, stop) = self.tube_job();
        let (tools, folder) = (self.data.join("tools"), self.data.join("youtube"));
        self.job(move || {
            let result = youtube::fetch(&tools, &folder, &v, from, to, sound, &stop).and_then(|p| media::probe(&p).map(|i| (p, i)));
            Done::Tubed { no, video: v, sound, result }
        });
    }
    pub fn tube_stop(&mut self) {
        self.tube.stop.store(true, Ordering::Relaxed);
        self.tube.no += 1;
        self.tube.working = None;
    }
    /// Whether an answer is the one being waited for.
    pub(super) fn tube_answer(&mut self, no: u64) -> bool {
        if no != self.tube.no { return false; }
        self.tube.working = None;
        true
    }
}
