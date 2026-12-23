//! Makes the finished video file.

use crate::audio::Shelf;
use crate::media::{RATE, ffmpeg, probe};
use crate::project::{FPS, Project, Shape};
use crate::render::Renderer;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// 1080p, what every app shows at best for phone video.
    Best,
    /// 720p, for WhatsApp and slow internet.
    Small,
}

/// Longest video each place accepts in this shape, for a friendly warning.
pub fn advice(p: &Project) -> Vec<String> {
    let len = p.len();
    let mut v = Vec::new();
    if p.shape != Shape::Wide && len > 180.0 {
        v.push("Longer than 3 minutes: YouTube will show it as a normal video, not a Short, and Reels reach fewer new people.".into());
    }
    if p.sounds.iter().any(|s| s.guide_only) {
        v.push("Your guide song isn't in the file. Add it in Instagram or TikTok when you post.".into());
    }
    v
}

/// Credits that makers of the sounds and clips asked for, ready to paste in a description.
pub fn credits(p: &Project) -> String {
    let mut v: Vec<&str> = p.sounds.iter().filter(|s| !s.guide_only).map(|s| s.credit.as_str()).chain(p.clips.iter().map(|c| c.credit.as_str())).filter(|c| !c.is_empty()).collect();
    v.sort_unstable();
    v.dedup();
    v.join("\n")
}

/// The first encoder that really works on this computer: its own chip first, for speed.
fn encoder() -> &'static str {
    static E: OnceLock<&'static str> = OnceLock::new();
    E.get_or_init(|| {
        let list: &[&str] = if cfg!(target_os = "macos") {
            &["h264_videotoolbox", "libx264"]
        } else {
            &["h264_nvenc", "h264_qsv", "h264_amf", "h264_mf", "libx264"]
        };
        list.iter().copied().find(|e| {
            ffmpeg()
                .args(["-f", "lavfi", "-i", "color=c=gray:s=640x360:r=30:d=0.2", "-pix_fmt", "yuv420p", "-c:v", e, "-f", "null", "-"])
                .stdout(Stdio::null()).status().is_ok_and(|s| s.success())
        }).unwrap_or("libx264")
    })
}

/// Write the video. `progress` gets 0 to 1. The error is a sentence to show.
pub fn export(p: &Project, to: &Path, quality: Quality, stop: &AtomicBool, progress: impl Fn(f32)) -> Result<(), String> {
    if p.is_empty() {
        return Err("There is nothing to save yet. Add a video or photo first.".into());
    }
    for c in &p.clips {
        if !c.path.is_file() {
            return Err(format!("\"{}\" can't be found. It may have been moved or deleted.", c.name()));
        }
    }
    let (w, h) = p.shape.size();
    let (w, h) = if quality == Quality::Small { (w * 2 / 3, h * 2 / 3) } else { (w, h) };
    let part = to.with_extension("part.mp4");
    let wav = to.with_extension("part.f32");
    let _clean = Clean([part.clone(), wav.clone()]);
    let cant = |e: std::io::Error| match e.raw_os_error() {
        Some(28 | 112) => "The disk is full. Free some space and try again.".to_owned(),
        _ => "The video couldn't be saved there. Try another folder.".to_owned(),
    };

    let sound = Shelf::default().mix(p, true);
    let bytes: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
    std::fs::write(&wav, bytes).map_err(cant)?;

    let rate = match (quality, p.shape) { (Quality::Best, _) => "12M", (Quality::Small, _) => "4M" };
    let mut c = ffmpeg();
    c.args(["-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &FPS.to_string(), "-i", "-"])
        .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2", "-i"]).arg(&wav)
        .args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p", "-c:v", encoder(), "-b:v", rate, "-maxrate", rate, "-bufsize", "24M", "-g", "60"])
        .args(["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709"])
        .args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", "-f", "mp4"]).arg(&part)
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|_| "The video tools (FFmpeg) are missing.".to_owned())?;
    let mut pipe = child.stdin.take().expect("piped");
    let mut err = child.stderr.take().expect("piped");
    let words = std::thread::spawn(move || { let mut s = String::new(); let _ = err.read_to_string(&mut s); s });

    let frames = (p.len() * FPS).round().max(1.0) as u64;
    // One thread draws ahead while this one feeds the encoder.
    let (tx, rx) = std::sync::mpsc::sync_channel(4);
    let sent = std::thread::scope(|s| {
        s.spawn(move || {
            let mut r = Renderer::new(w as usize, h as usize);
            for n in 0..frames {
                if stop.load(Ordering::Relaxed) || tx.send(r.frame(p, n as f64 / FPS)).is_err() { return; }
            }
        });
        let mut n = 0;
        for f in rx {
            if pipe.write_all(&f.data).is_err() { break; }
            n += 1;
            progress(n as f32 / frames as f32 * 0.99);
        }
        n
    });
    drop(pipe);
    if stop.load(Ordering::Relaxed) {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Stopped.".into());
    }
    let ok = child.wait().is_ok_and(|s| s.success());
    let words = words.join().unwrap_or_default();
    if !ok || sent != frames {
        return Err(if words.contains("No space left") { "The disk is full. Free some space and try again.".into() } else { format!("Something went wrong making the video. {}", words.lines().next().unwrap_or("")) });
    }
    // Look at what was made before calling it done.
    let info = probe(&part)?;
    if (info.width, info.height) != (w, h) || (info.len - p.len()).abs() > 0.25 {
        return Err("The finished video didn't pass its check. Please try again.".into());
    }
    std::fs::rename(&part, to).map_err(cant)?;
    progress(1.0);
    Ok(())
}

/// Removes half-made files however the export ends.
struct Clean([PathBuf; 2]);
impl Drop for Clean {
    fn drop(&mut self) {
        for p in &self.0 { let _ = std::fs::remove_file(p); }
    }
}
