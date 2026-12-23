//! Mixes everything you hear into one stereo track, and finds the quiet parts of speech.

use crate::media::{RATE, decode_audio};
use crate::project::{Project, Sound, SoundKind};
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub type Samples = Arc<Vec<f32>>;

/// Decoded sound, kept so moving things around doesn't read files again.
#[derive(Default)]
pub struct Shelf {
    kept: HashMap<String, Samples>,
}

/// Files up to this long are decoded whole, so trimming them is instant.
const WHOLE: f64 = 600.0;

#[derive(Clone)]
struct Need { key: String, path: String, from: f64, len: f64, speed: f64 }

fn clip_need(c: &crate::project::Clip) -> (Need, f64) {
    let path = c.path.to_string_lossy().into_owned();
    let (from, len) = if c.source_len <= WHOLE { (0.0, c.source_len + 1.0) } else { (c.from, c.to - c.from) };
    let key = if c.source_len <= WHOLE { format!("{path}|{:.4}", c.speed) } else { format!("{path}|{:.4}|{from:.3}|{len:.3}", c.speed) };
    (Need { key, path, from, len, speed: c.speed }, (c.from - from) / c.speed)
}

fn sound_need(s: &Sound) -> Need {
    Need { key: s.source.clone(), path: s.source.clone(), from: 0.0, len: 3600.0, speed: 1.0 }
}

impl Shelf {
    fn load(&mut self, needs: Vec<Need>) {
        let keys: std::collections::HashSet<_> = needs.iter().map(|n| n.key.clone()).collect();
        self.kept.retain(|k, _| keys.contains(k));
        let mut missing: Vec<Need> = Vec::new();
        for n in needs {
            if !self.kept.contains_key(&n.key) && !missing.iter().any(|m| m.key == n.key) { missing.push(n); }
        }
        let done: Vec<_> = missing.into_par_iter().map(|n| {
            let s = match n.path.strip_prefix("builtin:") {
                Some(name) => crate::sfx::builtin(name).unwrap_or_default(),
                None => Arc::new(decode_audio(Path::new(&n.path), n.from, n.len, n.speed)),
            };
            (n.key, s)
        }).collect();
        self.kept.extend(done);
    }

    /// The whole project's sound. `export` leaves out guide-only songs.
    pub fn mix(&mut self, p: &Project, export: bool) -> Vec<f32> {
        let clips: Vec<_> = p.clips.iter().map(|c| (c.has_audio && c.volume > 0.0).then(|| clip_need(c))).collect();
        let sounds: Vec<&Sound> = p.sounds.iter().filter(|s| !(export && s.guide_only)).collect();
        self.load(clips.iter().flatten().map(|(n, _)| n.clone()).chain(sounds.iter().map(|s| sound_need(s))).collect());

        let frames = (p.len() * f64::from(RATE)).round() as usize;
        let mut voice = vec![0.0f32; frames * 2];
        let mut effects = vec![0.0f32; frames * 2];
        let mut music = vec![0.0f32; frames * 2];
        let at = |t: f64| (t * f64::from(RATE)).round() as usize;

        let mut start = 0.0;
        for (c, need) in p.clips.iter().zip(&clips) {
            if let Some((n, skip)) = need {
                // Ten thousandths of a second of fade hides the click at a cut.
                lay(&mut voice, &self.kept[&n.key], at(start), at(*skip), at(c.len()), c.volume, 0.008);
            }
            start += c.len();
        }
        for s in sounds {
            let bus = match s.kind { SoundKind::Music => &mut music, SoundKind::Voice => &mut voice, SoundKind::Effect => &mut effects };
            let fade = if s.kind == SoundKind::Music { 0.6 } else { 0.004 };
            lay(bus, &self.kept[&s.source], at(s.start), at(s.from), at(s.len), s.volume, fade);
        }
        duck(&mut music, &voice);
        for i in 0..voice.len() { voice[i] += effects[i] + music[i]; }
        limit(&mut voice);
        voice
    }
}

fn lay(bus: &mut [f32], src: &[f32], start: usize, skip: usize, len: usize, volume: f32, fade: f32) {
    let have = (src.len() / 2).saturating_sub(skip).min(len);
    let room = (bus.len() / 2).saturating_sub(start).min(have);
    let edge = (fade * RATE as f32).max(1.0);
    for i in 0..room {
        let k = volume * ((i as f32 + 1.0) / edge).min((room - i) as f32 / edge).min(1.0);
        bus[(start + i) * 2] += src[(skip + i) * 2] * k;
        bus[(start + i) * 2 + 1] += src[(skip + i) * 2 + 1] * k;
    }
}

const STEP: usize = 960; // 20 ms

fn loudness(s: &[f32]) -> Vec<f32> {
    s.par_chunks(STEP * 2).map(|b| (b.iter().map(|v| v * v).sum::<f32>() / b.len() as f32).sqrt()).collect()
}

/// Turn the music down while somebody is talking.
fn duck(music: &mut [f32], voice: &[f32]) {
    if music.iter().all(|v| *v == 0.0) { return; }
    let loud = loudness(voice);
    let mut gain = 1.0f32;
    let mut hold = 0;
    let gains: Vec<f32> = loud.iter().map(|l| {
        hold = if *l > 0.02 { 25 } else { hold - 1 };
        let to = if hold > 0 { 0.28 } else { 1.0 };
        gain += (to - gain) * if to < gain { 0.35 } else { 0.05 };
        gain
    }).collect();
    ride(music, &gains);
}

/// Multiply by a gain per step, sliding smoothly between them.
fn ride(s: &mut [f32], gains: &[f32]) {
    s.par_chunks_mut(STEP * 2).enumerate().for_each(|(i, block)| {
        let (a, b) = (gains[i], *gains.get(i + 1).unwrap_or(&gains[i]));
        for (n, f) in block.chunks_mut(2).enumerate() {
            let g = a + (b - a) * n as f32 / STEP as f32;
            for v in f { *v *= g; }
        }
    });
}

/// Keep the loudest moments from crackling by easing them down ahead of time.
fn limit(s: &mut [f32]) {
    let need: Vec<f32> = s.par_chunks(STEP * 2).map(|b| {
        let peak = b.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        if peak > 0.95 { 0.95 / peak } else { 1.0 }
    }).collect();
    if need.iter().all(|g| *g >= 1.0) { return; }
    let gains: Vec<f32> = (0..need.len()).map(|i| {
        need[i.saturating_sub(2)..(i + 3).min(need.len())].iter().fold(1.0f32, |a, g| a.min(*g))
    }).collect();
    ride(s, &gains);
    for v in s { *v = v.clamp(-1.0, 1.0); }
}

/// The parts of a recording with somebody talking, as `(from, to)` in its own seconds.
pub fn talking(samples: &[f32], offset: f64) -> Vec<(f64, f64)> {
    let loud = loudness(samples);
    if loud.is_empty() { return Vec::new(); }
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let floor = sorted[sorted.len() / 10];
    let top = sorted[sorted.len() * 95 / 100];
    // Judge against this room and this voice, not a fixed level.
    let line = (floor * 3.0).max(top * 0.09).max(0.003).min(top * 0.5);
    let step = STEP as f64 / f64::from(RATE);
    let end = samples.len() as f64 / 2.0 / f64::from(RATE);
    const PAUSE: f64 = 0.45;
    const EDGE: f64 = 0.12;
    let mut parts: Vec<(f64, f64)> = Vec::new();
    for (i, l) in loud.iter().enumerate() {
        if *l < line { continue; }
        let (a, b) = (i as f64 * step, (i + 1) as f64 * step);
        match parts.last_mut() {
            Some(p) if a - p.1 < PAUSE => p.1 = b,
            _ => parts.push((a, b)),
        }
    }
    // A cough or a bump on its own isn't speech.
    parts.retain(|p| p.1 - p.0 > 0.08);
    parts.iter().map(|(a, b)| (offset + (a - EDGE).max(0.0), offset + (b + EDGE).min(end))).collect()
}

/// Loudness bars for the timeline, 0 to 1.
pub fn bars(samples: &[f32], count: usize) -> Vec<f32> {
    let n = samples.len();
    (0..count).map(|i| {
        let (a, b) = (i * n / count, ((i + 1) * n / count).min(n));
        samples[a..b].iter().step_by(7).fold(0.0f32, |m, v| m.max(v.abs())).sqrt()
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f64, v: f32) -> Vec<f32> {
        (0..(secs * 48000.0) as usize).flat_map(|i| [(i as f32 * 0.05).sin() * v; 2]).collect()
    }

    #[test]
    fn pauses_are_found_and_short_breaths_are_kept() {
        let mut s = tone(1.0, 0.4);
        s.extend(tone(1.5, 0.002)); // a pause
        s.extend(tone(1.0, 0.3));
        s.extend(tone(0.2, 0.002)); // a breath
        s.extend(tone(1.0, 0.3));
        let p = talking(&s, 10.0);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!((p[0].1 - 11.12).abs() < 0.05 && (p[1].0 - 12.38).abs() < 0.05, "{p:?}");
    }

    #[test]
    fn music_dips_under_talking_and_comes_back() {
        let mut music = tone(6.0, 0.5);
        let mut voice = tone(2.0, 0.3);
        voice.resize(music.len(), 0.0);
        duck(&mut music, &voice);
        let level = |a: f64, b: f64| music[(a * 96000.0) as usize..(b * 96000.0) as usize].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(level(1.0, 1.9) < 0.18 && level(5.0, 5.9) > 0.47);
    }

    #[test]
    fn many_loud_sounds_together_never_crackle() {
        let mut p = Project::new("t", crate::project::Shape::Tall);
        p.clips.push(crate::project::Clip { to: 3.0, source_len: 3.0, ..Default::default() });
        for _ in 0..6 { p.sounds.push(Sound { source: "builtin:Boom".into(), start: 1.0, len: 2.0, ..Default::default() }); }
        let m = Shelf::default().mix(&p, true);
        assert_eq!(m.len(), 3 * 96000);
        let over = m.iter().filter(|v| v.abs() > 0.96).count();
        assert_eq!(over, 0);
        assert!(m[..90000].iter().all(|v| *v == 0.0) && m[100000..].iter().any(|v| v.abs() > 0.5));
    }
}
