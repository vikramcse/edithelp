//! Pieces of video and sound kept for other videos.

use crate::project::{Clip, Fit, Sound};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Favourite { Clip(Clip), Sound(Sound) }

impl Favourite {
    /// The piece itself, without what only made sense in the video it came from.
    pub fn of_clip(c: &Clip) -> Favourite {
        Favourite::Clip(Clip {
            path: c.path.clone(), media: c.media, width: c.width, height: c.height, has_audio: c.has_audio, hdr: c.hdr, source_len: c.source_len,
            from: c.from, to: c.to, speed: c.speed, volume: c.volume, fit: Fit::Fill, turn: c.turn, flip: c.flip, credit: c.credit.clone(), ..Default::default()
        })
    }
    /// None for the sounds that come with the app, which are always there.
    pub fn of_sound(s: &Sound) -> Option<Favourite> {
        (!s.source.starts_with("builtin:")).then(|| Favourite::Sound(Sound { id: 0, start: 0.0, guide_only: false, ..s.clone() }))
    }
    pub fn path(&self) -> &Path {
        match self { Favourite::Clip(c) => &c.path, Favourite::Sound(s) => Path::new(&s.source) }
    }
    /// The part used, in seconds of the file.
    fn part(&self) -> (f64, f64) {
        match self { Favourite::Clip(c) => (c.from, c.to), Favourite::Sound(s) => (s.from, s.from + s.len) }
    }
    pub fn len(&self) -> f64 { match self { Favourite::Clip(c) => c.len(), Favourite::Sound(s) => s.len } }
    pub fn is_empty(&self) -> bool { self.len() <= 0.0 }
    pub fn is_sound(&self) -> bool { matches!(self, Favourite::Sound(_)) }
    /// Whether both are the same part of the same file.
    pub fn same(&self, o: &Favourite) -> bool {
        let ((a, b), (c, d)) = (self.part(), o.part());
        self.is_sound() == o.is_sound() && self.path() == o.path() && (a - c).abs() < 0.02 && (b - d).abs() < 0.02
    }
    pub fn name(&self) -> String {
        let n = match self { Favourite::Clip(c) => c.name(), Favourite::Sound(s) => s.name.clone() };
        // Clips from YouTube carry the part they were cut from in their file name.
        match n.rsplit_once(' ') {
            Some((name, part)) if part.split_once('-').is_some_and(|(a, b)| [a, b].iter().all(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))) => name.to_owned(),
            _ => n,
        }
    }
}

fn file(data: &Path) -> PathBuf { data.join("favourites.json") }

pub fn load(data: &Path) -> Vec<Favourite> {
    let Ok(b) = std::fs::read(file(data)) else { return Vec::new() };
    serde_json::from_slice(&b).unwrap_or_else(|_| {
        // Put aside, not lost: the next save would write over it.
        let _ = std::fs::rename(file(data), data.join("favourites-unreadable.json"));
        Vec::new()
    })
}

pub fn save(data: &Path, all: &[Favourite]) -> std::io::Result<()> {
    std::fs::create_dir_all(data)?;
    let tmp = data.join("favourites.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(all)?)?;
    std::fs::rename(&tmp, file(data))
}
