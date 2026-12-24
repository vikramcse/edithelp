//! Reading video, photos and sound through FFmpeg, run as a separate program.

use crate::project::{Clip, FPS, Media, Overlay};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const RATE: u32 = 48_000;

/// A picture: RGBA, top row first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn new(w: usize, h: usize) -> Frame {
        Frame { w, h, data: vec![0; w * h * 4] }
    }
    pub fn filled(w: usize, h: usize, c: [u8; 4]) -> Frame {
        Frame { w, h, data: c.repeat(w * h) }
    }
    pub fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.w + x) * 4;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }
}

fn find(tool: &str) -> PathBuf {
    installed(tool).unwrap_or_else(|| if cfg!(windows) { format!("{tool}.exe") } else { tool.to_owned() }.into())
}

/// Finds a helper program: shipped beside the app first, then installed on the computer.
pub fn installed(tool: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{tool}.exe") } else { tool.to_owned() };
    let mut dirs = Vec::new();
    if let Ok(me) = std::env::current_exe()
        && let Some(dir) = me.parent()
    {
        dirs.push(dir.to_owned());
        dirs.push(dir.join("../Resources"));
        dirs.push(dir.join("resources"));
        dirs.push(dir.join("tools"));
        dirs.push(dir.join("../Resources/tools"));
    }
    // An app opened from the Dock doesn't see the terminal's PATH.
    dirs.extend(std::env::var_os("PATH").iter().flat_map(std::env::split_paths));
    if !cfg!(windows) {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// A command that never flashes a console window on Windows.
pub fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c.stdin(Stdio::null()).stderr(Stdio::null());
    c
}

pub fn ffmpeg() -> Command {
    static P: OnceLock<PathBuf> = OnceLock::new();
    let mut c = quiet(P.get_or_init(|| find("ffmpeg")));
    c.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    c
}

/// A video watched straight from the internet: carry on after a hiccup, but don't wait forever.
fn from_internet(c: &mut Command, path: &Path) {
    if path.to_string_lossy().starts_with("https://") { c.args(["-rw_timeout", "15000000", "-reconnect", "1", "-reconnect_streamed", "1", "-reconnect_delay_max", "4"]); }
}

fn ffprobe() -> Command {
    static P: OnceLock<PathBuf> = OnceLock::new();
    quiet(P.get_or_init(|| find("ffprobe")))
}

pub fn have_ffmpeg() -> bool {
    static P: OnceLock<bool> = OnceLock::new();
    *P.get_or_init(|| {
        ffmpeg().arg("-version").stdout(Stdio::null()).status().is_ok_and(|s| s.success())
            && ffprobe().arg("-version").stdout(Stdio::null()).status().is_ok_and(|s| s.success())
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub media: Option<Media>,
    pub width: u32,
    pub height: u32,
    pub len: f64,
    pub has_audio: bool,
    pub hdr: bool,
}

const PHOTO: &[&str] = &["jpg", "jpeg", "png", "heic", "heif", "webp", "bmp", "gif", "tif", "tiff"];

/// What a file is. The error is a sentence to show.
/// iPhone photos are stored as a grid of small tiles, which FFmpeg only joins up when asked. Gives the
/// number of the group that is the photo itself (there can be others, for bright screens), and its
/// size the way up it is seen.
fn grid(path: &Path) -> Option<(usize, u32, u32)> {
    type Known = HashMap<PathBuf, Option<(usize, u32, u32)>>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    if let Some(g) = KNOWN.lock().ok()?.get_or_insert_default().get(path) { return *g; }
    let look = || {
        let out = ffprobe().args(["-v", "error", "-show_stream_groups", "-of", "json"]).arg(path).output().ok()?;
        let j: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        j["stream_groups"].as_array()?.iter().enumerate()
            .filter(|(_, g)| g["type"] == "Tile Grid" && g["disposition"]["dependent"] != 1)
            .filter_map(|(n, g)| {
                let size = |k: &str| g["components"][0][k].as_u64().filter(|v| *v > 0).map(|v| v as u32);
                let (w, h) = (size("width")?, size("height")?);
                // Newer versions of FFmpeg note the turn on the group, older ones on its first part.
                let (w, h) = if sideways(g) || sideways(&g["components"][0]) { (h, w) } else { (w, h) };
                Some((g["disposition"]["default"] == 1, u64::from(w) * u64::from(h), (n, w, h)))
            })
            .max_by_key(|(main, area, _)| (*main, *area)).map(|(_, _, g)| g)
    };
    let g = look();
    // A file that can't be read now may be readable later.
    if path.is_file() { KNOWN.lock().ok()?.get_or_insert_default().insert(path.to_owned(), g); }
    g
}

fn sideways(v: &serde_json::Value) -> bool {
    v["side_data_list"].as_array().is_some_and(|l| {
        l.iter().any(|d| d["rotation"].as_f64().is_some_and(|r| (r.abs() / 90.0).round() as i64 % 2 == 1))
    })
}

pub fn probe(path: &Path) -> Result<Info, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let bad = || format!("\"{name}\" couldn't be opened. It may be damaged, or not a video, photo or sound.");
    let mut c = ffprobe();
    from_internet(&mut c, path);
    let out = c
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json"])
        .arg(path)
        .output()
        .map_err(|_| "The video tools (FFmpeg) are missing.".to_owned())?;
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| bad())?;
    let streams = j["streams"].as_array().ok_or_else(bad)?;
    let kind = |k: &str| streams.iter().find(|s| s["codec_type"] == k && s["disposition"]["attached_pic"] != 1);
    let secs = |v: &serde_json::Value| v.as_str().and_then(|s| s.parse::<f64>().ok());
    let len = secs(&j["format"]["duration"]).unwrap_or(0.0);
    let has_audio = kind("audio").is_some();
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let Some(v) = kind("video") else {
        return if has_audio {
            Ok(Info { media: None, width: 0, height: 0, len, has_audio, hdr: false })
        } else {
            Err(bad())
        };
    };
    let (mut w, mut h) = (v["width"].as_u64().unwrap_or(0) as u32, v["height"].as_u64().unwrap_or(0) as u32);
    if sideways(v) {
        std::mem::swap(&mut w, &mut h);
    }
    if PHOTO.contains(&ext.as_str())
        && let Some((_, gw, gh)) = grid(path)
    {
        (w, h) = (gw, gh);
    }
    if w == 0 || h == 0 {
        return Err(bad());
    }
    let hdr = matches!(v["color_transfer"].as_str(), Some("arib-std-b67" | "smpte2084"));
    let photo = PHOTO.contains(&ext.as_str()) && !(ext == "gif" && len > 0.2);
    let media = if photo { Media::Photo } else { Media::Video };
    let len = if media == Media::Video { secs(&v["duration"]).filter(|d| *d > 0.0).unwrap_or(len) } else { 0.0 };
    if media == Media::Video && len <= 0.0 {
        return Err(bad());
    }
    Ok(Info { media: Some(media), width: w, height: h, len, has_audio: has_audio && media == Media::Video, hdr })
}

/// Everything needed to open a stream of pictures from one source.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub path: PathBuf,
    pub media: Media,
    pub turn: u8,
    pub flip: bool,
    pub hdr: bool,
    pub speed: f64,
    /// Output size.
    pub w: usize,
    pub h: usize,
}

fn even(v: f64) -> usize {
    ((v / 2.0).round() as usize * 2).max(2)
}

impl Source {
    /// A clip decoded just large enough for a `w` by `h` frame.
    pub fn of_clip(c: &Clip, w: usize, h: usize) -> Source {
        let (sw, sh) = c.turned_size();
        let (sw, sh) = (f64::from(sw.max(1)), f64::from(sh.max(1)));
        let (kx, ky) = (w as f64 / sw, h as f64 / sh);
        let k = if c.fit == crate::project::Fit::Fill { kx.max(ky) } else { kx.min(ky) };
        Source {
            path: c.path.clone(), media: c.media, turn: c.turn % 4, flip: c.flip, hdr: c.hdr,
            speed: c.speed, w: even(sw * k), h: even(sh * k),
        }
    }
    pub fn of_overlay(o: &Overlay, w: usize) -> Source {
        let ow = f64::from(o.scale) * w as f64;
        Source {
            path: o.path.clone(), media: o.media, turn: 0, flip: false, hdr: o.hdr, speed: 1.0,
            w: even(ow), h: even(ow * f64::from(o.height.max(1)) / f64::from(o.width.max(1))),
        }
    }

    fn filters(&self) -> String {
        let mut f = Vec::new();
        if self.media == Media::Video {
            // Phones record uneven frame rates; make every frame land on our grid.
            f.push(format!("setpts=PTS/{:.6}", self.speed));
            f.push(format!("fps={FPS}:start_time=0"));
        }
        match self.turn {
            1 => f.push("transpose=clock".into()),
            2 => f.push("hflip,vflip".into()),
            3 => f.push("transpose=cclock".into()),
            _ => {}
        }
        if self.flip {
            f.push("hflip".into());
        }
        let mut scale = format!("scale={}:{}:flags=bicubic+accurate_rnd+full_chroma_int", self.w, self.h);
        if self.hdr {
            scale.push_str(":out_transfer=bt709:out_primaries=bt709:intent=perceptual");
        }
        f.push(scale);
        f.push("setsar=1,format=rgba".into());
        f.join(",")
    }
}

/// A running decoder giving one picture per output frame.
pub struct Reader {
    pub source: Source,
    child: Child,
    out: ChildStdout,
    /// Source seconds the stream started from.
    start: f64,
    /// Index of the next frame it will give.
    next: u64,
    last: Option<Frame>,
    ended: bool,
}

impl Reader {
    pub fn open(source: Source, from: f64) -> std::io::Result<Reader> {
        let mut c = ffmpeg();
        if source.media == Media::Video {
            c.args(["-hwaccel", "auto"]);
            if from > 0.0005 {
                // A hair early: rounding up would skip the very frame asked for.
                c.args(["-ss", &format!("{:.4}", (from - 0.002).max(0.0))]);
            }
        }
        from_internet(&mut c, &source.path);
        c.arg("-i").arg(&source.path).args(["-an", "-sn", "-dn"]);
        let tiles = if source.media == Media::Photo { grid(&source.path) } else { None };
        match tiles {
            Some((n, ..)) => c.args(["-filter_complex", &format!("[0:g:{n}]{}[out]", source.filters()), "-map", "[out]"]),
            None => c.args(["-vf", &source.filters()]),
        };
        if source.media == Media::Photo {
            c.args(["-frames:v", "1"]);
        }
        let mut child = c.args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdout(Stdio::piped()).spawn()?;
        let out = child.stdout.take().expect("piped");
        Ok(Reader { source, child, out, start: from, next: 0, last: None, ended: false })
    }

    fn step(&mut self) -> bool {
        if self.ended {
            return false;
        }
        // Read into a spare so a short last read never tears the picture we hold.
        let mut spare = Frame::new(self.source.w, self.source.h);
        if self.out.read_exact(&mut spare.data).is_ok() {
            self.last = Some(spare);
            self.next += 1;
            true
        } else {
            self.ended = true;
            false
        }
    }

    /// The picture at `source_time`, or None if this stream can't reach it cheaply.
    /// Past the end it holds the last picture.
    pub fn get(&mut self, source_time: f64) -> Option<&Frame> {
        if self.source.media == Media::Photo {
            if self.last.is_none() {
                self.step();
            }
            return self.last.as_ref();
        }
        let want = ((source_time - self.start) / self.source.speed * FPS + 1e-3).floor();
        if want < -0.5 {
            return None;
        }
        let want = want.max(0.0) as u64;
        if want + 1 < self.next {
            return None; // already gone past
        }
        if want > self.next + 45 && !self.ended {
            return None; // a fresh seek is quicker than reading this far
        }
        while self.next <= want && self.step() {}
        self.last.as_ref()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Open streams, reused while time moves forward.
#[derive(Default)]
pub struct Readers {
    open: Vec<(u64, Reader, u64)>,
    tick: u64,
}

impl Readers {
    /// The picture of `key` at `t` source seconds. Black when the file is gone.
    pub fn get(&mut self, key: u64, source: &Source, t: f64) -> Frame {
        self.tick += 1;
        let tick = self.tick;
        if let Some(i) = self.open.iter().position(|(k, r, _)| *k == key && r.source == *source) {
            let slot = &mut self.open[i];
            slot.2 = tick;
            if let Some(f) = slot.1.get(t) {
                return f.clone();
            }
        }
        self.open.retain(|(k, ..)| *k != key);
        if self.open.len() >= 12 {
            let old = (0..self.open.len()).min_by_key(|&i| self.open[i].2).expect("not empty");
            self.open.swap_remove(old);
        }
        if let Ok(mut r) = Reader::open(source.clone(), t.max(0.0)) {
            let mut f = r.get(t).cloned();
            if f.is_none() && source.media == Media::Video {
                // Asked for the very end, past the last picture: step back to it.
                if let Ok(mut back) = Reader::open(source.clone(), (t - 0.5 * source.speed.max(1.0)).max(0.0)) {
                    f = back.get(t).cloned();
                    r = back;
                }
            }
            if let Some(f) = f {
                self.open.push((key, r, tick));
                return f;
            }
        }
        Frame::filled(source.w, source.h, [0, 0, 0, 255])
    }
    pub fn clear(&mut self) {
        self.open.clear();
    }
}

/// Small pictures spread evenly through a file, for the timeline.
pub fn thumbnails(path: &Path, media: Media, len: f64, height: usize, count: usize, hdr: bool, aspect: f64) -> Vec<Frame> {
    let w = even(height as f64 * aspect);
    let h = even(height as f64);
    let one = |t: f64| {
        let source = Source { path: path.to_owned(), media, turn: 0, flip: false, hdr, speed: 1.0, w, h };
        let mut r = Reader::open(source, t).ok()?;
        r.get(t).cloned()
    };
    if media == Media::Photo {
        return one(0.0).into_iter().collect();
    }
    use rayon::prelude::*;
    // A few at a time: each is its own FFmpeg.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().expect("threads");
    pool.install(|| (0..count).into_par_iter().filter_map(|i| one((i as f64 + 0.5) * len / count as f64)).collect())
}

/// One picture saved as a PNG, for freeze frames.
pub fn save_still(path: &Path, t: f64, hdr: bool, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let vf = if hdr { "scale=iw:ih:out_transfer=bt709:out_primaries=bt709:intent=perceptual" } else { "null" };
    let ok = ffmpeg()
        .args(["-y", "-ss", &format!("{t:.4}")]).arg("-i").arg(path)
        .args(["-frames:v", "1", "-vf", vf]).arg(to)
        .status().is_ok_and(|s| s.success());
    if ok && to.is_file() { Ok(()) } else { Err("That moment couldn't be frozen.".into()) }
}

/// Sound as stereo floats at 48 kHz. Speed keeps the voice's pitch.
pub fn decode_audio(path: &Path, from: f64, len: f64, speed: f64) -> Vec<f32> {
    let mut c = ffmpeg();
    from_internet(&mut c, path);
    c.args(["-ss", &format!("{from:.4}"), "-t", &format!("{len:.4}")]).arg("-i").arg(path).args(["-vn", "-sn", "-dn"]);
    if (speed - 1.0).abs() > 1e-3 {
        // atempo covers 0.5 to 2 cleanly, so chain it for more.
        let mut left = speed;
        let mut f = Vec::new();
        while left > 2.0 { f.push("atempo=2".to_owned()); left /= 2.0; }
        while left < 0.5 { f.push("atempo=0.5".to_owned()); left /= 0.5; }
        f.push(format!("atempo={left:.5}"));
        c.args(["-af", &f.join(",")]);
    }
    let Ok(out) = c.args(["-ac", "2", "-ar", "48000", "-f", "f32le", "-"]).output() else { return Vec::new() };
    out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()
}
