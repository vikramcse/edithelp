//! The edit itself: what is in the video and when. No UI, no files being decoded, fully testable.
//!
//! Clips sit end to end, so there are never accidental gaps. Everything else (words, sounds,
//! moments, pictures on top) has a start time. When clips change, [`Project::edit_clips`] moves
//! those items with the picture they were placed on, so a laugh stays on its joke.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const FPS: f64 = 30.0;
pub const FRAME: f64 = 1.0 / FPS;
/// The shortest a clip can be trimmed to.
pub const MIN_CLIP: f64 = 0.1;

/// Snap a time to the frame grid, so cuts land exactly on frames.
pub fn snap(t: f64) -> f64 {
    (t * FPS).round() / FPS
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Tall,
    Wide,
    Square,
}

impl Shape {
    pub fn size(self) -> (u32, u32) {
        match self {
            Shape::Tall => (1080, 1920),
            Shape::Wide => (1920, 1080),
            Shape::Square => (1080, 1080),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Shape::Tall => "Reel, TikTok or Short",
            Shape::Wide => "YouTube video",
            Shape::Square => "Square post",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// Fill the frame, cropping the edges.
    #[default]
    Fill,
    /// Show all of it over a blurred copy of itself.
    Blur,
    /// Show all of it over black.
    Black,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Media {
    Video,
    Photo,
}

/// Where the people are in a clip, as a black and white video made by `cutout`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mask {
    /// Empty until it has been made.
    pub path: PathBuf,
    /// The part of the source it covers, in source seconds.
    pub from: f64,
    pub to: f64,
}

impl Mask {
    pub fn covers(&self, media: Media, from: f64, to: f64, source_len: f64) -> bool {
        !self.path.as_os_str().is_empty() && (media == Media::Photo || (self.from <= from + FRAME && self.to >= to.min(source_len) - FRAME))
    }
    pub fn ready(&self) -> bool { !self.path.as_os_str().is_empty() }
}

/// What to show behind the people.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Behind {
    /// The same place, out of focus.
    #[default]
    Blur,
    Colour([u8; 3]),
    Photo { path: PathBuf, width: u32, height: u32 },
}

/// A named choice from one of the effect lists; the empty string is "none".
pub type Name = String;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    pub id: u64,
    /// The import this came from. Splitting keeps it, so items can follow the picture.
    pub origin: u64,
    pub path: PathBuf,
    pub media: Media,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
    /// Bright phone footage that must be converted for normal screens.
    pub hdr: bool,
    /// Whole length of the source file in seconds.
    pub source_len: f64,
    /// The part used, in source seconds.
    pub from: f64,
    pub to: f64,
    pub speed: f64,
    pub volume: f32,
    /// Silent, whatever the volume says, so the old loudness comes back afterwards.
    pub mute: bool,
    pub fit: Fit,
    /// Quarter turns clockwise.
    pub turn: u8,
    pub flip: bool,
    pub look: Name,
    pub fx: Name,
    pub motion: Name,
    /// How this clip arrives from the one before.
    pub transition: Name,
    pub transition_len: f64,
    pub bright: f32,
    pub contrast: f32,
    pub colour: f32,
    pub warmth: f32,
    /// Credit the maker asked for, shown when exporting.
    pub credit: String,
    /// Set when the background is taken away.
    pub cut: Option<Mask>,
    pub behind: Behind,
}

impl Clip {
    /// How loud its own sound is heard.
    pub fn loudness(&self) -> f32 { if self.mute || !self.has_audio { 0.0 } else { self.volume } }
}

impl Default for Clip {
    fn default() -> Self {
        Clip {
            id: 0,
            origin: 0,
            path: PathBuf::new(),
            media: Media::Video,
            width: 0,
            height: 0,
            has_audio: false,
            hdr: false,
            source_len: 0.0,
            from: 0.0,
            to: 0.0,
            speed: 1.0,
            volume: 1.0,
            mute: false,
            fit: Fit::Fill,
            turn: 0,
            flip: false,
            look: String::new(),
            fx: String::new(),
            motion: String::new(),
            transition: String::new(),
            transition_len: 0.5,
            bright: 0.0,
            contrast: 0.0,
            colour: 0.0,
            warmth: 0.0,
            credit: String::new(),
            cut: None,
            behind: Behind::Blur,
        }
    }
}

impl Clip {
    pub fn len(&self) -> f64 {
        ((self.to - self.from) / self.speed).max(0.0)
    }
    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }
    /// Source size after quarter turns.
    pub fn turned_size(&self) -> (u32, u32) {
        if self.turn % 2 == 1 { (self.height, self.width) } else { (self.width, self.height) }
    }
    pub fn name(&self) -> String {
        self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Words {
    pub id: u64,
    pub text: String,
    pub start: f64,
    pub len: f64,
    pub style: Name,
    pub anim: Name,
    /// Centre, as a share of the frame.
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// Part of the captions, edited and styled together.
    pub caption: bool,
}

impl Default for Words {
    fn default() -> Self {
        Words {
            id: 0,
            text: String::new(),
            start: 0.0,
            len: 3.0,
            style: "Bold".into(),
            anim: "Pop".into(),
            x: 0.5,
            y: 0.3,
            size: 1.0,
            caption: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SoundKind {
    #[default]
    Effect,
    Music,
    Voice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub id: u64,
    pub name: String,
    /// A file, or `builtin:<name>`.
    pub source: String,
    pub kind: SoundKind,
    pub start: f64,
    pub from: f64,
    pub len: f64,
    pub source_len: f64,
    pub volume: f32,
    /// Credit the maker asked for, shown when exporting.
    pub credit: String,
    /// Heard while editing, left out of the file: the song is added in Instagram or TikTok.
    pub guide_only: bool,
}

impl Default for Sound {
    fn default() -> Self {
        Sound {
            id: 0,
            name: String::new(),
            source: String::new(),
            kind: SoundKind::Effect,
            start: 0.0,
            from: 0.0,
            len: 1.0,
            source_len: 1.0,
            volume: 1.0,
            credit: String::new(),
            guide_only: false,
        }
    }
}

/// A stretch of time with extra movement, an effect or a look over whatever clip is showing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moment {
    pub id: u64,
    pub name: String,
    pub start: f64,
    pub len: f64,
    pub motion: Name,
    pub fx: Name,
    pub look: Name,
}

/// A photo or video on top of the main one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlay {
    pub id: u64,
    pub path: PathBuf,
    pub media: Media,
    pub width: u32,
    pub height: u32,
    pub hdr: bool,
    pub source_len: f64,
    pub start: f64,
    pub len: f64,
    pub x: f32,
    pub y: f32,
    /// Width as a share of the frame.
    pub scale: f32,
    pub round: bool,
    /// Remove a green background.
    pub green: bool,
    /// Set when only the people are kept.
    pub cut: Option<Mask>,
}

impl Default for Overlay {
    fn default() -> Self {
        Overlay {
            id: 0,
            path: PathBuf::new(),
            media: Media::Photo,
            width: 0,
            height: 0,
            hdr: false,
            source_len: 0.0,
            start: 0.0,
            len: 3.0,
            x: 0.5,
            y: 0.35,
            scale: 0.5,
            round: false,
            green: false,
            cut: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub version: u32,
    pub name: String,
    pub shape: Shape,
    pub clips: Vec<Clip>,
    pub words: Vec<Words>,
    pub sounds: Vec<Sound>,
    pub moments: Vec<Moment>,
    pub overlays: Vec<Overlay>,
    pub next_id: u64,
}

impl Project {
    pub fn new(name: impl Into<String>, shape: Shape) -> Self {
        Project { version: 1, name: name.into(), shape, next_id: 1, ..Default::default() }
    }

    pub fn fresh_id(&mut self) -> u64 {
        self.next_id = self.next_id.max(1) + 1;
        self.next_id - 1
    }

    /// The video is as long as its clips.
    pub fn len(&self) -> f64 {
        self.clips.iter().map(Clip::len).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }

    pub fn clip_start(&self, index: usize) -> f64 {
        self.clips[..index].iter().map(Clip::len).sum()
    }
    pub fn clip_index(&self, id: u64) -> Option<usize> {
        self.clips.iter().position(|c| c.id == id)
    }

    /// The clip showing at `t`, and how far into it that is.
    pub fn clip_at(&self, t: f64) -> Option<(usize, f64)> {
        let mut start = 0.0;
        for (i, c) in self.clips.iter().enumerate() {
            let end = start + c.len();
            if t < end - 1e-6 || i + 1 == self.clips.len() {
                return Some((i, (t - start).clamp(0.0, c.len())));
            }
            start = end;
        }
        None
    }

    /// Change the clips, then move everything that was placed on them. Music stays put.
    pub fn edit_clips<R>(&mut self, f: impl FnOnce(&mut Project) -> R) -> R {
        let old = self.clips.clone();
        let out = f(self);
        let new = self.clips.clone();
        let end = self.len();
        let place = |t: f64| retime(&old, &new, t);
        for w in &mut self.words {
            w.start = place(w.start);
        }
        for s in self.sounds.iter_mut().filter(|s| s.kind != SoundKind::Music) {
            s.start = place(s.start);
        }
        for m in &mut self.moments {
            m.start = place(m.start);
        }
        for o in &mut self.overlays {
            o.start = place(o.start);
        }
        // Nothing may be stranded past the end, where it could never be seen or reached.
        if end > 0.0 {
            let last = (end - 0.2).max(0.0);
            for w in &mut self.words { w.start = w.start.min(last); }
            for s in &mut self.sounds { s.start = s.start.min(last); }
            for m in &mut self.moments { m.start = m.start.min(last); }
            for o in &mut self.overlays { o.start = o.start.min(last); }
        }
        out
    }

    /// Cut the clip showing at `t` in two. False when the cut would leave a sliver.
    pub fn split(&mut self, t: f64) -> bool {
        let t = snap(t);
        let Some((i, into)) = self.clip_at(t) else { return false };
        let c = &self.clips[i];
        if into < MIN_CLIP || c.len() - into < MIN_CLIP {
            return false;
        }
        let at = c.from + into * c.speed;
        let id = self.fresh_id();
        let mut right = self.clips[i].clone();
        right.id = id;
        right.from = at;
        right.transition = String::new();
        self.clips[i].to = at;
        self.clips.insert(i + 1, right);
        true
    }

    pub fn remove(&mut self, id: u64) -> bool {
        if self.clip_index(id).is_some() {
            self.edit_clips(|p| p.clips.retain(|c| c.id != id));
            return true;
        }
        let before = self.items();
        self.words.retain(|w| w.id != id);
        self.sounds.retain(|s| s.id != id);
        self.moments.retain(|m| m.id != id);
        self.overlays.retain(|o| o.id != id);
        self.items() != before
    }

    fn items(&self) -> usize {
        self.words.len() + self.sounds.len() + self.moments.len() + self.overlays.len()
    }

    pub fn move_clip(&mut self, id: u64, to: usize) {
        let Some(from) = self.clip_index(id) else { return };
        self.edit_clips(|p| {
            let c = p.clips.remove(from);
            let to = to.min(p.clips.len());
            p.clips.insert(to, c);
        });
    }

    /// Copy a clip or item, right after itself.
    pub fn duplicate(&mut self, id: u64) -> Option<u64> {
        let new = self.fresh_id();
        if let Some(i) = self.clip_index(id) {
            // The copy is new material, so items on the first stay on the first.
            let mut c = self.clips[i].clone();
            c.id = new;
            c.origin = new;
            self.edit_clips(|p| p.clips.insert(i + 1, c));
            return Some(new);
        }
        macro_rules! copy {
            ($list:ident) => {
                if let Some(x) = self.$list.iter().find(|x| x.id == id).cloned() {
                    let mut y = x;
                    y.id = new;
                    y.start += y.len;
                    self.$list.push(y);
                    return Some(new);
                }
            };
        }
        copy!(words);
        copy!(sounds);
        copy!(moments);
        copy!(overlays);
        None
    }

    /// Keep only these parts (source seconds) of a clip: how pauses are removed.
    pub fn keep_parts(&mut self, id: u64, parts: &[(f64, f64)]) -> usize {
        let Some(i) = self.clip_index(id) else { return 0 };
        if parts.is_empty() {
            return 0;
        }
        let ids: Vec<u64> = parts.iter().skip(1).map(|_| self.fresh_id()).collect();
        self.edit_clips(|p| {
            let base = p.clips.remove(i);
            for (n, &(a, b)) in parts.iter().enumerate() {
                let mut c = base.clone();
                c.from = a;
                c.to = b;
                if n > 0 {
                    c.id = ids[n - 1];
                    c.transition = String::new();
                }
                p.clips.insert(i + n, c);
            }
        });
        parts.len()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write beside, then swap, so a crash can never leave half a project.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(&tmp, path)
    }

    pub fn load(path: &Path) -> std::io::Result<Project> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }
}

/// Where a moment on the old timeline is on the new one: the same picture, wherever it went.
fn retime(old: &[Clip], new: &[Clip], t: f64) -> f64 {
    let mut start = 0.0;
    let mut found = None;
    for c in old {
        if t < start + c.len() - 1e-9 {
            found = Some((c, c.from + (t - start) * c.speed));
            break;
        }
        start += c.len();
    }
    let Some((was, source)) = found else {
        return t;
    };
    let mut start = 0.0;
    let mut same_id = None;
    let mut same_origin = None;
    let mut next_after = None;
    let mut same_place = None;
    for (i, c) in new.iter().enumerate() {
        if c.origin == was.origin && c.path == was.path {
            if source >= c.from - 1e-6 && source < c.to - 1e-6 {
                let at = start + (source - c.from) / c.speed;
                if c.id == was.id { same_id = Some(at) } else if same_origin.is_none() { same_origin = Some(at) }
            } else if c.from > source && next_after.is_none() {
                next_after = Some(start);
            }
        }
        if same_place.is_none() && old.iter().position(|o| o.id == was.id) == Some(i) {
            same_place = Some(start);
        }
        start += c.len();
    }
    // The picture was cut: land where it used to be.
    same_id.or(same_origin).or(next_after).or(same_place).unwrap_or(start.min(t))
}

/// Undo and redo by keeping whole projects. They are small text, not video.
#[derive(Default)]
pub struct History {
    past: Vec<Project>,
    future: Vec<Project>,
    /// Edits with the same tag in a row (one slider drag) are one step.
    tag: Option<String>,
}

impl History {
    pub fn record(&mut self, before: &Project, tag: Option<&str>) {
        if tag.is_some() && self.tag.as_deref() == tag {
            return;
        }
        self.tag = tag.map(str::to_owned);
        self.past.push(before.clone());
        if self.past.len() > 300 {
            self.past.remove(0);
        }
        self.future.clear();
    }
    /// End the current run, so the next edit is its own step.
    pub fn seal(&mut self) {
        self.tag = None;
    }
    pub fn undo(&mut self, now: &mut Project) -> bool {
        let Some(p) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(now, p));
        self.tag = None;
        true
    }
    pub fn redo(&mut self, now: &mut Project) -> bool {
        let Some(p) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(now, p));
        self.tag = None;
        true
    }
    pub fn can_undo(&self) -> bool { !self.past.is_empty() }
    pub fn can_redo(&self) -> bool { !self.future.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(lens: &[f64]) -> Project {
        let mut p = Project::new("t", Shape::Tall);
        for (n, &l) in lens.iter().enumerate() {
            let id = p.fresh_id();
            p.clips.push(Clip { id, origin: id, path: format!("{n}.mp4").into(), to: l, source_len: l, ..Default::default() });
        }
        p
    }
    fn laugh(p: &mut Project, at: f64) -> u64 {
        let id = p.fresh_id();
        p.sounds.push(Sound { id, start: at, ..Default::default() });
        id
    }

    #[test]
    fn split_keeps_the_length_and_the_picture() {
        let mut p = project(&[4.0, 2.0]);
        p.clips[0].speed = 2.0;
        assert!(p.split(1.0));
        assert_eq!(p.clips.len(), 3);
        assert!((p.len() - 4.0).abs() < 1e-9);
        assert!((p.clips[0].to - 2.0).abs() < 1e-9 && (p.clips[1].from - 2.0).abs() < 1e-9);
        assert!(!p.split(0.02), "a sliver is refused");
    }

    #[test]
    fn a_sound_follows_its_picture_through_every_edit() {
        let mut p = project(&[4.0, 4.0]);
        laugh(&mut p, 5.0); // one second into the second clip
        p.move_clip(p.clips[1].id, 0);
        assert!((p.sounds[0].start - 1.0).abs() < 1e-9, "moved with its clip");
        p.move_clip(p.clips[0].id, 1);
        assert!((p.sounds[0].start - 5.0).abs() < 1e-9);
        p.remove(p.clips[0].id);
        assert!((p.sounds[0].start - 1.0).abs() < 1e-9, "closing the gap pulls it back");
        p.edit_clips(|p| p.clips[0].speed = 2.0);
        assert!((p.sounds[0].start - 0.5).abs() < 1e-9, "faster clip, earlier laugh");
    }

    #[test]
    fn removing_pauses_keeps_later_sounds_in_place() {
        let mut p = project(&[10.0]);
        laugh(&mut p, 8.0);
        laugh(&mut p, 3.0); // inside the pause itself
        let id = p.clips[0].id;
        p.keep_parts(id, &[(0.0, 2.0), (5.0, 10.0)]);
        assert!((p.len() - 7.0).abs() < 1e-9);
        assert!((p.sounds[0].start - 5.0).abs() < 1e-9);
        assert!((p.sounds[1].start - 2.0).abs() < 1e-9, "lands on the cut");
    }

    #[test]
    fn music_does_not_move() {
        let mut p = project(&[4.0, 4.0]);
        let id = laugh(&mut p, 5.0);
        p.sounds.iter_mut().find(|s| s.id == id).unwrap().kind = SoundKind::Music;
        p.move_clip(p.clips[1].id, 0);
        assert!((p.sounds[0].start - 5.0).abs() < 1e-9);
    }

    #[test]
    fn undo_and_redo_go_back_and_forth_and_a_drag_is_one_step() {
        let mut p = project(&[4.0]);
        let start = p.clone();
        let mut h = History::default();
        for v in [0.1, 0.2, 0.3] {
            h.record(&p, Some("volume"));
            p.clips[0].volume = v;
        }
        let end = p.clone();
        assert!(h.undo(&mut p));
        assert_eq!(p, start);
        assert!(!h.undo(&mut p));
        assert!(h.redo(&mut p));
        assert_eq!(p, end);
    }

    #[test]
    fn projects_survive_saving() {
        let mut p = project(&[4.0]);
        laugh(&mut p, 1.0);
        let path = std::env::temp_dir().join(format!("edithelp-save-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), p);
        std::fs::remove_file(path).unwrap();
    }
}
