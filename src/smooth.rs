//! Making a clip flow: hand shake is taken out, and a changed speed gets real pictures in between
//! instead of the same one twice.
//!
//! Only the place is followed, never the people in it. Following a person who waves would shake the
//! whole picture along with them. Like background removal it is done once, in the background, and the
//! result is kept as a video beside the projects.

use crate::cutout::{self, LONGEST, STOPPED, people};
use crate::media::{Frame, Reader, Source, ffmpeg};
use crate::project::{FPS, Media, Smooth, snap};
use crate::render::{sample, shrink};
use rayon::prelude::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};

/// Extra seconds done at each end, for small trims and for arriving clips.
const SPARE: f64 = 1.0;
/// The most that is cropped away to hide the edges that steadying uncovers.
const CROP: f32 = 1.16;
/// How often people are looked for. They don't go far in between.
const LOOK: usize = 6;
/// Shake below this, in thousandths of the picture's short side, can't be seen.
const STILL: f32 = 0.08;

/// What to make smooth.
#[derive(Clone, Debug)]
pub struct Job {
    pub path: PathBuf,
    pub hdr: bool,
    pub source_len: f64,
    pub from: f64,
    pub to: f64,
    pub speed: f64,
    /// Size to make it, as the file's own picture lies, before any turning.
    pub w: usize,
    pub h: usize,
}

/// How the picture moved: across, down, turned (radians) and grown (logarithm), about its middle.
type Step = [f32; 4];

/// A light and dark picture.
struct Grey { w: usize, h: usize, v: Vec<f32> }

impl Grey {
    fn of(f: &Frame) -> Grey {
        Grey { w: f.w, h: f.h, v: f.data.par_chunks_exact(4).map(|p| f32::from(p[0]) * 0.3 + f32::from(p[1]) * 0.59 + f32::from(p[2]) * 0.11).collect() }
    }
    fn half(&self) -> Grey {
        let (w, h) = (self.w / 2, self.h / 2);
        let at = |x: usize, y: usize| self.v[y * self.w + x];
        Grey { w, h, v: (0..w * h).map(|i| { let (x, y) = (i % w * 2, i / w * 2); (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4.0 }).collect() }
    }
    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x.clamp(0.0, self.w as f32 - 1.001), y.clamp(0.0, self.h as f32 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let k = j * self.w + i;
        (self.v[k] * (1.0 - u) + self.v[k + 1] * u) * (1.0 - v) + (self.v[k + self.w] * (1.0 - u) + self.v[k + self.w + 1] * u) * v
    }
}

fn levels(g: Grey) -> Vec<Grey> {
    let mut all = vec![g];
    while all.len() < 4 && all.last().is_some_and(|g| g.w.min(g.h) > 60) { all.push(all.last().expect("not empty").half()); }
    all
}

/// Places with corners in them, spread evenly: these can be found again in the next picture.
fn corners(g: &Grey) -> Vec<(f32, f32)> {
    const CELL: usize = 22;
    let (nx, ny) = (g.w / CELL, g.h / CELL);
    let mut all: Vec<(f32, f32, f32)> = (0..nx * ny).into_par_iter().filter_map(|c| {
        let (cx, cy) = (c % nx * CELL, c / nx * CELL);
        let mut best = (0.0, 0.0, 0.0f32);
        for y in (cy..cy + CELL).step_by(3) {
            for x in (cx..cx + CELL).step_by(3) {
                if x < 6 || y < 6 || x + 6 >= g.w || y + 6 >= g.h { continue; }
                let (mut a, mut b, mut d) = (0.0, 0.0, 0.0);
                for j in y - 3..=y + 3 {
                    for i in x - 3..=x + 3 {
                        let k = j * g.w + i;
                        let (gx, gy) = ((g.v[k + 1] - g.v[k - 1]) / 2.0, (g.v[k + g.w] - g.v[k - g.w]) / 2.0);
                        a += gx * gx; b += gx * gy; d += gy * gy;
                    }
                }
                // Strong in both directions, or it could slide along an edge unseen.
                let s = (a + d) / 2.0 - (((a - d) / 2.0).powi(2) + b * b).sqrt();
                if s > best.2 { best = (x as f32, y as f32, s); }
            }
        }
        (best.2 > 100.0).then_some(best)
    }).collect();
    let most = all.iter().map(|p| p.2).fold(0.0, f32::max);
    all.retain(|p| p.2 > most * 0.004);
    all.into_iter().map(|p| (p.0, p.1)).collect()
}

/// The same in a smaller copy when there are few: what is blurred at full size has corners there.
fn marks(l: &[Grey]) -> Vec<(f32, f32)> {
    let mut best = Vec::new();
    for (n, g) in l.iter().enumerate() {
        let k = 2f32.powi(n as i32);
        let some: Vec<_> = corners(g).into_iter().map(|(x, y)| ((x + 0.5) * k - 0.5, (y + 0.5) * k - 0.5)).collect();
        if some.len() > best.len() { best = some; }
        if best.len() >= 60 { break; }
    }
    best
}

/// Where a place of `a` went in `b`.
fn follow(a: &[Grey], b: &[Grey], p: (f32, f32)) -> Option<(f32, f32)> {
    const R: i32 = 9;
    let (mut dx, mut dy) = (0.0f32, 0.0f32);
    for l in (0..a.len()).rev() {
        let (ga, gb) = (&a[l], &b[l]);
        let k = 0.5f32.powi(l as i32);
        // The middle of a point moves as pictures are halved.
        let (x, y) = ((p.0 + 0.5) * k - 0.5, (p.1 + 0.5) * k - 0.5);
        if l + 1 < a.len() { dx *= 2.0; dy *= 2.0; }
        let n = ((2 * R + 1) * (2 * R + 1)) as usize;
        let (mut gx, mut gy, mut v) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        let (mut sa, mut sb, mut sd) = (0.0, 0.0, 0.0);
        for j in -R..=R {
            for i in -R..=R {
                let (u, w) = (x + i as f32, y + j as f32);
                let (ix, iy) = ((ga.at(u + 1.0, w) - ga.at(u - 1.0, w)) / 2.0, (ga.at(u, w + 1.0) - ga.at(u, w - 1.0)) / 2.0);
                sa += ix * ix; sb += ix * iy; sd += iy * iy;
                gx.push(ix); gy.push(iy); v.push(ga.at(u, w));
            }
        }
        let det = sa * sd - sb * sb;
        if det < 1.0 { return None; }
        for _ in 0..12 {
            let (mut ex, mut ey, mut m) = (0.0, 0.0, 0);
            for j in -R..=R {
                for i in -R..=R {
                    let d = v[m] - gb.at(x + dx + i as f32, y + dy + j as f32);
                    ex += d * gx[m]; ey += d * gy[m];
                    m += 1;
                }
            }
            let (ux, uy) = ((sd * ex - sb * ey) / det, (sa * ey - sb * ex) / det);
            dx += ux; dy += uy;
            if ux.hypot(uy) < 0.01 { break; }
        }
    }
    let to = (p.0 + dx, p.1 + dy);
    (to.0 > 3.0 && to.1 > 3.0 && to.0 < a[0].w as f32 - 4.0 && to.1 < a[0].h as f32 - 4.0 && dx.is_finite() && dy.is_finite()).then_some(to)
}

fn middle(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

type Pair = ((f32, f32), (f32, f32));

/// Improve a guess at the movement with the places that agree with it. `turning` also looks for
/// turning and growing. Also gives how much of the picture agrees, in small squares.
fn agree(pairs: &[Pair], (cx, cy): (f32, f32), turning: bool, guess: (f32, f32)) -> Option<(Step, usize)> {
    let mut m = [guess.0, guess.1, 0.0, 0.0];
    let mut squares = Vec::new();
    for (round, near) in [3.0f32, 2.0, 1.5, 1.0, 0.8, 0.8].into_iter().enumerate() {
        // Least squares over those that agree so far: b = a + t + s * a + r * across(a).
        let (mut n, mut sx, mut sy, mut tx, mut ty) = (0.0f32, 0.0f32, 0.0, 0.0, 0.0);
        let mut good = Vec::new();
        squares.clear();
        for (a, b) in pairs {
            let (x, y) = (a.0 - cx, a.1 - cy);
            let (u, v) = (b.0 - a.0, b.1 - a.1);
            let (ex, ey) = (u - (m[0] + m[3] * x - m[2] * y), v - (m[1] + m[2] * x + m[3] * y));
            if ex.hypot(ey) > near { continue; }
            n += 1.0; sx += x; sy += y; tx += u; ty += v;
            good.push((x, y, u, v));
            squares.push((a.0 as u32 / 44, a.1 as u32 / 44));
        }
        if n < 8.0 { return None; }
        let (mx, my, mu, mv) = (sx / n, sy / n, tx / n, ty / n);
        let (mut q, mut s, mut r) = (0.0, 0.0, 0.0);
        for (x, y, u, v) in &good {
            let (x, y, u, v) = (x - mx, y - my, u - mu, v - mv);
            q += x * x + y * y; s += x * u + y * v; r += x * v - y * u;
        }
        // Places close together say nothing about turning.
        (m[2], m[3]) = if turning && round > 1 && (q / n).sqrt() > cx.min(cy) * 0.3 { (r / q, s / q) } else { (0.0, 0.0) };
        m[0] = mu - (m[3] * mx - m[2] * my);
        m[1] = mv - (m[2] * mx + m[3] * my);
    }
    squares.sort_unstable();
    squares.dedup();
    Some((m, squares.len()))
}

/// How differently two movements would move the picture, in points, with turning felt at its edge.
fn apart(a: &Step, b: &Step, edge: f32) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1]) + edge * ((a[2] - b[2]).abs() + (a[3] - b[3]).abs())
}

/// Every movement that part of the picture makes: the place, and whatever crosses in front of it.
/// Each is tried with and without turning, as somebody walking past can look like a turn.
fn guesses(pairs: &[Pair], mid: (f32, f32)) -> Vec<(Step, usize)> {
    let mut parts = vec![pairs.to_vec()];
    for k in 0..9 { parts.push(pairs.iter().filter(|(a, _)| (a.0 * 1.5 / mid.0).min(2.0) as usize == k % 3 && (a.1 * 1.5 / mid.1).min(2.0) as usize == k / 3).copied().collect()); }
    let mut all: Vec<(Step, usize)> = Vec::new();
    for p in parts.iter().filter(|p| p.len() >= 4) {
        let go = (middle(p.iter().map(|(a, b)| b.0 - a.0).collect()), middle(p.iter().map(|(a, b)| b.1 - a.1).collect()));
        for turning in [false, true] {
            if let Some(g) = agree(pairs, mid, turning, go) && !all.iter().any(|o| apart(&o.0, &g.0, mid.1) < 0.1) { all.push(g); }
        }
    }
    all
}

/// The place through a whole clip: it fills much of the picture, and a camera never jumps about.
/// Something passing in front may win one picture, but not all of them.
fn believe(all: &[Vec<(Step, usize)>], edge: f32) -> Vec<Option<Step>> {
    // The least trouble it takes to get to each guess, and the picture and guess it came from.
    let mut best: Vec<Vec<(f32, Option<(usize, usize)>)>> = Vec::new();
    let mut last: Option<usize> = None;
    for (n, some) in all.iter().enumerate() {
        let most = some.iter().map(|g| g.1).max().unwrap_or(1).max(1) as f32;
        let row = some.iter().map(|g| {
            let own = 5.0 * (1.0 - g.1 as f32 / most);
            let Some(l) = last else { return (own, None) };
            let (cost, k) = all[l].iter().zip(&best[l]).enumerate().map(|(k, (o, b))| {
                (b.0 + 1.2 * apart(&g.0, &o.0, edge).min(8.0), k)
            }).min_by(|a, b| a.0.total_cmp(&b.0)).expect("not empty");
            (own + cost, Some((l, k)))
        }).collect();
        best.push(row);
        if !some.is_empty() { last = Some(n); }
    }
    let mut out = vec![None; all.len()];
    let mut at = last.and_then(|l| Some((l, best[l].iter().enumerate().min_by(|a, b| a.1.0.total_cmp(&b.1.0))?.0)));
    while let Some((n, k)) = at {
        out[n] = Some(all[n][k].0);
        at = best[n][k].1;
    }
    out
}

/// A softened copy of a path. Its ends carry on the way they were going.
fn soften(path: &[Step], wide: f32) -> Vec<Step> {
    let n = path.len() as i64;
    let r = (wide * 3.0) as i64;
    let at = |i: i64| -> Step {
        let last = n - 1;
        if last == 0 { return path[0]; }
        if i < 0 { let k = (-i).min(last); std::array::from_fn(|c| 2.0 * path[0][c] - path[k as usize][c]) }
        else if i > last { let k = (2 * last - i).max(0); std::array::from_fn(|c| 2.0 * path[last as usize][c] - path[k as usize][c]) }
        else { path[i as usize] }
    };
    (0..n).map(|i| {
        let (mut sum, mut all) = ([0.0f32; 4], 0.0);
        for d in -r..=r {
            let k = (-(d as f32 / wide).powi(2) / 2.0).exp();
            let p = at(i + d);
            for c in 0..4 { sum[c] += p[c] * k; }
            all += k;
        }
        sum.map(|v| v / all)
    }).collect()
}

/// Which point of a picture shows at `(x, y)` from the middle, once it is moved by `d` and enlarged.
fn from_where(d: &Step, zoom: f32, x: f32, y: f32) -> (f32, f32) {
    let (x, y) = (x / zoom - d[0], y / zoom - d[1]);
    let (sin, cos) = (-d[2]).sin_cos();
    let k = (-d[3]).exp();
    ((x * cos - y * sin) * k, (x * sin + y * cos) * k)
}

/// The least enlargement that keeps every edge out of sight.
fn room(moves: &[Step], w: f32, h: f32) -> f32 {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let covers = |z: f32| moves.iter().all(|d| [(-hw, -hh), (hw, -hh), (-hw, hh), (hw, hh)].iter().all(|&(x, y)| {
        let (u, v) = from_where(d, z, x, y);
        u.abs() <= hw && v.abs() <= hh
    }));
    (0..=100).map(|i| 1.0 + i as f32 * 0.005).find(|z| covers(*z)).unwrap_or(1.5)
}

/// How much a movement changes from one picture to the next: what the eye sees as shake.
fn shake(steps: &[Step]) -> f32 {
    let n = steps.len().saturating_sub(1).max(1) as f32;
    (steps.windows(2).map(|s| (s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2)).sum::<f32>() / n).sqrt()
}

/// How each picture should be moved, and how much to enlarge them all. In shares of the short side.
fn plan(steps: &[Step], w: f32, h: f32) -> (Vec<Step>, f32) {
    let still = (vec![[0.0; 4]; steps.len()], 1.0);
    if steps.len() < 4 || shake(&steps[1..]) * 1000.0 < STILL { return still; }
    let mut at = [0.0; 4];
    let path: Vec<Step> = steps.iter().map(|s| { for c in 0..4 { at[c] += s[c]; } at }).collect();
    for wide in [24.0, 18.0, 13.0, 9.0, 6.0, 4.0, 2.5] {
        let moves: Vec<Step> = soften(&path, wide).iter().zip(&path).map(|(s, p)| std::array::from_fn(|c| s[c] - p[c])).collect();
        let zoom = room(&moves, w, h);
        if zoom <= CROP { return (moves, zoom); }
    }
    still
}

/// How the place moved in every picture, in shares of the short side. People are left out if enough
/// of the place can be seen without them.
fn watch(j: &Job, from: f64, frames: usize, stop: &AtomicBool, progress: &impl Fn(f32)) -> Result<Vec<Step>, String> {
    let short = j.w.min(j.h) as f64;
    // The people finder takes sides in steps of 32; following needs a finer picture.
    let step = |v: usize| ((v as f64 * 320.0 / short / 32.0).round() as usize).clamp(1, 40) * 32;
    let (sw, sh) = (step(j.w), step(j.h));
    let (w, h) = (sw * 2, sh * 2);
    let source = Source { path: j.path.clone(), media: Media::Video, turn: 0, flip: false, hdr: j.hdr, speed: 1.0, w, h };
    let mut reader = Reader::open(source, from).map_err(|_| "The video tools (FFmpeg) are missing.".to_owned())?;
    let mut before: Option<Vec<Grey>> = None;
    let mut who = Vec::new();
    let mut seen: Vec<(Vec<Pair>, Vec<Pair>)> = vec![Default::default()];
    for n in 0..frames {
        if stop.load(Ordering::Relaxed) { return Err(STOPPED.into()); }
        let Some(f) = reader.get(from + n as f64 / FPS) else { return Err("That clip couldn't be read.".into()) };
        // Without the finder everything counts as the place, which still helps most clips.
        if n % LOOK == 0 && let Ok(p) = people(&shrink(f, sw, sh)) { who = p; }
        let now = levels(Grey::of(f));
        if let Some(b) = &before {
            let near_person = |x: f32, y: f32| {
                let (x, y) = (x as i64 / 2, y as i64 / 2);
                !who.is_empty() && [-14, 0, 14].iter().any(|dy| [-14, 0, 14].iter().any(|dx| {
                    let (u, v) = ((x + dx).clamp(0, sw as i64 - 1), (y + dy).clamp(0, sh as i64 - 1));
                    who[v as usize * sw + u as usize] > 60
                }))
            };
            let pairs: Vec<_> = marks(b).into_par_iter().filter_map(|p| {
                let q = follow(b, &now, p)?;
                let back = follow(&now, b, q)?;
                // Found again on the way back, or it was a different place.
                ((back.0 - p.0).hypot(back.1 - p.1) < 0.4).then_some((p, q, near_person(p.0, p.1)))
            }).collect();
            seen.push((pairs.iter().filter(|p| !p.2).map(|p| (p.0, p.1)).collect(), pairs.iter().map(|p| (p.0, p.1)).collect()));
        }
        before = Some(now);
        progress((n + 1) as f32 / frames as f32);
    }
    let mid = (w as f32 / 2.0, h as f32 / 2.0);
    let small = w.min(h) as f32;
    // One way for the whole clip: changing over half way would jump.
    let place = seen[1..].iter().filter(|s| s.0.len() >= 16).count() * 10 >= (seen.len() - 1) * 9;
    let all: Vec<_> = seen.par_iter().map(|s| guesses(if place { &s.0 } else { &s.1 }, mid)).collect();
    let mut last = [0.0; 4];
    Ok(believe(&all, mid.1).into_iter().map(|m| {
        // Where nothing can be told, it most likely carried on.
        last = m.map_or(last.map(|v| v * 0.8), |m| [m[0] / small, m[1] / small, m[2], m[3]]);
        last
    }).collect())
}

/// Pictures between the ones that were filmed, or an even choice of them.
fn retimed(speed: f64) -> Option<String> {
    if (speed - 1.0).abs() < 1e-3 { return None; }
    let rate = FPS / speed;
    let even = speed > 1.0 && (speed - speed.round()).abs() < 1e-3;
    let how = if even { format!("fps={rate:.6}") } else { format!("minterpolate=fps={rate:.6}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1:scd=fdiff:scd_threshold=25") };
    Some(format!("{how},setpts=N/{FPS}/TB"))
}

fn name(j: &Job) -> String {
    format!("{}-{}x{}-{:.0}", cutout::key_of(&j.path, 0), j.w, j.h, j.speed * 10000.0)
}

/// One made earlier that covers this part.
fn kept(folder: &Path, name: &str, j: &Job) -> Option<Smooth> {
    std::fs::read_dir(folder).ok()?.flatten().find_map(|e| {
        let p = e.path();
        if p.extension()? != "mp4" { return None; }
        let mut parts = p.file_stem()?.to_str()?.split('_');
        if parts.next()? != name { return None; }
        let (from, to) = (parts.next()?.parse::<f64>().ok()? / 1000.0, parts.next()?.parse::<f64>().ok()? / 1000.0);
        let s = Smooth { path: p.clone(), from, to, speed: j.speed };
        s.covers(j.from, j.to, j.source_len, j.speed).then_some(s)
    })
}

/// Make the clip flow. `progress` gets 0 to 1. The error is a sentence to show.
pub fn prepare(j: &Job, folder: &Path, stop: &AtomicBool, progress: impl Fn(f32)) -> Result<Smooth, String> {
    let name = name(j);
    if let Some(s) = kept(folder, &name, j) { return Ok(s); }
    if j.to - j.from > LONGEST { return Err("That clip is longer than 10 minutes. Cut out the part you need, then try again.".into()); }
    std::fs::create_dir_all(folder).map_err(|_| "The result couldn't be saved. Is the disk full?".to_owned())?;
    let from = snap((j.from - SPARE).max(0.0));
    let to = (j.to + SPARE).min(j.source_len);
    let frames = ((to - from) * FPS).round().max(1.0) as usize;
    let steps = watch(j, from, frames, stop, &|v| progress(v * 0.45))?;
    let short = j.w.min(j.h) as f32;
    let (mut moves, zoom) = plan(&steps, j.w as f32 / short, j.h as f32 / short);
    for m in &mut moves { m[0] *= short; m[1] *= short; }

    let path = folder.join(format!("{name}_{:.0}_{:.0}.mp4", from * 1000.0, to * 1000.0));
    let part = folder.join(format!("part-{}-{name}.mp4", std::process::id()));
    let mut last = "This computer can't make videos. Please install the app again.".to_owned();
    for enc in crate::export::encoders() {
        match write(j, from, &moves, zoom, enc, &part, stop, &|v| progress(0.45 + v * 0.54)) {
            Ok(()) => {
                std::fs::rename(&part, &path).map_err(|_| "The result couldn't be saved. Is the disk full?".to_owned())?;
                progress(1.0);
                return Ok(Smooth { path, from, to, speed: j.speed });
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                if e == STOPPED { return Err(e); }
                last = e;
            }
        }
    }
    Err(last)
}

#[allow(clippy::too_many_arguments)]
fn write(j: &Job, from: f64, moves: &[Step], zoom: f32, enc: &str, part: &Path, stop: &AtomicBool, progress: &impl Fn(f32)) -> Result<(), String> {
    let missing = |_| "The video tools (FFmpeg) are missing.".to_owned();
    let source = Source { path: j.path.clone(), media: Media::Video, turn: 0, flip: false, hdr: j.hdr, speed: 1.0, w: j.w, h: j.h };
    let mut reader = Reader::open(source, from).map_err(missing)?;
    // Lossy, but far finer than what is filmed or saved.
    let rate = format!("{}k", (j.w * j.h / 40).clamp(8_000, 90_000));
    let filters = [retimed(j.speed), Some("scale=out_color_matrix=bt709:out_range=tv,format=yuv420p".into())].into_iter().flatten().collect::<Vec<_>>().join(",");
    let mut child = ffmpeg().args(["-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", j.w, j.h), "-r", &FPS.to_string(), "-i", "-", "-vf", &filters, "-r", &FPS.to_string()])
        .args(["-c:v", enc, "-b:v", &rate, "-g", "15", "-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-movflags", "+faststart"]).arg(part)
        .stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().map_err(missing)?;
    let mut err = child.stderr.take().expect("piped");
    let words = std::thread::spawn(move || { let mut s = String::new(); let _ = err.read_to_string(&mut s); s });
    let mut pipe = child.stdin.take().expect("piped");
    let (cx, cy) = (j.w as f32 / 2.0, j.h as f32 / 2.0);
    let mut stopped = false;
    for (n, d) in moves.iter().enumerate() {
        stopped = stop.load(Ordering::Relaxed);
        if stopped { break; }
        let Some(f) = reader.get(from + n as f64 / FPS) else { break };
        let fine = if zoom == 1.0 { pipe.write_all(&f.data) } else {
            let mut out = Frame::new(j.w, j.h);
            out.data.par_chunks_exact_mut(j.w * 4).enumerate().for_each(|(y, row)| for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let (u, v) = from_where(d, zoom, x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let c = sharp(f, u + cx - 0.5, v + cy - 0.5);
                px.copy_from_slice(&[c[0], c[1], c[2], 255]);
            });
            pipe.write_all(&out.data)
        };
        if fine.is_err() { break; }
        progress((n + 1) as f32 / moves.len() as f32);
    }
    drop(pipe);
    if stopped {
        let _ = child.kill();
        let _ = child.wait();
        return Err(STOPPED.into());
    }
    let fine = child.wait().is_ok_and(|s| s.success());
    let words = words.join().unwrap_or_default();
    if fine { Ok(()) } else if words.contains("No space left") { Err("The disk is full. Free some space and try again.".into()) } else { Err("That clip couldn't be made smooth.".into()) }
}

/// A point between points, read from sixteen around it so that moving a picture doesn't soften it.
fn sharp(f: &Frame, x: f32, y: f32) -> [u8; 3] {
    let (i, j) = (x.floor(), y.floor());
    if i < 1.0 || j < 1.0 || i + 2.0 >= f.w as f32 || j + 2.0 >= f.h as f32 { let c = sample(f, x, y); return [c[0], c[1], c[2]].map(|v| (v + 0.5) as u8); }
    let bend = |t: f32| [((-0.5 * t + 1.0) * t - 0.5) * t, (1.5 * t - 2.5) * t * t + 1.0, ((-1.5 * t + 2.0) * t + 0.5) * t, (0.5 * t - 0.5) * t * t];
    let (kx, ky) = (bend(x - i), bend(y - j));
    let mut sum = [0.0f32; 3];
    for (b, ky) in ky.iter().enumerate() {
        let at = ((j as usize + b - 1) * f.w + i as usize - 1) * 4;
        for (a, kx) in kx.iter().enumerate() {
            let k = kx * ky;
            for c in 0..3 { sum[c] += f32::from(f.data[at + a * 4 + c]) * k; }
        }
    }
    sum.map(|v| (v + 0.5).clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{hash, paint};

    /// A wall with a pattern, seen from a camera that moved.
    fn wall(dx: f32, dy: f32) -> Frame {
        let blob = |x: f32, y: f32| (x * 0.21).sin() * (y * 0.17).cos() * 60.0 + (x * 0.05 + y * 0.11).sin() * 50.0 + 128.0;
        paint(320, 320, |x, y| [blob(x as f32 + dx, y as f32 + dy); 3])
    }

    #[test]
    fn a_small_movement_is_measured_finely() {
        let (a, b) = (levels(Grey::of(&wall(0.0, 0.0))), levels(Grey::of(&wall(3.3, -1.7))));
        let pairs: Vec<_> = corners(&a[0]).into_iter().filter_map(|p| Some((p, follow(&a, &b, p)?))).collect();
        assert!(pairs.len() > 40, "{}", pairs.len());
        let m = agree(&pairs, (160.0, 160.0), true, (-3.0, 2.0)).unwrap().0;
        assert!((m[0] + 3.3).abs() < 0.06 && (m[1] - 1.7).abs() < 0.06 && m[2].abs() < 0.001 && m[3].abs() < 0.001, "{m:?}");
    }

    #[test]
    fn a_few_that_move_by_themselves_are_not_believed() {
        let pairs: Vec<_> = (0..100).map(|i| {
            let p = ((i % 10) as f32 * 30.0, (i / 10) as f32 * 30.0);
            (p, if i % 3 == 0 { (p.0 + 20.0, p.1 + 9.0) } else { (p.0 + 2.0, p.1 - 1.0) })
        }).collect();
        let m = agree(&pairs, (150.0, 150.0), true, (3.0, 0.0)).unwrap().0;
        assert!((m[0] - 2.0).abs() < 0.01 && (m[1] + 1.0).abs() < 0.01, "{m:?}");
    }

    #[test]
    fn a_hand_that_crosses_the_picture_is_not_followed() {
        let place = |n: usize| ([0.5 + n as f32 * 0.02, -0.3, 0.0, 0.0], 40);
        // For three pictures the hand covers more of it than the place does.
        let all: Vec<_> = (0..30).map(|n| if (10..13).contains(&n) { vec![([-7.8, -0.3, 0.0, 0.0], 60), place(n)] } else if n == 20 { vec![] } else { vec![place(n)] }).collect();
        let got = believe(&all, 500.0);
        for (n, g) in got.iter().enumerate() { assert_eq!(*g, (n != 20).then_some(place(n).0), "{n}"); }
    }

    #[test]
    fn shake_goes_and_a_slow_turn_of_the_camera_stays() {
        let steps: Vec<Step> = (0..120).map(|n| [0.004 + (hash(n, 1, 1) - 0.5) * 0.012, (hash(n, 2, 1) - 0.5) * 0.012, 0.0, 0.0]).collect();
        let (moves, zoom) = plan(&steps, 1.0, 1.78);
        assert!(zoom > 1.0 && zoom <= CROP, "{zoom}");
        let after: Vec<Step> = (1..120).map(|n| std::array::from_fn(|c| steps[n][c] + moves[n][c] - moves[n - 1][c])).collect();
        assert!(shake(&after) < shake(&steps) / 15.0, "{} {}", shake(&after), shake(&steps));
        let went = |s: &[Step]| s.iter().map(|s| s[0]).sum::<f32>();
        assert!((went(&after) - went(&steps[1..])).abs() < 0.03);
    }

    #[test]
    fn a_steady_clip_is_left_alone() {
        let steps = vec![[0.003, 0.0, 0.0, 0.0]; 60];
        assert_eq!(plan(&steps, 1.0, 1.0).1, 1.0);
    }

    #[test]
    fn no_edge_ever_shows() {
        let moves = [[0.05, -0.03, 0.02, 0.01], [-0.04, 0.02, -0.02, -0.01]];
        let z = room(&moves, 1.0, 1.78);
        for d in &moves { for (x, y) in [(-0.5, -0.89), (0.5, 0.89)] { let (u, v) = from_where(d, z, x, y); assert!(u.abs() <= 0.5 && v.abs() <= 0.89); } }
    }

    #[test]
    fn whole_speeds_choose_pictures_and_others_make_them() {
        assert_eq!(retimed(1.0), None);
        assert!(retimed(2.0).unwrap().starts_with("fps=15.0"));
        assert!(retimed(0.5).unwrap().starts_with("minterpolate=fps=60.0"));
        assert!(retimed(1.5).unwrap().starts_with("minterpolate=fps=20.0"));
    }
}
