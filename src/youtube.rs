//! Bringing in a piece of a YouTube video, or only its sound. The work is done by yt-dlp, which is
//! fetched from its makers the first time and kept up to date, because YouTube changes often.

use crate::media::{self, Frame, ffmpeg, installed, quiet};
use crate::online::curl;
use crate::project::Media;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub by: String,
    pub secs: f64,
    /// Its maker lets everyone reuse it if thanked.
    pub free: bool,
    /// Width over height.
    pub aspect: f64,
    /// A light copy that can be watched without fetching it first. It works for a few hours.
    pub stream: Option<String>,
    pub sheets: Option<Sheets>,
}

/// Small pictures of the whole video, many to a sheet, as YouTube shows above its time bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheets {
    pub urls: Vec<String>,
    /// The size of one picture, and how many there are across and down.
    pub size: (usize, usize),
    pub grid: (usize, usize),
    /// Seconds from one picture to the next.
    pub every: f64,
}

impl Video {
    pub fn credit(&self) -> String {
        if self.free { format!("\"{}\" by {}, CC BY, https://youtu.be/{}", self.title, self.by, self.id) } else { String::new() }
    }
}

/// The longest piece that can be brought in, in seconds.
pub const LONGEST: f64 = 600.0;
pub const STOPPED: &str = "Stopped.";

/// `1:05`, `65`, `1:02:03` or `1m5s` in seconds.
pub fn seconds(t: &str) -> Option<f64> {
    let t = t.trim().to_lowercase();
    if t.is_empty() { return None; }
    if t.contains(['h', 'm', 's']) {
        let (mut sum, mut n) = (0.0, String::new());
        for c in t.chars() {
            let k = match c { 'h' => 3600.0, 'm' => 60.0, 's' => 1.0, _ => { n.push(c); continue } };
            sum += n.parse::<f64>().ok()? * k;
            n.clear();
        }
        return n.is_empty().then_some(sum).filter(|s| s.is_finite() && *s >= 0.0);
    }
    let mut sum = 0.0;
    for p in t.split(':') { sum = sum * 60.0 + p.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0)?; }
    Some(sum)
}

/// The video a link points to, and the moment it starts from. Anything but YouTube is refused.
pub fn link(text: &str) -> Option<(String, f64)> {
    let t = text.trim();
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(t);
    let (host, rest) = t.split_once('/')?;
    let host = host.to_lowercase();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let ask = |k: &str| query.split(['&', '#']).find_map(|p| p.strip_prefix(k)?.strip_prefix('='));
    let id = match host.trim_start_matches("www.").trim_start_matches("m.").trim_start_matches("music.") {
        "youtu.be" => path,
        "youtube.com" => match path.split_once('/') { Some(("shorts" | "live" | "embed", id)) => id, _ if path == "watch" => ask("v")?, _ => return None },
        _ => return None,
    };
    let id = id.split(['/', '#', '&']).next()?;
    let good = id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    good.then(|| (id.to_owned(), ask("t").or_else(|| ask("start")).and_then(seconds).unwrap_or(0.0)))
}

// ---- the helper programs ----

fn exe(name: &str) -> String { if cfg!(windows) { format!("{name}.exe") } else { name.into() } }

/// Our own copy first: it is the one kept up to date.
fn tool(dir: &Path, name: &str) -> Option<PathBuf> { Some(dir.join(exe(name))).filter(|p| p.is_file()).or_else(|| installed(name)) }

pub fn ready(dir: &Path) -> bool { tool(dir, "yt-dlp").is_some() && tool(dir, "deno").is_some() }

/// Download a file and check it against the fingerprint its makers publish.
fn take(url: &str, list: &str, name: &str, to: &Path) -> Result<(), String> {
    let bad = || "The YouTube helper couldn't be downloaded. Check the internet connection and try again.".to_owned();
    let sums = curl().args(["-f", list]).output().ok().filter(|o| o.status.success()).ok_or_else(bad)?;
    let sums = String::from_utf8_lossy(&sums.stdout).to_lowercase();
    let hex = |l: &str| l.split(|c: char| !c.is_ascii_hexdigit()).find(|w| w.len() == 64).map(str::to_owned);
    let line = sums.lines().find(|l| l.split_whitespace().last() == Some(&name.to_lowercase()));
    // A list for many files must name ours; a list for one file only needs the fingerprint.
    let want = line.and_then(hex).or_else(|| if list.ends_with(".sha256sum") { hex(&sums) } else { None }).ok_or_else(bad)?;
    if !curl().args(["-f", "--max-time", "900", "-o"]).arg(to).arg(url).status().is_ok_and(|s| s.success()) { return Err(bad()); }
    let mut h = Sha256::new();
    std::io::copy(&mut std::fs::File::open(to).map_err(|_| bad())?, &mut h).map_err(|_| bad())?;
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got == want { Ok(()) } else { let _ = std::fs::remove_file(to); Err("The YouTube helper arrived damaged, so it wasn't used. Try again.".into()) }
}

fn set_up(dir: &Path) -> Result<(), String> {
    let disk = |_| "The YouTube helper couldn't be saved. Is the disk full?".to_owned();
    std::fs::create_dir_all(dir).map_err(disk)?;
    let arm = cfg!(target_arch = "aarch64");
    std::thread::scope(|s| {
        // Reads the parts of YouTube that need a browser's language. Older videos work without it.
        let deno = s.spawn(|| if tool(dir, "deno").is_none() {
            let system = if cfg!(windows) { "pc-windows-msvc" } else if cfg!(target_os = "macos") { "apple-darwin" } else { "unknown-linux-gnu" };
            let zip = format!("deno-{}-{system}.zip", if arm { "aarch64" } else { "x86_64" });
            let url = format!("https://github.com/denoland/deno/releases/latest/download/{zip}");
            let to = dir.join("deno.zip");
            if take(&url, &format!("{url}.sha256sum"), &zip, &to).is_ok() {
                // Both systems come with a `tar` that opens zip files.
                let _ = quiet(if cfg!(windows) { "tar.exe" } else { "tar" }).arg("-xf").arg(&to).arg("-C").arg(dir).status();
            }
            let _ = std::fs::remove_file(&to);
        });
        let main = if tool(dir, "yt-dlp").is_none() {
            let name = if cfg!(windows) { if arm { "yt-dlp_arm64.exe" } else { "yt-dlp.exe" } } else if cfg!(target_os = "macos") { "yt-dlp_macos" } else if arm { "yt-dlp_linux_aarch64" } else { "yt-dlp_linux" };
            let base = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
            let part = dir.join("yt-dlp.part");
            take(&format!("{base}/{name}"), &format!("{base}/SHA2-256SUMS"), name, &part).and_then(|()| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755)).map_err(disk)?;
                }
                std::fs::rename(&part, dir.join(exe("yt-dlp"))).map_err(disk)
            })
        } else { Ok(()) };
        let _ = deno.join();
        main
    })
}

/// Stop a program and everything it started.
fn end(child: &mut std::process::Child) {
    let id = child.id();
    if cfg!(windows) { let _ = quiet("taskkill.exe").args(["/T", "/F", "/PID", &id.to_string()]).stdout(Stdio::null()).status(); }
    else { let _ = quiet("/bin/kill").args(["-TERM", "--", &format!("-{id}")]).stdout(Stdio::null()).status(); }
    let _ = child.kill();
    let _ = child.wait();
}

fn run(mut c: Command, stop: &AtomicBool, longest: u64) -> Result<String, String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|_| "The YouTube helper couldn't start.".to_owned())?;
    let listen = |r: Option<Box<dyn Read + Send>>| std::thread::spawn(move || { let mut b = Vec::new(); if let Some(mut r) = r { let _ = r.read_to_end(&mut b); } String::from_utf8_lossy(&b).into_owned() });
    let out = listen(child.stdout.take().map(|r| Box::new(r) as _));
    let err = listen(child.stderr.take().map(|r| Box::new(r) as _));
    let began = Instant::now();
    let ok = loop {
        if let Ok(Some(s)) = child.try_wait() { break s.success(); }
        if stop.load(Ordering::Relaxed) { end(&mut child); return Err(STOPPED.into()); }
        if began.elapsed() > Duration::from_secs(longest) { end(&mut child); return Err("YouTube took too long to answer. Try a shorter piece, or try again later.".into()); }
        std::thread::sleep(Duration::from_millis(40));
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if ok { Ok(out) } else { Err(explain(&err)) }
}

const AGAIN: &str = "YouTube didn't hand that over this time. Try again in a minute.";

fn explain(err: &str) -> String {
    let e = err.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| e.contains(w));
    if has(&["not a bot"]) { "YouTube is asking this computer to prove it isn't a robot. Wait an hour and try again." }
    else if has(&["private video", "members-only", "join this channel"]) { "That video is private, so it can't be used." }
    else if has(&["confirm your age", "age-restricted"]) { "That video is only for signed-in adults, so it can't be used here." }
    else if has(&["not available in your country", "geo"]) { "That video isn't allowed in this country." }
    else if has(&["unavailable", "removed", "terminated"]) { "That video isn't on YouTube any more. Check the link." }
    else if has(&["getaddrinfo", "resolve", "network is unreachable", "no route", "nodename"]) { "Couldn't reach the internet. Check the connection and try again." }
    else { AGAIN }.into()
}

fn ask(dir: &Path, args: &[&str], id: &str, stop: &AtomicBool, longest: u64) -> Result<String, String> {
    let one = || {
        let mut c = quiet(tool(dir, "yt-dlp").ok_or_else(|| AGAIN.to_owned())?);
        c.args(["--ignore-config", "--no-playlist", "--no-warnings", "--no-progress", "--socket-timeout", "20"]);
        if let Some(d) = tool(dir, "deno") { let mut a = std::ffi::OsString::from("deno:"); a.push(d); c.arg("--js-runtimes").arg(a); }
        if let Some(f) = installed("ffmpeg").as_deref().and_then(Path::parent) { c.arg("--ffmpeg-location").arg(f); }
        c.args(args).arg("--").arg(format!("https://www.youtube.com/watch?v={id}"));
        run(c, stop, longest)
    };
    match one() {
        // Most surprises are a passing hiccup or an out-of-date helper: refresh it and go again.
        Err(e) if e == AGAIN => {
            let mine = dir.join(exe("yt-dlp"));
            if mine.is_file() { let mut c = quiet(mine); c.args(["--ignore-config", "-U"]); if run(c, stop, 120).is_err_and(|e| e == STOPPED) { return Err(STOPPED.into()); } }
            one()
        }
        r => r,
    }
}

/// What a video is called, who made it and how long it is.
pub fn look(dir: &Path, id: &str, stop: &AtomicBool) -> Result<Video, String> {
    if !ready(dir) { set_up(dir)?; }
    if stop.load(Ordering::Relaxed) { return Err(STOPPED.into()); }
    let out = ask(dir, &["--skip-download", "--print", "%(.{id,title,channel,duration,license,is_live})j", "--print", "%(formats.:.{url,protocol,width,height,rows,columns,fps,vcodec,acodec,fragments})j"], id, stop, 90)?;
    let mut lines = out.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok());
    let v = lines.next().ok_or(AGAIN)?;
    let kinds = lines.next().unwrap_or_default();
    let (stream, sheets) = (stream(&kinds), sheets(&kinds));
    let aspect = stream.as_ref().map(|s| s.1).or_else(|| sheets.as_ref().map(|s| s.size.0 as f64 / s.size.1 as f64)).unwrap_or(16.0 / 9.0).clamp(0.3, 3.0);
    if v["is_live"] == true { return Err("That video is live right now. Try again when it has finished.".into()); }
    let secs = v["duration"].as_f64().filter(|d| *d > 0.0).ok_or("That isn't a video that can be used.")?;
    Ok(Video {
        id: id.into(), title: v["title"].as_str().unwrap_or("YouTube video").into(), by: v["channel"].as_str().unwrap_or("somebody").into(), secs,
        free: v["license"].as_str().is_some_and(|l| l.contains("Creative Commons")),
        aspect, stream: stream.map(|s| s.0), sheets,
    })
}

fn whole(v: &Value) -> usize { v.as_u64().unwrap_or(0) as usize }
fn safe(v: &Value) -> Option<String> { v.as_str().filter(|u| u.starts_with("https://")).map(str::to_owned) }

/// The best small copy with picture and sound in one, and its shape.
fn stream(kinds: &Value) -> Option<(String, f64)> {
    let has = |f: &Value, k: &str| f[k].as_str().is_some_and(|c| c != "none");
    // Upright videos are measured across, or every Short would seem too big.
    let size = |f: &Value| whole(&f["width"]).min(whole(&f["height"]));
    kinds.as_array()?.iter().filter(|f| f["protocol"] == "https" && safe(&f["url"]).is_some() && has(f, "vcodec") && has(f, "acodec") && (100..=480).contains(&size(f)))
        .max_by_key(|f| size(f)).and_then(|f| Some((safe(&f["url"])?, whole(&f["width"]) as f64 / whole(&f["height"]) as f64)))
}

/// The sharpest sheets that aren't too many to fetch.
fn sheets(kinds: &Value) -> Option<Sheets> {
    kinds.as_array()?.iter().filter_map(|f| {
        let urls: Vec<String> = f["fragments"].as_array()?.iter().map(|p| safe(&p["url"])).collect::<Option<_>>()?;
        let s = Sheets { urls, size: (whole(&f["width"]), whole(&f["height"])), grid: (whole(&f["columns"]), whole(&f["rows"])), every: 1.0 / f["fps"].as_f64().filter(|v| *v > 0.0)? };
        ((1..=30).contains(&s.urls.len()) && (20..=480).contains(&s.size.0) && (20..=480).contains(&s.size.1) && (1..=20).contains(&s.grid.0) && (1..=20).contains(&s.grid.1)).then_some(s)
    }).max_by_key(|s| s.size.0 * s.size.1)
}

/// Small pictures of the whole video, and the seconds from one to the next. None at all if there
/// is no way to get them.
pub fn pictures(v: &Video, folder: &Path) -> (f64, Vec<Frame>) {
    if let Some(s) = &v.sheets {
        // One of its own each time, in case the same video is looked up again meanwhile.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let work = folder.join(&v.id).join(format!("pictures-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let all = sheet_pictures(s, v.secs, &work);
        let _ = std::fs::remove_dir_all(&work);
        if let Some(all) = all { return (s.every, all); }
    }
    // Very old and very new videos have no sheets, so look into the light copy instead.
    let n = ((v.secs / 2.0) as usize).clamp(6, 24);
    let all = v.stream.as_ref().map(|s| media::thumbnails(Path::new(s), Media::Video, v.secs, 120, n, false, v.aspect)).filter(|a| a.len() == n);
    (v.secs / n as f64, all.unwrap_or_default())
}

fn sheet_pictures(s: &Sheets, secs: f64, work: &Path) -> Option<Vec<Frame>> {
    std::fs::create_dir_all(work).ok()?;
    let mut c = curl();
    c.args(["-f", "-Z"]);
    let files: Vec<PathBuf> = (0..s.urls.len()).map(|i| work.join(format!("{i}"))).collect();
    for (u, f) in s.urls.iter().zip(&files) { c.arg("-o").arg(f).arg(u); }
    // One missing sheet leaves a gap, not a failure.
    let _ = c.status();
    let ((w, h), (across, down)) = (s.size, s.grid);
    let (sw, sh) = (w * across, h * down);
    // The last sheet is often smaller. Made up to full size, they can all be cut the same way.
    let vf = format!("crop=w='min(iw,{sw})':h='min(ih,{sh})':x=0:y=0,pad={sw}:{sh}:0:0");
    let mut all = Vec::new();
    let mut found = false;
    for f in &files {
        let sheet = ffmpeg().arg("-i").arg(f).args(["-vf", &vf, "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).output().ok().map(|o| o.stdout).filter(|d| d.len() == sw * sh * 4);
        found |= sheet.is_some();
        for i in 0..across * down {
            let (x, y) = (i % across * w, i / across * h);
            let mut one = Frame::filled(w, h, [40, 40, 44, 255]);
            if let Some(d) = &sheet { for r in 0..h { let at = ((y + r) * sw + x) * 4; one.data[r * w * 4..(r + 1) * w * 4].copy_from_slice(&d[at..at + w * 4]); } }
            all.push(one);
        }
    }
    all.truncate(((secs / s.every).ceil() as usize).max(1));
    found.then_some(all)
}

/// A name every system can store, and that yt-dlp won't read as a pattern.
fn tidy(title: &str) -> String {
    let s: String = title.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { ' ' }).collect();
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(50).collect();
    if s.trim().is_empty() { "YouTube".into() } else { s.trim().into() }
}

/// Bring in the part from `from` to `to`, in full HD when there is one.
pub fn fetch(dir: &Path, folder: &Path, v: &Video, from: f64, to: f64, sound: bool, stop: &AtomicBool) -> Result<PathBuf, String> {
    let folder = folder.join(&v.id);
    std::fs::create_dir_all(&folder).map_err(|_| "The clip couldn't be saved. Is the disk full?".to_owned())?;
    let name = format!("{} {:.0}-{:.0}", tidy(&v.title), from * 10.0, to * 10.0);
    let ext = if sound { "m4a" } else { "mp4" };
    let done = folder.join(format!("{name}.{ext}"));
    if done.is_file() { return Ok(done); }
    // Made in a folder of its own, so half a clip is never mistaken for a whole one.
    let work = folder.join(format!("{name}.{ext}.part"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|_| "The clip couldn't be saved. Is the disk full?".to_owned())?;
    let (place, part) = (work.to_string_lossy().into_owned(), format!("*{from:.2}-{to:.2}"));
    let mut args = vec!["-P", &place, "-o", "clip.%(ext)s"];
    if sound { args.extend(["-f", "ba[ext=m4a]/ba/b", "-x", "--audio-format", "m4a"]); } else { args.extend(["-S", "res:1080,vcodec:h264,acodec:aac", "--merge-output-format", "mp4"]); }
    if from > 0.05 || to < v.secs - 0.5 { args.extend(["--download-sections", &part, "--force-keyframes-at-cuts"]); }
    let r = ask(dir, &args, &v.id, stop, 1200).and_then(|_| std::fs::rename(work.join(format!("clip.{ext}")), &done).map_err(|_| AGAIN.to_owned()));
    let _ = std::fs::remove_dir_all(&work);
    r.map(|()| done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_youtube_link_is_understood() {
        let id = "aqz-KE-bpKQ";
        for l in ["https://www.youtube.com/watch?v=aqz-KE-bpKQ", "youtube.com/watch?app=desktop&v=aqz-KE-bpKQ&list=x", " https://youtu.be/aqz-KE-bpKQ?si=abc ", "https://m.youtube.com/shorts/aqz-KE-bpKQ", "https://music.youtube.com/watch?v=aqz-KE-bpKQ#x"] {
            assert_eq!(link(l), Some((id.into(), 0.0)), "{l}");
        }
        assert_eq!(link("https://youtu.be/aqz-KE-bpKQ?t=75").unwrap().1, 75.0);
        assert_eq!(link("https://www.youtube.com/watch?v=aqz-KE-bpKQ&t=1m5s").unwrap().1, 65.0);
    }

    #[test]
    fn anything_else_is_refused() {
        for l in ["", "hello", "https://example.com/watch?v=aqz-KE-bpKQ", "https://youtube.com.evil.com/watch?v=aqz-KE-bpKQ", "https://youtube.com/watch?v=--exec=rm", "file:///etc/passwd", "https://www.youtube.com/@someone"] {
            assert_eq!(link(l), None, "{l}");
        }
    }

    #[test]
    fn times_are_read_the_way_people_write_them() {
        assert_eq!(["1:05", "65", "1:02:03", "0:07.5", "1m5s"].map(seconds), [Some(65.0), Some(65.0), Some(3723.0), Some(7.5), Some(65.0)]);
        assert_eq!(["", "abc", "1:x", "-4", "5m3"].map(seconds), [None; 5]);
    }

    #[test]
    fn the_light_copy_and_the_sharpest_pictures_are_chosen() {
        let sheet = |w: u64, h: u64, n: usize| serde_json::json!({ "protocol": "mhtml", "vcodec": "none", "acodec": "none", "width": w, "height": h, "rows": 3, "columns": 4, "fps": 0.2, "fragments": vec![serde_json::json!({"url": "https://i.ytimg.com/a.jpg"}); n] });
        let copy = |url: &str, w: u64, h: u64, a: &str| serde_json::json!({ "protocol": "https", "url": url, "vcodec": "avc1", "acodec": a, "width": w, "height": h, "fps": 30 });
        let all = serde_json::json!([sheet(80, 45, 2), sheet(160, 90, 9), sheet(320, 180, 80), copy("https://a/18", 360, 640, "mp4a"), copy("https://a/17", 360, 270, "mp4a"), copy("https://a/134", 480, 360, "none"), copy("http://a/x", 480, 360, "mp4a")]);
        assert_eq!(stream(&all), Some(("https://a/18".into(), 0.5625)), "an upright one counts, an unsafe address doesn't");
        let big = serde_json::json!([copy("https://a/17", 360, 270, "mp4a"), copy("https://a/22", 720, 1280, "mp4a")]);
        assert_eq!(stream(&big).unwrap().0, "https://a/17", "a light one, not the sharpest");
        let s = sheets(&all).unwrap();
        assert_eq!((s.size, s.grid, s.urls.len(), s.every), ((160, 90), (4, 3), 9, 5.0));
        assert!(stream(&Value::Null).is_none() && sheets(&Value::Null).is_none());
    }

    #[test]
    fn problems_become_sentences_and_names_are_safe() {
        assert!(explain("ERROR: [youtube] x: Private video. Sign in").contains("private"));
        assert!(explain("ERROR: Sign in to confirm you're not a bot").contains("robot"));
        assert_eq!(explain("ERROR: ffmpeg exited with code 8"), AGAIN);
        assert_eq!(tidy("50% off: ../a/b\\c \"d\" %(id)s"), "50 off a b c d id s");
        assert_eq!(tidy("🎉🎉"), "YouTube");
    }
}
