//! Finding the people in a picture, so what is behind them can be changed without a green screen.
//!
//! The same small network runs on the processor on macOS and Windows. It is too slow to run while a
//! video plays on an ordinary laptop, so each clip is done once, in the background, and the result
//! is kept as a small black and white video beside the projects.

use crate::media::{Frame, Reader, Source, ffmpeg};
use crate::project::{FPS, Mask, Media};
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::Tensor;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static MODEL: &[u8] = include_bytes!("../assets/models/modnet.onnx");
/// Short side of the picture the network sees.
const SHORT: f64 = 320.0;
/// Extra seconds done at each end, so small trims don't start it again.
const SPARE: f64 = 1.0;
pub const LONGEST: f64 = 600.0;
pub const STOPPED: &str = "Stopped.";

/// What to find people in.
#[derive(Clone, Debug)]
pub struct Job {
    pub path: PathBuf,
    pub media: Media,
    pub hdr: bool,
    /// Size of the file's own picture, before `turn`.
    pub width: u32,
    pub height: u32,
    pub turn: u8,
    pub source_len: f64,
    pub from: f64,
    pub to: f64,
}

fn network() -> Result<&'static Mutex<Session>, String> {
    static N: OnceLock<Result<Mutex<Session>, String>> = OnceLock::new();
    N.get_or_init(|| {
        let make = || -> ort::Result<Session> {
            // Leave room for the interface and playback.
            let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).clamp(1, 6);
            let env = ort::init().with_name("edithelp").build()?;
            Ok(Session::builder(&env)?.with_optimization_level(GraphOptimizationLevel::Level3)?.with_intra_threads(threads)?.commit_from_memory(MODEL)?)
        };
        make().map(Mutex::new).map_err(|_| "Background removal couldn't start on this computer.".to_owned())
    }).as_ref().map_err(Clone::clone)
}

/// How much of each point is a person, 0 to 255. Sides must be multiples of 32.
pub fn people(f: &Frame) -> Result<Vec<u8>, String> {
    let bad = |_| "The background couldn't be found in this one.".to_owned();
    let n = f.w * f.h;
    let mut x = vec![0.0f32; n * 3];
    for (i, px) in f.data.chunks_exact(4).enumerate() {
        for c in 0..3 { x[c * n + i] = f32::from(px[c]) / 127.5 - 1.0; }
    }
    let t = Tensor::from_array(([1usize, 3, f.h, f.w], x)).map_err(bad)?;
    let mut net = network()?.lock().unwrap_or_else(|e| e.into_inner());
    let (i, o) = (net.inputs()[0].name().to_owned(), net.outputs()[0].name().to_owned());
    let out = net.run(ort::inputs![i.as_str() => t]).map_err(bad)?;
    let (_, v) = out[o.as_str()].try_extract_tensor::<f32>().map_err(bad)?;
    if v.len() != n { return Err("The background couldn't be found in this one.".into()); }
    Ok(v.iter().map(|v| (v * 255.0 + 0.5) as u8).collect())
}

/// The size the network works at: near [`SHORT`], in steps it accepts.
fn size(w: u32, h: u32) -> (usize, usize) {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let k = SHORT / w.min(h);
    let step = |v: f64| ((v * k / 32.0).round() as usize).clamp(1, 40) * 32;
    (step(w), step(h))
}

/// Undo quarter turns, so the result lines up with the file's own picture.
fn unturn(v: &[u8], w: usize, h: usize, turn: u8) -> (Vec<u8>, usize, usize) {
    match turn % 4 {
        1 => ((0..w).flat_map(|x| (0..h).map(move |y| (x, y))).map(|(x, y)| v[y * w + (w - 1 - x)]).collect(), h, w),
        2 => (v.iter().rev().copied().collect(), w, h),
        3 => ((0..w).flat_map(|x| (0..h).map(move |y| (x, y))).map(|(x, y)| v[(h - 1 - y) * w + x]).collect(), h, w),
        _ => (v.to_vec(), w, h),
    }
}

/// Which file, whichever part of it: its place, size, date and turn.
fn key(j: &Job) -> String { key_of(&j.path, j.turn) }

pub(crate) fn key_of(path: &Path, turn: u8) -> String {
    let mut h = Sha256::new();
    h.update(path.to_string_lossy().as_bytes());
    if let Ok(m) = path.metadata() {
        h.update(m.len().to_le_bytes());
        if let Some(d) = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) { h.update(d.as_millis().to_le_bytes()); }
    }
    h.update([turn % 4]);
    h.update((SHORT as u32).to_le_bytes());
    h.finalize().iter().take(10).map(|b| format!("{b:02x}")).collect()
}

/// One made earlier that covers this part.
fn kept(folder: &Path, key: &str, j: &Job) -> Option<Mask> {
    std::fs::read_dir(folder).ok()?.flatten().find_map(|e| {
        let p = e.path();
        if !matches!(p.extension()?.to_str()?, "mkv" | "png") { return None; }
        let mut parts = p.file_stem()?.to_str()?.split('_');
        if parts.next()? != key { return None; }
        let (from, to) = (parts.next()?.parse::<f64>().ok()? / 1000.0, parts.next()?.parse::<f64>().ok()? / 1000.0);
        let m = Mask { path: p.clone(), from, to };
        m.covers(j.media, j.from, j.to, j.source_len).then_some(m)
    })
}

/// Find the people all the way through. `progress` gets 0 to 1. The error is a sentence to show.
pub fn prepare(j: &Job, folder: &Path, stop: &AtomicBool, progress: impl Fn(f32)) -> Result<Mask, String> {
    let key = key(j);
    if let Some(m) = kept(folder, &key, j) { return Ok(m); }
    if j.media == Media::Video && j.to - j.from > LONGEST { return Err("That clip is longer than 10 minutes. Cut out the part you need, then try again.".into()); }
    let disk = |_: std::io::Error| "The result couldn't be saved. Is the disk full?".to_owned();
    std::fs::create_dir_all(folder).map_err(disk)?;
    let (tw, th) = if j.turn % 2 == 1 { (j.height, j.width) } else { (j.width, j.height) };
    let (w, h) = size(tw, th);
    let photo = j.media == Media::Photo;
    // On the frame grid, so each result belongs to exactly one picture.
    let from = if photo { 0.0 } else { crate::project::snap((j.from - SPARE).max(0.0)) };
    let to = if photo { 0.0 } else { (j.to + SPARE).min(j.source_len) };
    let frames = if photo { 1 } else { ((to - from) * FPS).ceil().max(1.0) as usize };
    let source = Source { path: j.path.clone(), media: j.media, turn: j.turn % 4, flip: false, hdr: j.hdr, speed: 1.0, w, h };
    let missing = |_| "The video tools (FFmpeg) are missing.".to_owned();
    let mut reader = Reader::open(source, from).map_err(missing)?;

    let (mw, mh) = if j.turn % 2 == 1 { (h, w) } else { (w, h) };
    let name = format!("{key}_{:.0}_{:.0}.{}", from * 1000.0, to * 1000.0, if photo { "png" } else { "mkv" });
    let part = folder.join(format!("part-{}-{name}", std::process::id()));
    let mut c = ffmpeg();
    c.args(["-y", "-f", "rawvideo", "-pix_fmt", "gray", "-s", &format!("{mw}x{mh}"), "-r", &FPS.to_string(), "-i", "-"]);
    // Every picture stands alone, so jumping about is quick.
    if photo { c.args(["-frames:v", "1"]); } else { c.args(["-c:v", "ffv1", "-g", "1", "-pix_fmt", "gray"]); }
    let mut child = c.arg(&part).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().map_err(missing)?;
    let mut pipe = child.stdin.take().expect("piped");

    let mut work = || -> Result<(), String> {
        let mut put = |v: &[u8]| pipe.write_all(&unturn(v, w, h, j.turn).0).map_err(disk);
        let mut before: Option<Vec<u8>> = None;
        let mut now: Option<Vec<u8>> = None;
        for n in 0..frames {
            if stop.load(Ordering::Relaxed) { return Err(STOPPED.into()); }
            let Some(f) = reader.get(from + n as f64 / FPS) else { return Err("That clip couldn't be read.".into()) };
            let next = people(f)?;
            if let Some(cur) = now.take() {
                let steady = match &before { Some(b) => steady(b, &cur, &next), None => cur };
                put(&steady)?;
                before = Some(steady);
            }
            now = Some(next);
            progress((n + 1) as f32 / frames as f32);
        }
        now.map_or(Ok(()), |v| put(&v))
    };
    let done = work();
    drop(pipe);
    let fine = child.wait().is_ok_and(|s| s.success());
    let to_path = folder.join(&name);
    let result = done.and_then(|()| if fine { std::fs::rename(&part, &to_path).map_err(disk) } else { Err("The result couldn't be saved. Is the disk full?".into()) });
    if result.is_err() { let _ = std::fs::remove_file(&part); }
    result.map(|()| Mask { path: to_path, from, to })
}

/// Take out one-picture flickers: a point that jumps away and straight back never really moved.
fn steady(before: &[u8], now: &[u8], next: &[u8]) -> Vec<u8> {
    before.iter().zip(now).zip(next).map(|((&a, &b), &c)| {
        if a.abs_diff(c) < 26 && a.abs_diff(b) > 26 && c.abs_diff(b) > 26 { ((u16::from(a) + u16::from(c)) / 2) as u8 } else { b }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_picture_goes_back_the_way_it_was() {
        // 3 wide, 2 high, as the file has it.
        let own = vec![1, 2, 3, 4, 5, 6];
        // The same after one quarter turn clockwise: 2 wide, 3 high.
        assert_eq!(unturn(&[4, 1, 5, 2, 6, 3], 2, 3, 1), (own.clone(), 3, 2));
        assert_eq!(unturn(&[6, 5, 4, 3, 2, 1], 3, 2, 2), (own.clone(), 3, 2));
        assert_eq!(unturn(&[3, 6, 2, 5, 1, 4], 2, 3, 3), (own.clone(), 3, 2));
        assert_eq!(unturn(&own, 3, 2, 0), (own, 3, 2));
    }

    #[test]
    fn a_flicker_goes_and_a_real_move_stays() {
        assert_eq!(steady(&[250, 0, 0], &[10, 128, 200], &[252, 255, 210]), [251, 128, 200]);
    }

    #[test]
    fn sizes_suit_the_network() {
        for (w, h) in [(1080, 1920), (3840, 2160), (300, 400), (4000, 200), (1, 1)] {
            let (a, b) = size(w, h);
            assert!(a % 32 == 0 && b % 32 == 0 && a >= 32 && b >= 32 && a <= 1280 && b <= 1280, "{w}x{h} -> {a}x{b}");
        }
    }

    #[test]
    fn the_network_runs() {
        let f = Frame::filled(64, 96, [120, 130, 140, 255]);
        assert_eq!(people(&f).unwrap().len(), 64 * 96);
    }
}
