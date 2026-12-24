//! What the app knows and everything a person can do in it. The view in `ui` only draws this and
//! calls these methods, so all of it can be tested without a window.

use crate::audio::{self, Samples};
use crate::cutout;
use crate::smooth;
use crate::export::{self, Quality};
use crate::favourites::{self, Favourite};
use crate::media::{self, Frame};
use crate::online::{self, Found};
use crate::preview::Player;
use crate::project::*;
use crate::record::{Step, Take};
use crate::render::{color, fx, transition};
use crate::youtube;
use rune::{Pixels, TextEdit, Tx, Waker};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

#[path = "picker.rs"]
mod picker;
pub use picker::{Pick, Tube};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab { #[default] Add, Sounds, Words, Stickers, Moments, Effects }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FxTab { #[default] Effects, Looks, Movement, Between }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Clip, Words, Sound, Moment, Overlay }

#[derive(Clone, Debug, PartialEq)]
pub enum Saving {
    Choosing,
    Working,
    Done(PathBuf),
    Failed(String),
}

/// What background work sends back.
pub enum Done {
    Imported { files: Vec<(PathBuf, Result<media::Info, String>)>, at: Option<f64>, overlay: bool },
    Strip(PathBuf, Vec<Frame>),
    Bars(String, Vec<f32>),
    Samples(PathBuf, Vec<(String, Frame)>),
    Found(u64, Result<Vec<Found>, String>),
    Downloaded { found: Found, result: Result<(PathBuf, f64), String>, add: bool },
    Pauses(u64, Vec<(f64, f64)>),
    Frozen { clip: u64, at: f64, result: Result<PathBuf, String> },
    Captions(String, Vec<(f64, f64)>),
    Exported(Result<PathBuf, String>),
    /// People found in a file, for everything on the timeline that uses it.
    Cut { no: u64, id: u64, of: PathBuf, result: Result<Mask, String> },
    /// A steadied copy, for every clip that shows the same part of the file.
    Smoothed { no: u64, id: u64, of: PathBuf, result: Result<Smooth, String> },
    Behind(u64, PathBuf, Result<media::Info, String>),
    Tube(u64, Result<youtube::Video, String>),
    /// Small pictures of a YouTube video, and the seconds between them.
    Pictures(String, f64, Vec<Frame>),
    /// Whether a YouTube video can be watched here.
    Watchable(String, bool),
    Heard(Samples),
    Tubed { no: u64, video: youtube::Video, sound: bool, result: Result<(PathBuf, media::Info), String> },
}

/// Background removal or smoothing that is running now.
pub struct Cutting {
    pub id: u64,
    no: u64,
    progress: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
}

pub struct Recent {
    pub path: PathBuf,
    pub name: String,
    pub shape: Shape,
    pub len: f64,
    pub cover: Option<PathBuf>,
}

pub struct Drag {
    pub id: u64,
    pub dx: f32,
    /// Where a clip would land.
    pub slot: usize,
}

pub struct Ed {
    pub home: bool,
    pub live: bool,
    pub project: Project,
    pub file: PathBuf,
    pub history: History,
    pub player: Player,
    pub sel: Option<(Kind, u64)>,
    pub tab: Tab,
    pub fx_tab: FxTab,
    /// Timeline points per second.
    pub zoom: f32,
    pub name: TextEdit,
    pub words: TextEdit,
    pub search: TextEdit,
    pub captions: TextEdit,
    pub key: TextEdit,
    pub show_captions: bool,
    pub online: Option<Result<Vec<Found>, String>>,
    pub searching: bool,
    search_no: u64,
    pub fetching: HashSet<String>,
    pub tube: Tube,
    /// Pieces kept for other videos, newest first.
    pub favourites: Vec<Favourite>,
    pub strips: HashMap<PathBuf, Vec<Pixels>>,
    pub bars: HashMap<String, Vec<f32>>,
    pub samples: HashMap<String, Pixels>,
    samples_of: Option<PathBuf>,
    pub recents: Vec<Recent>,
    /// How many saved videos the first screen lists, and how many there are.
    pub listed: usize,
    pub saved: usize,
    /// The saved video somebody asked to delete, until they say yes or no.
    pub deleting: Option<(PathBuf, String)>,
    pub updates: Option<crate::update::Updates>,
    /// A newer version that is ready to be used.
    pub newer: Option<String>,
    pub take: Option<Take>,
    pub cutting: Option<Cutting>,
    cut_no: u64,
    pub drag: Option<Drag>,
    pub drop_over: bool,
    pub note: Option<(String, bool)>,
    note_until: f64,
    clock: f64,
    pub saving: Option<Saving>,
    pub quality: Quality,
    pub progress: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    pub busy: usize,
    pub freesound: String,
    dirty_since: Option<f64>,
    /// Nobody is looking: no pictures are made for the interface.
    unseen: bool,
    /// The project file as this app last read or wrote it, to notice when an AI app changes it.
    stamp: Option<Stamp>,
    /// The folder of saved videos as last listed, for the same reason.
    listed_at: Option<SystemTime>,
    /// What that file held then, to tell what has been done here since.
    base: Project,
    look_again: f64,
    pub seen_time: f64,
    pub follow: bool,
    pub view_x: f32,
    pub view_w: f32,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    pub waker: Arc<OnceLock<Waker>>,
    pub data: PathBuf,
    cut_buffer: Option<Copied>,
    /// Size of the space for the video on screen.
    pub stage: [f32; 2],
    /// Where things were when a drag began.
    pub grab: (f32, f32),
    pub trim_from: (f64, f64),
    pub item_from: (f64, f64),
    pub item_moved: bool,
}

#[derive(Clone)]
enum Copied { Clip(Box<Clip>), Words(Words), Sound(Sound), Moment(Moment), Overlay(Overlay) }

/// When a file was written, and its size.
type Stamp = (SystemTime, u64);
fn stamp(path: &Path) -> Option<Stamp> { let m = path.metadata().ok()?; Some((m.modified().ok()?, m.len())) }

/// Where a video called `name` can be kept without replacing another.
fn free_file(data: &Path, name: &str) -> PathBuf {
    // Only what every system can store.
    let s: String = name.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { ' ' }).collect();
    let mut s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(50).collect();
    // Windows keeps these names for itself.
    let kept = |s: &str| ["CON", "PRN", "AUX", "NUL"].contains(&s) || (s.len() == 4 && (s.starts_with("COM") || s.starts_with("LPT")));
    if s.trim().is_empty() || kept(&s.trim().to_uppercase()) { s = format!("Video {s}"); }
    let s = s.trim();
    let file = |n: u32| data.join(if n == 1 { format!("projects/{s}.json") } else { format!("projects/{s} {n}.json") });
    (1..).map(file).find(|f| !f.exists()).expect("some number is free")
}

/// Saved videos shown at a time.
const PAGE: usize = 12;
pub const BIN: &str = if cfg!(windows) { "Recycle Bin" } else { "Trash" };

/// A sideways video in an upright frame loses too much when cropped.
fn fit_for(shape: Shape, w: u32, h: u32) -> Fit {
    let s = shape.size();
    let crop = (f64::from(w) / f64::from(h.max(1))) / (f64::from(s.0) / f64::from(s.1));
    if (0.7..1.45).contains(&crop) { Fit::Fill } else { Fit::Blur }
}

/// Where projects live on each system.
pub fn data_dir() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Edithelp")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Edithelp")
    } else {
        home().join(".local/share/edithelp")
    }
}

/// Where finished videos are offered to be saved.
pub fn videos_dir() -> Option<PathBuf> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)?;
    [if cfg!(target_os = "macos") { "Movies" } else { "Videos" }, "Desktop"].iter().map(|d| home.join(d)).find(|d| d.is_dir())
}

/// One-press scenes: `(name, emoji, what it does)`.
pub const MOMENTS: &[(&str, &str, &str)] = &[
    ("Wait, what?", "🤨", "Record scratch and a sudden zoom"),
    ("Big laugh", "😂", "Laughing crowd and an emoji"),
    ("Dramatic", "😱", "Slow zoom, black and white, dun dun dun"),
    ("Fail", "🤦", "Sad trombone in black and white"),
    ("Sad", "😢", "Blue and slow, with soft piano"),
    ("Awkward", "🦗", "Crickets while nobody speaks"),
    ("Suspense", "💓", "Heartbeat and dark edges"),
    ("Reveal", "🥁", "Drum roll, then confetti"),
    ("Wow", "✨", "Sparkles and magic"),
    ("Correct", "✅", "Ding, with a tick"),
    ("Wrong", "❌", "Buzzer and a shake"),
    ("Take a photo", "📸", "Camera click and a flash"),
    ("Explosion", "💥", "Boom and an earthquake"),
    ("Party", "🎉", "Air horn, confetti and bright colours"),
    ("Horror", "👻", "Cold, dark and creepy"),
];

pub const CARDS: &[&str] = &["To be continued", "The end"];

pub const EMOJI: &[&str] = &[
    "😂", "🤣", "😍", "🥰", "😭", "😱", "🤯", "😎", "🤔", "🙄", "😡", "🥺", "😴", "🤢", "🤡", "👻", "💀", "🙈",
    "👍", "👎", "👏", "🙏", "💪", "👉", "👆", "👇", "👀", "🫶", "❤️", "💔", "💯", "🔥", "✨", "⭐", "💥", "💦",
    "🎉", "🎂", "🎁", "🏆", "💰", "🛍️", "📍", "✅", "❌", "❓", "❗", "➡️", "⬇️", "🔔", "📸", "🎵", "☕", "🍕",
    "🍛", "🥘", "🍰", "🌶️", "🥑", "🍎", "🌸", "🌹", "🌞", "🌈", "🐶", "🐱", "🦋", "✈️", "🏖️", "🏠", "🚗", "💄",
];

impl Ed {
    pub fn new(live: bool, data: PathBuf) -> Ed {
        let mut e = Ed::make(live, false, data);
        e.read_recents();
        e
    }
    /// For editing without an interface: work happens straight away and nothing is drawn.
    pub fn unseen(data: PathBuf) -> Ed { Ed::make(false, true, data) }

    fn make(live: bool, unseen: bool, data: PathBuf) -> Ed {
        let (tx, rx) = channel();
        let mut e = Ed {
            home: true, live, project: Project::default(), file: PathBuf::new(), history: History::default(), player: if unseen { Player::unseen() } else { Player::new(live) },
            sel: None, tab: Tab::Add, fx_tab: FxTab::Effects, zoom: 60.0, name: TextEdit::new(""), words: TextEdit::new(""),
            search: TextEdit::new(""), captions: TextEdit::new(""), key: TextEdit::new(""), show_captions: false, online: None, searching: false,
            search_no: 0, fetching: HashSet::new(), favourites: favourites::load(&data),
            tube: Tube::default(),
            strips: HashMap::new(), bars: HashMap::new(), samples: HashMap::new(), samples_of: None,
            recents: Vec::new(), listed: PAGE, saved: 0, deleting: None, updates: None, newer: None, take: None, cutting: None, cut_no: 0, drag: None, drop_over: false, note: None, note_until: 0.0, clock: 0.0, saving: None, quality: Quality::Best,
            progress: Arc::default(), stop: Arc::default(), busy: 0, freesound: String::new(), dirty_since: None, unseen, stamp: None, listed_at: None, base: Project::default(), look_again: 0.0, seen_time: 0.0,
            follow: true, view_x: 0.0, view_w: 900.0, tx, rx, waker: Arc::default(), data, cut_buffer: None,
            stage: [560.0, 420.0], grab: (0.5, 0.5), trim_from: (0.0, 0.0), item_from: (0.0, 0.0), item_moved: false,
        };
        e.freesound = std::fs::read_to_string(e.data.join("freesound-key.txt")).unwrap_or_default().trim().to_owned();
        e.key = TextEdit::new(&e.freesound);
        e
    }

    /// Do slow work away from the interface. Without a window it happens straight away.
    fn job(&mut self, work: impl FnOnce() -> Done + Send + 'static) {
        self.busy += 1;
        if !self.live {
            let d = work();
            self.busy -= 1;
            self.finish(d);
            return;
        }
        let (tx, waker) = (self.tx.clone(), self.waker.clone());
        std::thread::spawn(move || {
            // Answer even if the work crashes, so nothing spins forever.
            if let Ok(d) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) { let _ = tx.send(d); }
            if let Some(w) = waker.get() { w(); }
        });
    }

    /// Once a frame: collect finished work, save, and keep the clock moving. True when anything
    /// visible changed.
    pub fn tick(&mut self, now: f64) -> bool {
        self.clock = now;
        let mut changed = false;
        while let Ok(d) = self.rx.try_recv() {
            self.busy = self.busy.saturating_sub(1);
            self.finish(d);
            changed = true;
        }
        // Typing changes the words straight away.
        let typed = self.words.text.clone();
        if let Some((id, true)) = self.selected_words().map(|w| (w.id, w.text != typed)) {
            self.edit(Some(&format!("type-{id}")), |p| if let Some(w) = p.words.iter_mut().find(|w| w.id == id) { w.text = typed; });
            changed = true;
        }
        self.rename();
        changed |= self.tube_tick();
        changed |= self.follow_disk();
        let t = self.player.time();
        if (t - self.seen_time).abs() > 1e-6 { self.seen_time = t; changed = true; }
        if self.note.is_some() && now > self.note_until { self.note = None; changed = true; }
        // Not while a voice is recorded: an AI app's changes would come in under it.
        if self.dirty_since.is_some_and(|d| now - d > 1.0) && self.take.is_none() { self.save(); }
        if let Some(u) = &mut self.updates && u.poll() {
            self.newer = u.ready();
            if u.failed() { self.warn("The new version couldn't be put in place. It will be tried again later."); }
            changed = true;
        }
        changed |= self.follow_take();
        changed |= self.follow_cutting();
        changed || self.saving == Some(Saving::Working)
    }

    /// Whether frames are needed even if nobody touches anything.
    pub fn restless(&self) -> bool {
        self.player.playing() || self.saving == Some(Saving::Working) || self.note.is_some() || self.dirty_since.is_some() || self.player.trying() || self.take.is_some() || self.cutting.is_some() || self.tube.restless()
    }

    /// Start again as the new version. Everything is saved first.
    pub fn restart(&mut self) {
        if self.saving == Some(Saving::Working) { self.say("Your video is still being saved. Restart when it has finished."); return; }
        self.drop_take();
        self.stop_cutting();
        self.save();
        self.say("Starting again with the new version…");
        if let Some(u) = &mut self.updates { u.restart(); }
    }
    /// Whether the new version is waiting for this one to close.
    pub fn closing(&mut self) -> bool { self.updates.as_mut().is_some_and(|u| u.quit_now()) }

    pub fn now(&self) -> f64 { self.clock }

    pub fn say(&mut self, words: impl Into<String>) { self.note = Some((words.into(), false)); self.note_until = self.clock + 5.0; }
    pub fn warn(&mut self, words: impl Into<String>) { self.note = Some((words.into(), true)); self.note_until = self.clock + 9.0; }

    // ---- changes made by an AI app ----

    /// About once a second, see whether another program changed what is on screen.
    fn follow_disk(&mut self) -> bool {
        if self.clock < self.look_again { return false; }
        self.look_again = self.clock + 0.8;
        if self.home {
            let at = self.projects_changed();
            if at == self.listed_at { return false; }
            self.read_recents();
            return true;
        }
        // A voice being recorded belongs to the video as it was when it began.
        if self.take.is_some() || !self.follow_file() { return false; }
        self.say("Your AI app changed this video. Undo puts it back.");
        true
    }
    fn projects_changed(&self) -> Option<SystemTime> { self.data.join("projects").metadata().ok()?.modified().ok() }

    /// Take in changes another program made to this video, beside any made here since it was last
    /// saved. What was here becomes an undo step. True when there were any.
    pub fn follow_file(&mut self) -> bool {
        let now = stamp(&self.file);
        if now.is_none() || self.stamp.is_none() || now == self.stamp { return false; }
        let Ok(theirs) = Project::load(&self.file) else { return false };
        let (p, moved) = merge(&self.base, &self.project, &theirs);
        self.stamp = now;
        self.base = theirs;
        if p == self.project { return false; }
        self.history.seal();
        self.history.record(&self.project, None);
        let first = self.project.is_empty();
        if let Some((_, id)) = &mut self.sel && let Some(m) = moved.iter().find(|m| m.0 == *id) { *id = m.1; }
        self.put(p);
        // What was done here still has to be written.
        if self.project == self.base { self.dirty_since = None; }
        if first { self.fit_zoom(); }
        true
    }
    /// Show this instead.
    pub fn put(&mut self, p: Project) {
        self.project = p;
        self.show_name();
        self.changed();
    }
    fn show_name(&mut self) { if self.name.text.trim() != self.project.name { self.name = TextEdit::new(&self.project.name); } }
    /// Held while a video is checked and written, so two programs never do that at once.
    fn alone(&self) -> Option<std::fs::File> {
        std::fs::create_dir_all(&self.data).ok()?;
        let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(self.data.join("saving.lock")).ok()?;
        f.lock().ok()?;
        Some(f)
    }
    /// Save, unless another program has changed or removed the video since it was read. False then.
    pub fn save_if_same(&mut self) -> std::io::Result<bool> {
        let _alone = self.alone();
        if self.stamp.is_none() || stamp(&self.file) != self.stamp { return Ok(false); }
        self.project.save(&self.file)?;
        self.saved_as_is();
        Ok(true)
    }
    fn saved_as_is(&mut self) {
        self.stamp = stamp(&self.file);
        self.base = self.project.clone();
        self.dirty_since = None;
    }

    // ---- projects ----

    fn read_recents(&mut self) {
        self.listed_at = self.projects_changed();
        let mut files: Vec<_> = std::fs::read_dir(self.data.join("projects")).into_iter().flatten().flatten()
            .map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
        files.sort_by_key(|f| std::cmp::Reverse(f.0));
        self.saved = files.len();
        self.recents = files.into_iter().take(self.listed).filter_map(|(_, path)| {
            let p = Project::load(&path).ok()?;
            Some(Recent { name: p.name.clone(), shape: p.shape, len: p.len(), cover: p.clips.first().map(|c| c.path.clone()), path })
        }).collect();
        let covers: Vec<_> = self.recents.iter().filter_map(|r| r.cover.clone()).filter(|c| c.is_file()).collect();
        for c in covers { self.want_strip(&c); }
    }

    pub fn list_more(&mut self) { self.listed += PAGE; self.read_recents(); }

    /// Move a saved video to the Trash (the Recycle Bin on Windows), where it can still be got
    /// back. The clips it was made from are never touched.
    pub fn delete_project(&mut self, tx: &mut Tx) {
        let Some((path, name)) = self.deleting.take() else { return };
        let gone = path.clone();
        let asked = tx.trash_paths([path], move |s: &mut Ed, r, _: &mut Tx| match r {
            Ok(()) => {
                // It may still be the one in memory, and saving that would bring it back.
                if s.file == gone { s.file = PathBuf::new(); s.dirty_since = None; }
                s.read_recents(); s.say(format!("\"{name}\" is in the {BIN}. Your videos and photos are still where they were.")); }
            Err(_) => { s.read_recents(); s.warn(format!("\"{name}\" couldn't be deleted. Try again in a moment.")); }
        });
        if asked.is_err() { self.warn("That video couldn't be deleted."); }
    }

    pub fn create(&mut self, shape: Shape) {
        let n = (1..).find(|n| !self.data.join(format!("projects/My video {n}.json")).exists()).unwrap_or(1);
        self.create_named(&format!("My video {n}"), shape);
    }
    pub fn create_named(&mut self, name: &str, shape: Shape) {
        self.file = free_file(&self.data, name);
        self.project = Project::new(name, shape);
        self.base = self.project.clone();
        self.stamp = None;
        self.enter();
    }
    pub fn open(&mut self, path: &Path) {
        // Looked at first, so a change made while it is read is noticed after.
        let now = stamp(path);
        match Project::load(path) {
            Ok(p) => {
                self.base = p.clone();
                self.project = p;
                self.file = path.to_owned();
                self.stamp = now;
                self.enter();
                let gone: Vec<String> = self.project.clips.iter().filter(|c| !c.path.is_file()).map(Clip::name).collect();
                if let Some(first) = gone.first() { self.warn(format!("\"{first}\" can't be found. It may have been moved or deleted, so it will show as black.")); }
            }
            Err(_) => self.warn("That project couldn't be opened."),
        }
    }
    fn enter(&mut self) {
        // Results kept beside the projects may have been cleared away. They are made again.
        let gone = |m: &mut Option<Mask>| if let Some(m) = m && !m.path.is_file() { *m = Mask::default(); };
        for c in &mut self.project.clips { gone(&mut c.cut); }
        for o in &mut self.project.overlays { gone(&mut o.cut); }
        for c in &mut self.project.clips { if let Some(s) = &mut c.smooth && !s.path.is_file() { *s = Smooth::default(); } }
        self.home = false;
        self.history = History::default();
        self.sel = None;
        self.tab = Tab::Add;
        self.name = TextEdit::new(&self.project.name);
        self.player.pause();
        self.player.show(&self.project);
        self.player.seek(0.0);
        self.fit_zoom();
        self.fetch_pictures();
        self.want_styles();
    }
    pub fn go_home(&mut self) {
        self.drop_take();
        self.stop_cutting();
        self.save();
        self.player.pause();
        self.home = true;
        self.read_recents();
    }
    pub fn save(&mut self) {
        self.dirty_since = None;
        if self.file.as_os_str().is_empty() || (self.project.is_empty() && !self.file.exists() && !self.unseen) { return; }
        let _alone = self.alone();
        // Never write over what somebody else just did: it goes in beside what was done here.
        if self.follow_file() && self.project == self.base { return; }
        if self.stamp.is_none() && self.file.exists() { self.file = free_file(&self.data, &self.project.name); }
        match self.project.save(&self.file) {
            Ok(()) => self.saved_as_is(),
            Err(_) => self.warn("Your changes couldn't be saved. Is the disk full?"),
        }
    }
    pub fn rename(&mut self) {
        let n = self.name.text.trim().to_owned();
        if !n.is_empty() && n != self.project.name { self.history.rename(&n); self.project.name = n; self.dirty_since = Some(self.clock); }
    }

    // ---- editing ----

    /// Every change goes through here: undo, autosave and preview all follow.
    pub fn edit<R>(&mut self, tag: Option<&str>, f: impl FnOnce(&mut Project) -> R) -> R {
        let before = self.project.clone();
        let out = f(&mut self.project);
        if self.project != before {
            self.history.record(&before, tag);
            self.changed();
        }
        out
    }
    fn changed(&mut self) {
        self.dirty_since = Some(self.clock);
        if let Some((_, id)) = self.sel && !self.exists(id) { self.sel = None; }
        self.player.show(&self.project);
        self.fetch_pictures();
        self.sync_words();
    }
    fn exists(&self, id: u64) -> bool {
        let p = &self.project;
        p.clips.iter().any(|x| x.id == id) || p.words.iter().any(|x| x.id == id) || p.sounds.iter().any(|x| x.id == id)
            || p.moments.iter().any(|x| x.id == id) || p.overlays.iter().any(|x| x.id == id)
    }
    pub fn undo(&mut self) { if self.history.undo(&mut self.project) { self.show_name(); self.changed(); } }
    pub fn redo(&mut self) { if self.history.redo(&mut self.project) { self.show_name(); self.changed(); } }

    pub fn select(&mut self, s: Option<(Kind, u64)>) {
        if self.sel != s { self.history.seal(); }
        self.sel = s;
        self.sync_words();
    }
    fn sync_words(&mut self) {
        if let Some(w) = self.selected_words() && w.text != self.words.text { self.words = TextEdit::new(&w.text.clone()); }
    }
    pub fn selected_clip(&self) -> Option<&Clip> { match self.sel { Some((Kind::Clip, id)) => self.project.clips.iter().find(|c| c.id == id), _ => None } }
    pub fn selected_words(&self) -> Option<&Words> { match self.sel { Some((Kind::Words, id)) => self.project.words.iter().find(|c| c.id == id), _ => None } }
    pub fn selected_sound(&self) -> Option<&Sound> { match self.sel { Some((Kind::Sound, id)) => self.project.sounds.iter().find(|c| c.id == id), _ => None } }
    pub fn selected_moment(&self) -> Option<&Moment> { match self.sel { Some((Kind::Moment, id)) => self.project.moments.iter().find(|c| c.id == id), _ => None } }
    pub fn selected_overlay(&self) -> Option<&Overlay> { match self.sel { Some((Kind::Overlay, id)) => self.project.overlays.iter().find(|c| c.id == id), _ => None } }

    /// The clip to act on: the chosen one, or the one on screen.
    pub fn target(&self) -> Option<u64> {
        self.selected_clip().map(|c| c.id).or_else(|| self.project.clip_at(self.player.time()).map(|(i, _)| self.project.clips[i].id))
    }
    /// Change the target clip. `timing` when its length changes, so everything after moves along.
    pub fn clip(&mut self, tag: Option<&str>, timing: bool, f: impl FnOnce(&mut Clip)) {
        let Some(id) = self.target() else { return };
        self.edit(tag, |p| {
            let go = |p: &mut Project| if let Some(c) = p.clips.iter_mut().find(|c| c.id == id) { f(c) };
            if timing { p.edit_clips(go) } else { go(p) }
        });
    }
    pub fn word(&mut self, tag: Option<&str>, f: impl Fn(&mut Words)) {
        let Some(w) = self.selected_words() else { return };
        let (id, caption) = (w.id, w.caption);
        // Captions keep one style: changing one changes them all, except what they say and when.
        self.edit(tag, |p| {
            let keep: HashMap<u64, (String, f64, f64)> = p.words.iter().map(|w| (w.id, (w.text.clone(), w.start, w.len))).collect();
            for w in p.words.iter_mut().filter(|w| w.id == id || (caption && w.caption)) {
                f(w);
                if w.id != id && let Some(k) = keep.get(&w.id) { (w.text, w.start, w.len) = k.clone(); }
            }
        });
    }
    pub fn sound(&mut self, tag: Option<&str>, f: impl FnOnce(&mut Sound)) {
        let Some(id) = self.selected_sound().map(|s| s.id) else { return };
        self.edit(tag, |p| if let Some(s) = p.sounds.iter_mut().find(|s| s.id == id) { f(s) });
    }
    pub fn moment(&mut self, tag: Option<&str>, f: impl FnOnce(&mut Moment)) {
        let Some(id) = self.selected_moment().map(|s| s.id) else { return };
        self.edit(tag, |p| if let Some(s) = p.moments.iter_mut().find(|s| s.id == id) { f(s) });
    }
    pub fn overlay(&mut self, tag: Option<&str>, f: impl FnOnce(&mut Overlay)) {
        let Some(id) = self.selected_overlay().map(|s| s.id) else { return };
        self.edit(tag, |p| if let Some(s) = p.overlays.iter_mut().find(|s| s.id == id) { f(s) });
    }

    pub fn split(&mut self) {
        let t = self.player.time();
        if !self.edit(None, |p| p.split(t)) { self.say("Move the line to the middle of a clip, then cut."); return; }
        if let Some((i, _)) = self.project.clip_at(snap(t) + 0.001) { self.sel = Some((Kind::Clip, self.project.clips[i].id)); }
    }
    pub fn delete(&mut self) {
        let Some((_, id)) = self.sel else { self.say("Click something first, then delete it."); return };
        self.edit(None, |p| p.remove(id));
        self.player.seek(self.player.time().min(self.project.len()));
    }
    pub fn duplicate(&mut self) {
        let Some((k, id)) = self.sel else { return };
        if let Some(new) = self.edit(None, |p| p.duplicate(id)) { self.sel = Some((k, new)); }
    }
    pub fn copy(&mut self) {
        let c = self.selected_clip().map(|c| Copied::Clip(Box::new(c.clone())))
            .or_else(|| self.selected_words().map(|w| Copied::Words(w.clone())))
            .or_else(|| self.selected_sound().map(|w| Copied::Sound(w.clone())))
            .or_else(|| self.selected_moment().map(|w| Copied::Moment(w.clone())))
            .or_else(|| self.selected_overlay().map(|w| Copied::Overlay(w.clone())));
        if c.is_some() { self.cut_buffer = c; self.say("Copied."); }
    }
    pub fn paste(&mut self) {
        let Some(c) = self.cut_buffer.clone() else { return };
        let t = self.player.time();
        let sel = self.edit(None, |p| {
            let id = p.fresh_id();
            match c {
                Copied::Clip(mut c) => {
                    c.id = id;
                    c.origin = id;
                    let at = p.clip_at(t).map_or(0, |(i, _)| i + 1);
                    p.edit_clips(|p| p.clips.insert(at, *c));
                    (Kind::Clip, id)
                }
                Copied::Words(mut w) => { w.id = id; w.start = t; p.words.push(w); (Kind::Words, id) }
                Copied::Sound(mut w) => { w.id = id; w.start = t; p.sounds.push(w); (Kind::Sound, id) }
                Copied::Moment(mut w) => { w.id = id; w.start = t; p.moments.push(w); (Kind::Moment, id) }
                Copied::Overlay(mut w) => { w.id = id; w.start = t; p.overlays.push(w); (Kind::Overlay, id) }
            }
        });
        self.select(Some(sel));
    }

    /// Start and length of an item.
    pub fn span(&self, id: u64) -> (f64, f64) {
        let p = &self.project;
        p.words.iter().find(|x| x.id == id).map(|x| (x.start, x.len))
            .or_else(|| p.sounds.iter().find(|x| x.id == id).map(|x| (x.start, x.len)))
            .or_else(|| p.moments.iter().find(|x| x.id == id).map(|x| (x.start, x.len)))
            .or_else(|| p.overlays.iter().find(|x| x.id == id).map(|x| (x.start, x.len)))
            .unwrap_or_default()
    }
    pub fn set_transition(&mut self, name: &'static str) {
        let Some(id) = self.target() else { return };
        self.clip(None, false, |c| c.transition = name.into());
        // Show it happening.
        if let Some(i) = self.project.clip_index(id) { let t = self.project.clip_start(i) + self.project.clips[i].transition_len * 0.5; self.seek(t); }
    }
    pub fn transition_everywhere(&mut self) {
        let Some(c) = self.target().and_then(|id| self.project.clips.iter().find(|c| c.id == id)).cloned() else { return };
        self.edit(None, |p| for x in p.clips.iter_mut().skip(1) { x.transition = c.transition.clone(); x.transition_len = c.transition_len; });
        self.say("Done for every clip.");
    }

    /// Move an item's start, sticking to nearby cuts and the playhead.
    pub fn slide(&mut self, id: u64, to: f64, tag: &str) {
        let near = f64::from(7.0 / self.zoom);
        let mut stops = vec![0.0, self.player.time()];
        for i in 0..self.project.clips.len() { stops.push(self.project.clip_start(i)); }
        let end = (self.project.len() - 0.1).max(0.0);
        let to = stops.into_iter().filter(|s| (s - to).abs() < near).min_by(|a, b| (a - to).abs().total_cmp(&(b - to).abs())).unwrap_or(to);
        let to = snap(to.clamp(0.0, end));
        self.edit(Some(tag), |p| {
            for w in p.words.iter_mut().filter(|w| w.id == id) { w.start = to; }
            for w in p.sounds.iter_mut().filter(|w| w.id == id) { w.start = to; }
            for w in p.moments.iter_mut().filter(|w| w.id == id) { w.start = to; }
            for w in p.overlays.iter_mut().filter(|w| w.id == id) { w.start = to; }
        });
    }
    /// Drag an item's right edge.
    pub fn stretch(&mut self, id: u64, len: f64, tag: &str) {
        let len = snap(len).max(0.2);
        self.edit(Some(tag), |p| {
            for w in p.words.iter_mut().filter(|w| w.id == id) { w.len = len; }
            for w in p.sounds.iter_mut().filter(|w| w.id == id) { w.len = len.min(w.source_len - w.from).max(0.1); }
            for w in p.moments.iter_mut().filter(|w| w.id == id) { w.len = len; }
            for w in p.overlays.iter_mut().filter(|w| w.id == id) { w.len = len; }
        });
    }
    /// Drag a clip's edge, in seconds of the finished video.
    pub fn trim(&mut self, id: u64, left: bool, from0: f64, to0: f64, by: f64, tag: &str) {
        self.edit(Some(tag), |p| p.edit_clips(|p| {
            let Some(c) = p.clips.iter_mut().find(|c| c.id == id) else { return };
            let by = snap(by) * c.speed;
            let least = MIN_CLIP * c.speed;
            let photo = c.media == Media::Photo;
            if photo {
                // A photo can last as long as you like.
                c.from = 0.0;
                c.to = (if left { to0 - from0 - by } else { to0 - from0 + by }).clamp(least, 600.0);
                c.source_len = c.source_len.max(c.to);
            } else if left {
                c.from = (from0 + by).clamp(0.0, to0 - least);
            } else {
                c.to = (to0 + by).clamp(from0 + least, c.source_len.max(from0 + least));
            }
        }));
    }

    pub fn toggle_play(&mut self) {
        self.follow = true;
        self.player.try_sound(None);
        if self.player.playing() { self.player.pause() } else { self.player.play() }
    }
    pub fn seek(&mut self, t: f64) { self.player.seek(snap(t.max(0.0))); self.seen_time = self.player.time(); }
    pub fn step(&mut self, by: f64) { self.player.pause(); self.seek(self.player.time() + by); }
    pub fn fit_zoom(&mut self) {
        let len = self.project.len() as f32;
        if len > 0.0 { self.zoom = ((self.view_w - 80.0) / len).clamp(3.0, 240.0); }
    }

    // ---- adding ----

    pub fn import(&mut self, files: Vec<PathBuf>, at: Option<f64>, overlay: bool) {
        if files.is_empty() { return; }
        self.job(move || Done::Imported {
            files: files.into_iter().map(|p| { let i = media::probe(&p); (p, i) }).collect(), at, overlay,
        });
    }

    fn imported(&mut self, files: Vec<(PathBuf, Result<media::Info, String>)>, at: Option<f64>, overlay: bool) {
        let mut errors = Vec::new();
        let (mut last, first) = (None, self.project.is_empty());
        let t = at.unwrap_or_else(|| self.player.time());
        let good: Vec<_> = files.into_iter().filter_map(|(p, i)| match i { Ok(i) => Some((p, i)), Err(e) => { errors.push(e); None } }).collect();
        self.edit(None, |p| for (path, i) in good {
            let id = p.fresh_id();
            last = Some(match i.media {
                Some(media) if overlay => {
                    let len = if media == Media::Photo { 3.0 } else { i.len };
                    p.overlays.push(Overlay { id, path, media, width: i.width, height: i.height, hdr: i.hdr, source_len: i.len, start: t, len, ..Default::default() });
                    (Kind::Overlay, id)
                }
                Some(media) => {
                    let len = if media == Media::Photo { 3.0 } else { i.len };
                    let fit = fit_for(p.shape, i.width, i.height);
                    let motion = if media == Media::Photo { "Slow zoom in".to_owned() } else { String::new() };
                    p.clips.push(Clip { id, origin: id, path, media, width: i.width, height: i.height, has_audio: i.has_audio, hdr: i.hdr, source_len: len, to: len, fit, motion, ..Default::default() });
                    (Kind::Clip, id)
                }
                None => {
                    let kind = if i.len > 20.0 { SoundKind::Music } else { SoundKind::Effect };
                    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    p.sounds.push(Sound { id, name, source: path.to_string_lossy().into_owned(), kind, start: if kind == SoundKind::Music { 0.0 } else { t }, len: i.len, source_len: i.len, volume: if kind == SoundKind::Music { 0.5 } else { 1.0 }, ..Default::default() });
                    (Kind::Sound, id)
                }
            });
        });
        self.trim_music();
        if last.is_some() { self.select(last); }
        if first { self.fit_zoom(); }
        if let Some(e) = errors.first() {
            self.warn(if errors.len() > 1 { format!("{e} ({} more files had problems.)", errors.len() - 1) } else { e.clone() });
        }
    }
    /// Music never runs on past the pictures.
    pub(crate) fn trim_music(&mut self) {
        let end = self.project.len();
        if end > 0.0 {
            for s in self.project.sounds.iter_mut().filter(|s| s.kind == SoundKind::Music && s.start + s.len > end) { s.len = (end - s.start).max(0.2); }
            self.player.show(&self.project);
        }
    }

    fn need_video(&mut self) -> bool {
        if self.project.is_empty() { self.say("Add a video or photo first."); self.tab = Tab::Add; }
        self.project.is_empty()
    }

    /// The first height with nothing else on it while these words are up.
    fn free_height(&self, y: f32, start: f64, len: f64) -> f32 {
        let taken = |y: f32| self.project.words.iter().any(|w| w.start < start + len && w.start + w.len > start && (w.y - y).abs() < 0.13);
        [y, 0.3, 0.45, 0.6, 0.75, 0.15].into_iter().find(|y| !taken(*y)).unwrap_or(y)
    }
    pub fn add_words(&mut self, text: &str, style: &str, y: f32) {
        if self.need_video() { return; }
        let t = self.player.time().min((self.project.len() - 0.5).max(0.0));
        let len = 3.0f64.min(self.project.len() - t).max(0.5);
        let y = self.free_height(y, t, len);
        let (text, style) = (text.to_owned(), style.to_owned());
        let id = self.edit(None, |p| {
            let id = p.fresh_id();
            p.words.push(Words { id, text, style, start: t, len, y, ..Default::default() });
            id
        });
        self.select(Some((Kind::Words, id)));
    }
    pub fn add_builtin(&mut self, name: &str) {
        if self.need_video() { return; }
        let Some(s) = crate::sfx::builtin(name) else { return };
        let music = crate::sfx::BUILTINS.iter().any(|b| b.name == name && b.group == "Music");
        let kind = if music { SoundKind::Music } else { SoundKind::Effect };
        self.add_sound(name.to_owned(), format!("builtin:{name}"), kind, s.len() as f64 / 2.0 / f64::from(media::RATE), crate::sfx::credit(name).to_owned());
    }
    fn add_sound(&mut self, name: String, source: String, kind: SoundKind, len: f64, credit: String) {
        let music = kind == SoundKind::Music;
        let end = self.project.len();
        let t = if music { 0.0 } else { self.player.time().min((end - 0.2).max(0.0)) };
        let id = self.edit(None, |p| {
            let mut id = p.fresh_id();
            let mut start = t;
            loop {
                p.sounds.push(Sound { id, name: name.clone(), source: source.clone(), kind, start, len, source_len: len, volume: if music { 0.5 } else { 1.0 }, credit: credit.clone(), ..Default::default() });
                start += len;
                // Short built-in music repeats to cover the video.
                if !music || !source.starts_with("builtin:") || start >= end { break id; }
                id = p.fresh_id();
            }
        });
        self.trim_music();
        self.select(Some((Kind::Sound, id)));
    }
    pub fn listen(&mut self, name: &str) {
        self.player.pause();
        self.player.try_sound(crate::sfx::builtin(name));
    }

    /// A closing card, always at the end.
    fn card(&mut self, text: &str) {
        let path = self.data.join("cards").join("card-black.jpg");
        let data = include_bytes!("../assets/cards/black.jpg");
        if !path.is_file() && (std::fs::create_dir_all(self.data.join("cards")).is_err() || std::fs::write(&path, data).is_err()) {
            self.warn("The card couldn't be made. Is the disk full?");
            return;
        }
        let text = text.to_owned();
        let (id, start) = self.edit(None, |p| {
            let (id, w, s) = (p.fresh_id(), p.fresh_id(), p.fresh_id());
            let start = p.len();
            p.edit_clips(|p| p.clips.push(Clip { id, origin: id, path, media: Media::Photo, width: 1080, height: 1080, source_len: 2.5, to: 2.5, motion: "Slow zoom in".into(), ..Default::default() }));
            p.words.push(Words { id: w, text, start: start + 0.1, len: 2.4, style: "Fancy".into(), anim: "Slide up".into(), y: 0.48, size: 1.25, ..Default::default() });
            p.sounds.push(Sound { id: s, name: "Dun dun dun".into(), source: "builtin:Dun dun dun".into(), start, len: 2.5, source_len: 3.6, volume: 0.9, ..Default::default() });
            (w, start)
        });
        self.select(Some((Kind::Words, id)));
        self.seek(start + 0.6);
    }

    // ---- YouTube ----

    // ---- favourites ----

    /// The selected clip or sound, as it would be kept.
    fn to_keep(&self) -> Option<Favourite> {
        self.selected_clip().map(Favourite::of_clip).or_else(|| self.selected_sound().and_then(Favourite::of_sound))
    }
    /// Whether the selected clip or sound is kept already. None when it can't be.
    pub fn is_favourite(&self) -> Option<bool> { self.to_keep().map(|x| self.favourites.iter().any(|f| f.same(&x))) }
    pub fn toggle_favourite(&mut self) {
        let Some(x) = self.to_keep() else { return };
        if let Some(i) = self.favourites.iter().position(|f| f.same(&x)) { self.drop_favourite(i); return; }
        let place = if x.is_sound() { "Sounds" } else { "Add" };
        self.favourites.insert(0, x);
        if self.keep_favourites() { self.say(format!("Saved. Find it under {place}, in any video.")); }
        self.fetch_pictures();
    }
    /// Forgets it. Videos that use it keep it, and so does the disk.
    pub fn drop_favourite(&mut self, i: usize) {
        if i >= self.favourites.len() { return; }
        let f = self.favourites.remove(i);
        if self.keep_favourites() { self.say(format!("\"{}\" is no longer a favourite.", f.name())); }
    }
    fn keep_favourites(&mut self) -> bool {
        let ok = favourites::save(&self.data, &self.favourites).is_ok();
        if !ok { self.warn("Your favourites couldn't be saved. Is the disk full?"); }
        ok
    }
    pub fn add_favourite(&mut self, i: usize) {
        let Some(f) = self.favourites.get(i).cloned() else { return };
        if f.is_sound() && self.need_video() { return; }
        if !f.path().is_file() { self.warn(format!("\"{}\" isn't on this computer any more. It may have been moved or deleted.", f.name())); return; }
        match f {
            Favourite::Clip(c) => {
                let first = self.project.is_empty();
                let id = self.edit(None, |p| {
                    let id = p.fresh_id();
                    let (w, h) = c.turned_size();
                    p.clips.push(Clip { id, origin: id, fit: fit_for(p.shape, w, h), ..c });
                    id
                });
                self.trim_music();
                self.select(Some((Kind::Clip, id)));
                if first { self.fit_zoom(); }
                self.say("Clip added at the end. Drag it where you want it.");
            }
            Favourite::Sound(s) => {
                let start = if s.kind == SoundKind::Music { 0.0 } else { self.player.time().min((self.project.len() - 0.2).max(0.0)) };
                let id = self.edit(None, |p| { let id = p.fresh_id(); p.sounds.push(Sound { id, start, ..s }); id });
                self.trim_music();
                self.select(Some((Kind::Sound, id)));
            }
        }
    }
    pub fn hear_favourite(&mut self, i: usize) {
        let Some(Favourite::Sound(s)) = self.favourites.get(i).cloned() else { return };
        self.job(move || Done::Heard(Arc::new(media::decode_audio(Path::new(&s.source), s.from, s.len.min(12.0), 1.0))));
    }

    pub fn add_card(&mut self, text: &str) { if !self.need_video() { self.card(text); } }

    pub fn add_moment(&mut self, name: &str) {
        if self.need_video() { return; }
        // movement, effect, look, seconds, [(sound, delay)], words, style, animation
        type Recipe = (&'static str, &'static str, &'static str, f64, &'static [(&'static str, f64)], &'static str, &'static str, &'static str);
        let r: Recipe = match name {
            "Wait, what?" => ("Punch in", "", "", 2.0, &[("Record scratch", 0.0)], "Wait, what?", "Meme", "Slam"),
            "Big laugh" => ("Shake", "", "", 2.4, &[("Big laugh", 0.0)], "😂", "Sticker", "Wobble"),
            "Dramatic" => ("Dramatic zoom", "Dark edges", "Black and white", 3.0, &[("Dun dun dun", 0.0)], "", "", ""),
            "Fail" => ("Slow zoom in", "", "Black and white", 3.0, &[("Sad trombone", 0.0)], "FAIL", "Alarm", "Drop"),
            "Sad" => ("Slow zoom in", "", "Sad", 5.0, &[("Soft piano", 0.0)], "😢", "Sticker", "Float"),
            "Awkward" => ("Slow zoom in", "", "", 3.5, &[("Crickets", 0.0)], "", "", ""),
            "Suspense" => ("Pulse", "Dark edges", "Moody", 3.4, &[("Heartbeat", 0.0)], "", "", ""),
            "Reveal" => ("", "Confetti", "", 3.0, &[("Drum roll", -2.35), ("Ta-da", 0.0)], "Ta-da!", "Comic", "Pop"),
            "Wow" => ("Slow zoom in", "Sparkles", "Dreamy", 2.2, &[("Magic", 0.0)], "✨", "Sticker", "Pop"),
            "Correct" => ("Punch in", "", "", 1.4, &[("Correct", 0.0)], "✅", "Sticker", "Pop"),
            "Wrong" => ("Shake", "Red alert", "", 1.2, &[("Wrong answer", 0.0)], "❌", "Sticker", "Slam"),
            "Take a photo" => ("Punch in", "Flash", "", 0.9, &[("Camera", 0.0)], "", "", ""),
            "Explosion" => ("Shake", "Flash", "", 1.8, &[("Boom", 0.0)], "💥", "Sticker", "Slam"),
            "Party" => ("Pulse", "Confetti", "Pop", 3.0, &[("Air horn", 0.0)], "🎉", "Sticker", "Wobble"),
            "Horror" => ("Slow zoom in", "Old film", "Night", 5.0, &[("Scary drone", 0.0)], "👻", "Sticker", "Fade"),
            _ => return,
        };
        let end = self.project.len();
        let t = self.player.time().min((end - 0.5).max(0.0));
        let len = r.3.min(end - t).max(0.3);
        let y = self.free_height(0.27, t, len);
        let id = self.edit(None, |p| {
            let id = p.fresh_id();
            p.moments.push(Moment { id, name: name.into(), start: t, len, motion: r.0.into(), fx: r.1.into(), look: r.2.into() });
            for (s, delay) in r.4 {
                let long = crate::sfx::builtin(s).map_or(1.0, |s| s.len() as f64 / 2.0 / f64::from(media::RATE));
                let id = p.fresh_id();
                let start = (t + delay).max(0.0);
                let soft = crate::sfx::BUILTINS.iter().any(|b| b.name == *s && b.group == "Music");
                p.sounds.push(Sound { id, name: (*s).into(), source: format!("builtin:{s}"), start, len: if soft { len } else { long }, source_len: long, credit: crate::sfx::credit(s).into(), ..Default::default() });
            }
            if !r.5.is_empty() {
                let id = p.fresh_id();
                p.words.push(Words { id, text: r.5.into(), start: t, len, style: r.6.into(), anim: r.7.into(), y, ..Default::default() });
            }
            id
        });
        self.select(Some((Kind::Moment, id)));
        self.follow = true;
        self.seek((t - 0.4).max(0.0));
    }

    /// Whether every clip that has sound is muted. None when no clip has any.
    pub fn all_muted(&self) -> Option<bool> {
        let mut with_sound = self.project.clips.iter().filter(|c| c.has_audio).peekable();
        with_sound.peek()?;
        Some(with_sound.all(|c| c.mute))
    }
    /// Silences the clips' own sound, or brings it back. Music, voice and added sounds stay.
    pub fn mute_all(&mut self) {
        let Some(on) = self.all_muted().map(|m| !m) else { return };
        self.edit(None, |p| for c in p.clips.iter_mut().filter(|c| c.has_audio) { c.mute = on });
    }

    pub fn freeze(&mut self) {
        let t = self.player.time();
        let Some((i, into)) = self.project.clip_at(t) else { self.need_video(); return };
        let c = self.project.clips[i].clone();
        if c.media == Media::Photo { self.say("That is already a still photo."); return; }
        let at = c.from + into * c.speed;
        let to = self.data.join("stills").join(format!("{}-{}.png", c.name(), (at * 1000.0) as u64));
        self.job(move || {
            let r = media::save_still(&c.path, at, c.hdr, &to).map(|()| to);
            Done::Frozen { clip: c.id, at: t, result: r }
        });
    }

    pub fn remove_pauses(&mut self) {
        let Some(c) = self.target().and_then(|id| self.project.clips.iter().find(|c| c.id == id)).cloned() else { self.need_video(); return };
        if !c.has_audio { self.say("This clip has no sound, so there are no pauses to find."); return; }
        self.say("Listening for pauses…");
        self.job(move || Done::Pauses(c.id, audio::talking(&media::decode_audio(&c.path, c.from, c.to - c.from, 1.0), c.from)));
    }

    /// Spread typed captions over the parts where somebody is talking.
    pub fn add_captions(&mut self) {
        let text = self.captions.text.trim().to_owned();
        if text.is_empty() || self.need_video() { return; }
        let mut p = self.project.clone();
        p.sounds.retain(|s| s.kind == SoundKind::Voice);
        self.job(move || Done::Captions(text, audio::talking(&audio::Shelf::default().mix(&p, true), 0.0)));
    }

    pub fn search_online(&mut self) {
        let q = self.search.text.trim().to_owned();
        if q.is_empty() { return; }
        self.searching = true;
        self.online = None;
        self.search_no += 1;
        let (n, key) = (self.search_no, self.freesound.clone());
        self.job(move || Done::Found(n, online::search(&q, &key)));
    }
    pub fn fetch(&mut self, f: &Found, add: bool) {
        if add && self.need_video() { return; }
        if !self.fetching.insert(f.url.clone()) { return; }
        let (f, folder) = (f.clone(), self.data.join("sounds"));
        self.job(move || { let result = online::download(&f, &folder); Done::Downloaded { found: f, result, add } });
    }
    pub fn save_key(&mut self) {
        self.freesound = self.key.text.trim().to_owned();
        let _ = std::fs::create_dir_all(&self.data);
        if std::fs::write(self.data.join("freesound-key.txt"), &self.freesound).is_ok() { self.say("Freesound key saved."); }
    }

    // ---- pictures for the interface ----

    fn want_strip(&mut self, path: &Path) {
        if self.unseen || self.strips.contains_key(path) { return; }
        self.strips.insert(path.to_owned(), Vec::new());
        let path = path.to_owned();
        self.job(move || {
            let f = media::probe(&path).ok().and_then(|i| {
                let m = i.media?;
                let n = ((i.len / 2.0).ceil() as usize).clamp(4, 40);
                Some(media::thumbnails(&path, m, i.len, 96, n, i.hdr, f64::from(i.width) / f64::from(i.height)))
            }).unwrap_or_default();
            Done::Strip(path, f)
        });
    }
    fn fetch_pictures(&mut self) {
        if self.unseen { return; }
        let mut paths: Vec<PathBuf> = self.project.clips.iter().map(|c| c.path.clone()).chain(self.project.overlays.iter().map(|o| o.path.clone())).collect();
        paths.extend(self.favourites.iter().filter(|f| !f.is_sound()).map(|f| f.path().to_owned()));
        paths.dedup();
        for p in paths { self.want_strip(&p); }
        let sources: Vec<String> = self.project.sounds.iter().map(|s| s.source.clone())
            .chain(self.project.clips.iter().filter(|c| c.has_audio && c.source_len < 1200.0).map(|c| c.path.to_string_lossy().into_owned())).collect();
        for s in sources {
            if self.bars.contains_key(&s) { continue; }
            self.bars.insert(s.clone(), Vec::new());
            self.job(move || {
                let a: Samples = match s.strip_prefix("builtin:") {
                    Some(n) => crate::sfx::builtin(n).unwrap_or_default(),
                    None => Arc::new(media::decode_audio(Path::new(&s), 0.0, 1200.0, 1.0)),
                };
                let n = ((a.len() / 96_000) * 12).clamp(24, 3000);
                Done::Bars(s, audio::bars(&a, n))
            });
        }
    }
    /// How each lettering style looks.
    fn want_styles(&mut self) {
        if self.unseen || self.samples.contains_key("style:Bold") { return; }
        for st in crate::render::text::STYLES {
            let mut f = crate::render::paint(270, 124, |x, y| { let k = (x + y) as f32 / 394.0; [74.0 + 34.0 * k, 80.0 + 34.0 * k, 92.0 + 34.0 * k] });
            let w = Words { text: "Hello".into(), style: st.name.into(), anim: String::new(), x: 0.5, y: 0.5, size: 4.2, len: 9.0, ..Default::default() };
            crate::render::text::Letters::default().draw(&mut f, &w, 1.0);
            self.samples.insert(format!("style:{}", st.name), Pixels::from_rgba(270, 124, f.data));
        }
    }
    /// Little pictures of every effect, made from this very video.
    pub fn want_samples(&mut self) {
        let Some(c) = self.target().and_then(|id| self.project.clips.iter().find(|c| c.id == id)).cloned() else { return };
        if self.samples_of.as_ref() == Some(&c.path) { return; }
        self.samples_of = Some(c.path.clone());
        self.job(move || {
            let t = if c.media == Media::Photo { 0.0 } else { (c.from + c.to) / 2.0 };
            let (w, h) = c.turned_size();
            let k = (150.0 / f64::from(w.max(1))).max(150.0 / f64::from(h.max(1)));
            let s = media::Source { path: c.path.clone(), media: c.media, turn: c.turn, flip: c.flip, hdr: c.hdr, speed: 1.0, w: (f64::from(w) * k) as usize / 2 * 2, h: (f64::from(h) * k) as usize / 2 * 2 };
            let full = media::Readers::default().get(1, &s, t);
            let (ox, oy) = ((full.w - 144) / 2, (full.h - 144) / 2);
            let pic = crate::render::paint(144, 144, |x, y| { let c = full.at(x + ox, y + oy); [c[0], c[1], c[2]].map(f32::from) });
            let other = { let mut f = pic.clone(); color::Grade::look("Sunset").apply(&mut f); crate::render::each(&mut f, |_, _, c| [c[2] * 0.7 + 60.0, c[0] * 0.5 + 40.0, c[1] * 0.7 + 80.0]); f };
            let mut v = Vec::new();
            for (n, _) in fx::FX { v.push((format!("fx:{n}"), fx::sample_of(n, &pic, 144, 144))); }
            for (n, g) in color::LOOKS { let mut f = pic.clone(); g.apply(&mut f); v.push((format!("look:{n}"), f)); }
            for (n, _) in transition::TRANSITIONS { v.push((format!("cut:{n}"), if n.is_empty() { pic.clone() } else { transition::blend(n, &pic, &other, 0.45) })); }
            Done::Samples(c.path, v)
        });
    }

    // ---- finished work ----

    fn finish(&mut self, d: Done) {
        match d {
            Done::Imported { files, at, overlay } => self.imported(files, at, overlay),
            Done::Strip(p, f) => { self.strips.insert(p, f.into_iter().map(|f| Pixels::from_rgba(f.w as u32, f.h as u32, f.data)).collect()); }
            Done::Bars(s, b) => { self.bars.insert(s, b); }
            Done::Samples(of, v) => if self.samples_of.as_ref() == Some(&of) {
                self.samples.retain(|n, _| n.starts_with("style:"));
                self.samples.extend(v.into_iter().map(|(n, f)| (n, Pixels::from_rgba(f.w as u32, f.h as u32, f.data))));
            },
            Done::Found(n, r) => if n == self.search_no { self.searching = false; self.online = Some(r); },
            Done::Downloaded { found, result, add } => {
                self.fetching.remove(&found.url);
                match result {
                    Err(e) => self.warn(e),
                    Ok((path, len)) if add => {
                        let kind = if len > 20.0 { SoundKind::Music } else { SoundKind::Effect };
                        self.add_sound(found.title, path.to_string_lossy().into_owned(), kind, len, found.credit);
                    }
                    Ok((path, _)) => {
                        self.player.pause();
                        self.player.try_sound(Some(Arc::new(media::decode_audio(&path, 0.0, 12.0, 1.0))));
                    }
                }
            }
            Done::Pauses(id, parts) => {
                if parts.is_empty() { self.say("No talking was found in this clip."); return; }
                let mut next = self.project.clone();
                next.keep_parts(id, &parts);
                let saved = self.project.len() - next.len();
                if saved < 0.3 { self.say("No long pauses here. It already flows well."); }
                else { self.edit(None, |p| *p = next); self.say(format!("Removed {} and made it {saved:.1} seconds shorter. Undo brings it back.", plural(parts.len().saturating_sub(1).max(1), "pause"))); }
            }
            Done::Frozen { clip, at, result } => match result {
                Err(e) => self.warn(e),
                Ok(path) => {
                    let Some(c) = self.project.clips.iter().find(|c| c.id == clip).cloned() else { return };
                    let new = self.edit(None, |p| {
                        p.split(at);
                        let i = p.clip_at(at).map_or(0, |(i, into)| if into > 0.05 { i + 1 } else { i });
                        let id = p.fresh_id();
                        let still = Clip { id, origin: id, path, media: Media::Photo, has_audio: false, hdr: false, source_len: 1.5, from: 0.0, to: 1.5, speed: 1.0, motion: "Punch in".into(), transition: String::new(), cut: c.cut.as_ref().map(|_| Mask::default()), ..c };
                        p.edit_clips(|p| p.clips.insert(i, still));
                        id
                    });
                    self.select(Some((Kind::Clip, new)));
                }
            },
            Done::Heard(s) => { self.player.pause(); self.player.try_sound(Some(s)); }
            Done::Captions(text, parts) => self.captioned(&text, &parts),
            Done::Tube(no, r) => self.tube_found(no, r),
            Done::Pictures(id, every, all) => self.tube_pictures(&id, every, all),
            Done::Watchable(id, yes) => self.tube_watchable(&id, yes),
            Done::Tubed { no, video, sound, result } => if self.tube_answer(no) {
                match result {
                    Err(e) => self.tube.error = Some(e),
                    Ok((path, i)) if sound => {
                        self.tube.pick = None;
                        let kind = if i.len > 20.0 { SoundKind::Music } else { SoundKind::Effect };
                        self.add_sound(video.title.clone(), path.to_string_lossy().into_owned(), kind, i.len, video.credit());
                        self.say("Sound added. Drag it where you want it.");
                    }
                    Ok((path, i)) => {
                        self.tube.pick = None;
                        self.imported(vec![(path, Ok(i))], None, false);
                        if let Some((Kind::Clip, id)) = self.sel && let Some(c) = self.project.clips.iter_mut().find(|c| c.id == id) { c.credit = video.credit(); }
                        self.say("Clip added at the end. Press the star to keep it for other videos too.");
                    }
                }
            },
            Done::Cut { no, id, of, result } => {
                if self.cutting.as_ref().is_none_or(|c| c.no != no) { return; }
                self.cutting = None;
                match result {
                    Ok(m) => {
                        // Not an edit of its own: undo goes straight back to before it was asked for.
                        let p = &mut self.project;
                        for cut in p.clips.iter_mut().filter(|c| c.path == of).map(|c| &mut c.cut).chain(p.overlays.iter_mut().filter(|o| o.path == of).map(|o| &mut o.cut)).filter(|c| c.is_some()) { *cut = Some(m.clone()); }
                        self.changed();
                    }
                    Err(e) => {
                        self.keep_background(id);
                        if e != cutout::STOPPED { self.warn(e); }
                    }
                }
            }
            Done::Smoothed { no, id, of, result } => {
                if self.cutting.as_ref().is_none_or(|c| c.no != no) { return; }
                self.cutting = None;
                match result {
                    Ok(m) => {
                        for c in self.project.clips.iter_mut().filter(|c| c.path == of && c.smooth.is_some() && m.covers(c.from, c.to, c.source_len, c.speed)) { c.smooth = Some(m.clone()); }
                        self.changed();
                    }
                    Err(e) => {
                        self.edit(None, |p| for c in p.clips.iter_mut().filter(|c| c.id == id) { c.smooth = None; });
                        if e != cutout::STOPPED { self.warn(e); }
                    }
                }
            }
            Done::Behind(id, path, r) => match r {
                Ok(i) if i.media == Some(Media::Photo) => self.edit(None, |p| if let Some(c) = p.clips.iter_mut().find(|c| c.id == id) { c.behind = Behind::Photo { path, width: i.width, height: i.height }; }),
                Ok(_) => self.warn("Choose a photo to go behind."),
                Err(e) => self.warn(e),
            },
            Done::Exported(r) => self.saving = Some(match r { Ok(p) => Saving::Done(p), Err(e) if e == "Stopped." => { self.saving = None; return }, Err(e) => Saving::Failed(e) }),
        }
    }

    fn captioned(&mut self, text: &str, parts: &[(f64, f64)]) {
        // Short lines read best on a phone: at most five words each.
        let mut lines: Vec<String> = Vec::new();
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let w: Vec<&str> = l.split_whitespace().collect();
            let n = w.len().div_ceil(5).max(1);
            for c in w.chunks(w.len().div_ceil(n)) { lines.push(c.join(" ")); }
        }
        let end = self.project.len();
        let parts = if parts.is_empty() { vec![(0.0, end)] } else { parts.to_vec() };
        let talk: f64 = parts.iter().map(|p| p.1 - p.0).sum();
        let letters: usize = lines.iter().map(|l| l.chars().count() + 3).sum();
        // Turn "seconds of talking" into a time in the video.
        let at = |mut s: f64| { for p in &parts { let d = p.1 - p.0; if s <= d { return p.0 + s; } s -= d; } parts.last().map_or(end, |p| p.1) };
        let old = self.project.words.iter().find(|w| w.caption).cloned();
        let id = self.edit(None, |p| {
            p.words.retain(|w| !w.caption);
            let (mut done, mut first) = (0usize, 0);
            for l in lines {
                let n = l.chars().count() + 3;
                let (a, b) = (at(talk * done as f64 / letters as f64 + 0.001), at(talk * (done + n) as f64 / letters as f64));
                done += n;
                let id = p.fresh_id();
                if first == 0 { first = id; }
                let base = old.clone().unwrap_or(Words { style: "Bold".into(), anim: "Highlight words".into(), y: 0.7, size: 0.95, ..Default::default() });
                p.words.push(Words { id, text: l, start: snap(a), len: (snap(b) - snap(a)).max(0.2), caption: true, ..base });
            }
            first
        });
        self.show_captions = false;
        self.select(Some((Kind::Words, id)));
        self.say("Captions added where you talk. Drag any that need to move.");
    }

    // ---- taking away the background ----

    /// Ask for it, or put the background back.
    pub fn cut_out(&mut self) {
        let Some((kind, id)) = self.sel else { return };
        let on = match kind { Kind::Clip => self.selected_clip().is_some_and(|c| c.cut.is_some()), Kind::Overlay => self.selected_overlay().is_some_and(|o| o.cut.is_some()), _ => return };
        if on {
            if self.cutting.as_ref().is_some_and(|c| c.id == id) { self.stop_cutting(); }
            self.keep_background(id);
            return;
        }
        self.edit(None, |p| {
            for c in p.clips.iter_mut().filter(|c| c.id == id) { c.cut = Some(Mask::default()); }
            for o in p.overlays.iter_mut().filter(|o| o.id == id) { o.cut = Some(Mask::default()); o.green = false; }
        });
    }
    fn keep_background(&mut self, id: u64) {
        self.edit(None, |p| {
            for c in p.clips.iter_mut().filter(|c| c.id == id) { c.cut = None; }
            for o in p.overlays.iter_mut().filter(|o| o.id == id) { o.cut = None; }
        });
    }
    /// Ask for a clip to be steadied, or show it as it was filmed again.
    pub fn make_smooth(&mut self) {
        let Some(c) = self.selected_clip() else { return };
        let (id, on) = (c.id, c.smooth.is_some());
        if on && self.cutting.as_ref().is_some_and(|c| c.id == id) { self.stop_cutting(); }
        self.clip(None, false, |c| c.smooth = if on { None } else { Some(Smooth::default()) });
    }
    /// How far along smoothing is for this clip, 0 to 1. Nothing when it isn't waiting.
    pub fn smooth_progress(&self, id: u64) -> Option<f32> {
        if !smooth_jobs(&self.project).any(|j| j.0 == id) { return None; }
        Some(self.cutting.as_ref().filter(|c| c.id == id).map_or(0.0, |c| c.progress.load(Ordering::Relaxed) as f32 / 1000.0))
    }
    fn stop_cutting(&mut self) {
        if let Some(c) = self.cutting.take() { c.stop.store(true, Ordering::Relaxed); }
    }
    pub fn behind(&mut self, b: Behind) { self.clip(None, false, |c| c.behind = b); }
    pub fn behind_photo(&mut self, path: PathBuf) {
        let Some((Kind::Clip, id)) = self.sel else { return };
        self.job(move || { let i = media::probe(&path); Done::Behind(id, path, i) });
    }
    /// How far along it is for this clip, 0 to 1. Nothing when it isn't waiting.
    pub fn cut_progress(&self, id: u64) -> Option<f32> {
        if let Some(c) = &self.cutting && c.id == id { return Some(c.progress.load(Ordering::Relaxed) as f32 / 1000.0); }
        cut_jobs(&self.project).any(|j| j.0 == id).then_some(0.0)
    }
    fn to_cut(&self) -> Option<(u64, cutout::Job)> { cut_jobs(&self.project).next() }

    /// Start the next clip that needs it, one at a time. Trimming a clip outwards asks again.
    fn follow_cutting(&mut self) -> bool {
        if self.cutting.is_some() { return true; }
        // Wait for a drag to finish.
        if self.home || self.dirty_since.is_some() { return false; }
        let cut = self.to_cut();
        let flow = if cut.is_none() { smooth_jobs(&self.project).next() } else { None };
        let Some(id) = cut.as_ref().map(|j| j.0).or(flow.as_ref().map(|j| j.0)) else { return false };
        self.cut_no += 1;
        let (no, progress, stop) = (self.cut_no, Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        self.cutting = Some(Cutting { id, no, progress: progress.clone(), stop: stop.clone() });
        let data = self.data.clone();
        let show = move |v: f32| progress.store((v * 1000.0) as u32, Ordering::Relaxed);
        if let Some((_, job)) = cut {
            self.job(move || Done::Cut { no, id, of: job.path.clone(), result: cutout::prepare(&job, &data.join("cutouts"), &stop, show) });
        } else if let Some((_, job)) = flow {
            self.job(move || Done::Smoothed { no, id, of: job.path.clone(), result: smooth::prepare(&job, &data.join("smooth"), &stop, show) });
        }
        true
    }

    // ---- recording a voice ----

    pub fn record(&mut self) {
        if self.take.is_some() || self.need_video() { return; }
        self.player.pause();
        self.player.try_sound(None);
        self.select(None);
        if self.player.time() > self.project.len() - 0.5 { self.seek(0.0); }
        match Take::new(&self.data.join("voice"), self.player.time()) {
            Ok(t) => { t.mic.start(); self.take = Some(t); }
            Err(_) => self.warn("The recording couldn't be saved. Is the disk full?"),
        }
    }
    /// The microphone opens first, then 3, 2, 1, then the video moves. So nothing said is missed.
    fn follow_take(&mut self) -> bool {
        let (now, playing) = (self.clock, self.player.playing());
        let Some(t) = &mut self.take else { return false };
        if let Some(why) = t.trouble() { self.drop_take(); self.warn(why); return true; }
        match t.step {
            Step::Opening => if t.mic.is_recording() { t.step = Step::Ready { until: now + crate::record::COUNT }; },
            Step::Ready { until } => if now >= until {
                t.step = Step::Talking;
                t.lead = t.mic.elapsed();
                self.follow = true;
                // Silent, so the microphone hears only the person.
                self.player.mute(true);
                self.player.play();
            },
            // The video ended, or the microphone was pulled out: keep what there is.
            Step::Talking => if !playing || !t.mic.is_recording() { self.end_take(); },
        }
        true
    }
    pub fn end_take(&mut self) {
        let Some(t) = self.take.take() else { return };
        self.player.pause();
        self.player.mute(false);
        if t.step != Step::Talking { let _ = t.mic.cancel(); return; }
        let made = match t.mic.stop() {
            Ok(r) => r,
            Err(_) => { self.warn("The recording couldn't be saved. Is the disk full?"); return; }
        };
        let len = (made.duration - t.lead).min(self.project.len() - t.start);
        if len < 0.3 { let _ = std::fs::remove_file(&made.path); self.say("That was too short to keep. Press Record to try again."); return; }
        let name = made.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let source = made.path.to_string_lossy().into_owned();
        let id = self.edit(None, |p| {
            let id = p.fresh_id();
            p.sounds.push(Sound { id, name, source, kind: SoundKind::Voice, start: t.start, len, source_len: made.duration, from: t.lead, volume: 1.0, ..Default::default() });
            id
        });
        self.select(Some((Kind::Sound, id)));
        self.seek(t.start);
        self.say("Your voice is in. Press Play to hear it, or Delete to try again.");
    }
    /// Stop and throw it away.
    pub fn drop_take(&mut self) {
        let Some(t) = self.take.take() else { return };
        self.player.pause();
        self.player.mute(false);
        let _ = t.mic.cancel();
        self.seek(t.start);
    }

    // ---- saving the video ----

    pub fn start_save(&mut self) {
        if self.need_video() { return; }
        if self.to_cut().is_none() && smooth_jobs(&self.project).next().is_some() { self.say("A clip is still being made smooth. Save when it has finished."); return; }
        if self.cutting.is_some() || self.to_cut().is_some() { self.say("The background is still being removed. Save when it has finished."); return; }
        self.player.pause();
        self.saving = Some(Saving::Choosing);
    }
    pub fn export_to(&mut self, mut to: PathBuf) {
        if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("mp4")) { to.as_mut_os_string().push(".mp4"); }
        self.saving = Some(Saving::Working);
        self.progress.store(0, Ordering::Relaxed);
        self.stop = Arc::default();
        let (p, q, progress, stop, waker) = (self.project.clone(), self.quality, self.progress.clone(), self.stop.clone(), self.waker.clone());
        self.job(move || Done::Exported(export::export(&p, &to, q, &stop, |v| {
            let v = (v * 1000.0) as u32;
            if progress.swap(v, Ordering::Relaxed) != v && let Some(w) = waker.get() { w(); }
        }).map(|()| to)));
    }
    pub fn stop_save(&mut self) { self.stop.store(true, Ordering::Relaxed); }
    pub fn progress(&self) -> f32 { self.progress.load(Ordering::Relaxed) as f32 / 1000.0 }
}

/// Everything whose background is still to be taken away.
pub fn cut_jobs(p: &Project) -> impl Iterator<Item = (u64, cutout::Job)> + '_ {
    let clips = p.clips.iter().filter_map(|c| {
        let m = c.cut.as_ref()?;
        (!m.covers(c.media, c.from, c.to, c.source_len)).then(|| (c.id, cutout::Job { path: c.path.clone(), media: c.media, hdr: c.hdr, width: c.width, height: c.height, turn: c.turn, source_len: c.source_len, from: c.from, to: c.to }))
    });
    let tops = p.overlays.iter().filter_map(|o| {
        let m = o.cut.as_ref()?;
        let to = if o.source_len > 0.0 { o.len.min(o.source_len) } else { o.len };
        (!m.covers(o.media, 0.0, to, o.source_len)).then(|| (o.id, cutout::Job { path: o.path.clone(), media: o.media, hdr: o.hdr, width: o.width, height: o.height, turn: 0, source_len: o.source_len, from: 0.0, to }))
    });
    clips.chain(tops)
}

/// Every clip still to be made smooth.
pub fn smooth_jobs(p: &Project) -> impl Iterator<Item = (u64, smooth::Job)> + '_ {
    let (w, h) = p.shape.size();
    p.clips.iter().filter(|c| c.media == Media::Video && c.cut.is_none() && c.smooth.is_some() && c.flowing().is_none()).map(move |c| {
        // As large as it is shown, and a little more for the part that is cropped away.
        let s = media::Source::of_clip(&Clip { fit: Fit::Fill, ..c.clone() }, w as usize, h as usize);
        let (sw, sh) = if c.turn % 2 == 1 { (s.h, s.w) } else { (s.w, s.h) };
        let k = (f64::from(c.width) / sw as f64).clamp(0.1, 1.15).min(3840.0 / sw.max(sh) as f64);
        let even = |v: usize| ((v as f64 * k / 2.0).round() as usize * 2).max(64);
        (c.id, smooth::Job { path: c.path.clone(), hdr: c.hdr, source_len: c.source_len, from: c.from, to: c.to, speed: c.speed, w: even(sw), h: even(sh) })
    })
}

pub fn plural(n: usize, what: &str) -> String { if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") } }

/// `1:05.2`
pub fn clock(t: f64) -> String {
    let tenths = (t * 10.0 + 1e-6) as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

