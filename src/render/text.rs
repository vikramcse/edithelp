//! Words and emoji on the picture. Lettering is drawn once into small sprites and kept; each
//! frame only moves, fades or recolours them.

use super::{hash, sample, smooth};
use crate::media::Frame;
use crate::project::Words;
use cosmic_text::{Align, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

pub struct Style {
    pub name: &'static str,
    font: &'static str,
    weight: u16,
    caps: bool,
    size: f32,
    fill: [u8; 3],
    /// Bottom colour, for a gradient.
    fill2: Option<[u8; 3]>,
    /// Between the two, in clear bands instead of a gradient.
    band: Option<[u8; 3]>,
    /// Outline colour and width (share of the letter size).
    edge: Option<([u8; 3], f32)>,
    /// Box behind the words, with opacity.
    back: Option<([u8; 3], f32)>,
    glow: Option<[u8; 3]>,
    shadow: f32,
    /// The word being said, in the "Highlight words" animation.
    hot: [u8; 3],
}

const BASE: Style = Style {
    name: "", font: "Poppins", weight: 800, caps: false, size: 1.0, fill: [255; 3], fill2: None, band: None, edge: None,
    back: None, glow: None, shadow: 0.0, hot: [255, 214, 10],
};
const INK: [u8; 3] = [16, 14, 20];
/// The orange and green of the Indian flag, bright enough to read over video.
pub const SAFFRON: [u8; 3] = [255, 153, 51];
pub const GREEN: [u8; 3] = [30, 170, 60];

pub const STYLES: &[Style] = &[
    Style { name: "Bold", edge: Some((INK, 0.075)), shadow: 0.35, ..BASE },
    Style { name: "Clean", weight: 600, shadow: 0.55, ..BASE },
    Style { name: "Black box", weight: 600, size: 0.85, back: Some((INK, 0.86)), ..BASE },
    Style { name: "White box", weight: 600, size: 0.85, fill: INK, back: Some(([255; 3], 0.97)), hot: [225, 48, 108], ..BASE },
    Style { name: "Yellow box", size: 0.85, fill: INK, back: Some(([255, 214, 10], 1.0)), hot: [200, 30, 60], ..BASE },
    Style { name: "Meme", font: "Anton", weight: 400, caps: true, size: 1.25, edge: Some(([0; 3], 0.07)), ..BASE },
    Style { name: "Comic", font: "Luckiest Guy", weight: 400, caps: true, size: 1.2, fill: [255, 221, 51], edge: Some((INK, 0.1)), shadow: 0.5, hot: [255, 255, 255], ..BASE },
    Style { name: "Sweet", font: "Luckiest Guy", weight: 400, size: 1.15, fill: [255, 140, 180], fill2: Some([255, 92, 138]), edge: Some(([255; 3], 0.1)), shadow: 0.35, hot: [120, 90, 255], ..BASE },
    Style { name: "Cartoon", font: "Luckiest Guy", weight: 400, size: 1.2, fill: [255, 242, 120], fill2: Some([255, 168, 60]), edge: Some(([24, 34, 98], 0.13)), shadow: 0.6, hot: [255, 255, 255], ..BASE },
    Style { name: "Fancy", font: "Pacifico", weight: 400, size: 1.15, shadow: 0.6, ..BASE },
    Style { name: "Marker", font: "Permanent Marker", weight: 400, size: 1.1, edge: Some((INK, 0.05)), ..BASE },
    Style { name: "Movie", font: "Bebas Neue", weight: 400, caps: true, size: 1.4, fill: [246, 240, 226], shadow: 0.6, ..BASE },
    Style { name: "Headline", font: "Bebas Neue", weight: 400, caps: true, size: 1.5, edge: Some((INK, 0.035)), shadow: 1.0, ..BASE },
    Style { name: "Tricolour", font: "Anton", weight: 400, caps: true, size: 1.4, fill: SAFFRON, band: Some([255; 3]), fill2: Some(GREEN), edge: Some((INK, 0.05)), shadow: 0.9, ..BASE },
    Style { name: "Neon pink", font: "Pacifico", weight: 400, size: 1.1, fill: [255, 236, 246], glow: Some([255, 30, 140]), ..BASE },
    Style { name: "Neon blue", weight: 600, fill: [232, 250, 255], glow: Some([0, 150, 255]), ..BASE },
    Style { name: "Sunset", fill: [255, 214, 90], fill2: Some([255, 74, 110]), edge: Some(([255; 3], 0.06)), shadow: 0.4, hot: [90, 60, 240], ..BASE },
    Style { name: "Alarm", font: "Anton", weight: 400, caps: true, size: 1.3, fill: [255, 48, 48], edge: Some(([255; 3], 0.07)), shadow: 0.5, hot: [0, 0, 0], ..BASE },
    // Emoji on their own.
    Style { name: "Sticker", size: 2.6, ..BASE },
];

pub const ANIMS: &[(&str, &str)] = &[
    ("", "Just appears"),
    ("Pop", "Springs up"),
    ("Fade", "Gently appears"),
    ("Slide up", "Rises into place"),
    ("Drop", "Falls and bounces"),
    ("Slam", "Hits the screen"),
    ("Spin", "Twirls in"),
    ("Typewriter", "Letter by letter"),
    ("Word by word", "Each word pops in turn"),
    ("Highlight words", "Lights up each word, like captions"),
    ("Shake", "Trembles"),
    ("Wobble", "Rocks side to side"),
    ("Pulse", "Grows and shrinks"),
    ("Float", "Drifts up and down"),
];

struct Type {
    fonts: FontSystem,
    ink: SwashCache,
}

static TYPE: LazyLock<Mutex<Type>> = LazyLock::new(|| {
    let mut fonts = FontSystem::new();
    // Ours come with the app, so a video looks the same on Mac and Windows. The computer's own
    // fonts fill in other languages and emoji.
    for data in [
        include_bytes!("../../assets/fonts/Poppins-ExtraBold.ttf").as_slice(),
        include_bytes!("../../assets/fonts/Poppins-SemiBold.ttf"),
        include_bytes!("../../assets/fonts/Anton-Regular.ttf"),
        include_bytes!("../../assets/fonts/BebasNeue-Regular.ttf"),
        include_bytes!("../../assets/fonts/Pacifico-Regular.ttf"),
        include_bytes!("../../assets/fonts/PermanentMarker-Regular.ttf"),
        include_bytes!("../../assets/fonts/LuckiestGuy-Regular.ttf"),
    ] {
        fonts.db_mut().load_font_data(data.to_vec());
    }
    Mutex::new(Type { fonts, ink: SwashCache::new() })
});

/// A piece that animates by itself: a word, or a letter for the typewriter.
struct Unit {
    /// Outline, shadow and glow; then the letters; then the letters lit up.
    under: Option<Frame>,
    fill: Frame,
    hot: Option<Frame>,
    x: f32,
    y: f32,
}

struct Block {
    w: f32,
    h: f32,
    back: Option<Frame>,
    units: Vec<Unit>,
    pad: f32,
}

#[derive(Default)]
pub struct Letters {
    kept: HashMap<String, Arc<Block>>,
    /// Where each piece of text was last drawn: id and `[left, top, width, height]` in shares.
    pub boxes: Vec<(u64, [f32; 4])>,
}

fn style(name: &str) -> &'static Style {
    STYLES.iter().find(|s| s.name == name).unwrap_or(&STYLES[0])
}

/// Coverage of `mask` grown by `r` pixels, softly edged.
fn grow(mask: &[f32], w: usize, h: usize, r: f32) -> Vec<f32> {
    let n = r.ceil() as i32 + 1;
    let mut ring = Vec::new();
    for dy in -n..=n {
        for dx in -n..=n {
            let k = (r + 0.5 - (dx as f32).hypot(dy as f32)).clamp(0.0, 1.0);
            if k > 0.0 { ring.push((dx, dy, k)); }
        }
    }
    let mut out = vec![0.0f32; w * h];
    out.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            for &(dx, dy, k) in &ring {
                let (u, v) = (x as i32 + dx, y as i32 + dy);
                if u >= 0 && v >= 0 && (u as usize) < w && (v as usize) < h {
                    *o = (*o).max(mask[v as usize * w + u as usize] * k);
                }
                if *o >= 1.0 { break; }
            }
        }
    });
    out
}

/// Box blur, three times: close to a true soft blur.
fn soften(mask: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut a = mask.to_vec();
    let run = |src: &[f32], n: usize, stride: usize, lines: usize, jump: usize| {
        let mut out = vec![0.0; src.len()];
        for l in 0..lines {
            let at = |i: usize| l * jump + i * stride;
            let mut sum: f32 = (0..=r.min(n - 1)).map(|i| src[at(i)]).sum();
            for i in 0..n {
                out[at(i)] = sum / (2 * r + 1) as f32;
                if i + r + 1 < n { sum += src[at(i + r + 1)]; }
                if i >= r { sum -= src[at(i - r)]; }
            }
        }
        out
    };
    for _ in 0..3 {
        a = run(&a, w, 1, h, w);
        a = run(&a, h, w, w, 1);
    }
    a
}

/// Layer a colour over a premultiplied sprite.
fn over(f: &mut Frame, i: usize, c: [f32; 3], a: f32) {
    let a = a.clamp(0.0, 1.0);
    let px = &mut f.data[i * 4..i * 4 + 4];
    for k in 0..3 { px[k] = (f32::from(px[k]) * (1.0 - a) + c[k] * a + 0.5) as u8; }
    px[3] = (f32::from(px[3]) * (1.0 - a) + 255.0 * a + 0.5) as u8;
}

fn build(text: &str, s: &Style, colour: Option<[u8; 3]>, em: f32, wrap: f32, letters: bool) -> Block {
    let text = if s.caps { text.to_uppercase() } else { text.to_owned() };
    let mut ty = TYPE.lock().unwrap_or_else(|e| e.into_inner());
    let Type { fonts, ink } = &mut *ty;
    let mut b = Buffer::new(fonts, Metrics::new(em, em * 1.22));
    b.set_size(fonts, Some(wrap), None);
    b.set_text(fonts, &text, &Attrs::new().family(Family::Name(s.font)).weight(Weight(s.weight)), Shaping::Advanced);
    for l in &mut b.lines { l.set_align(Some(Align::Center)); }
    b.shape_until_scroll(fonts, false);

    // Group glyphs into the pieces that move together.
    struct Piece { glyphs: Vec<(i32, i32, cosmic_text::CacheKey)> }
    let mut pieces: Vec<Piece> = Vec::new();
    let (mut left, mut right, mut bottom) = (f32::MAX, 0.0f32, 0.0f32);
    let mut lines = Vec::new();
    for run in b.layout_runs() {
        lines.push(run.line_y);
        let mut last = usize::MAX;
        let mut gap = true;
        for g in run.glyphs {
            let blank = run.text.get(g.start..g.end).is_some_and(|t| t.trim().is_empty());
            if blank { gap = true; continue; }
            left = left.min(g.x);
            right = right.max(g.x + g.w);
            if gap || (letters && g.start != last) { pieces.push(Piece { glyphs: Vec::new() }); }
            gap = false;
            last = g.start;
            let p = g.physical((0.0, 0.0), 1.0);
            pieces.last_mut().expect("just added").glyphs.push((p.x, p.y + run.line_y.round() as i32, p.cache_key));
        }
        bottom = bottom.max(run.line_top + run.line_height);
    }
    if pieces.is_empty() {
        return Block { w: 1.0, h: 1.0, back: None, units: Vec::new(), pad: 0.0 };
    }
    let (w, h) = (right - left, bottom);
    // The line a point of a letter stands on.
    let line_of = |y: f32| lines.iter().copied().find(|l| y <= *l).or(lines.last().copied()).unwrap_or(0.0);

    let edge = s.edge.map_or(0.0, |(_, k)| k * em);
    let soft = if s.glow.is_some() { em * 0.22 } else if s.shadow > 0.0 { em * 0.09 } else { 0.0 };
    let pad = (edge + soft * 2.0).ceil() as i32 + 3;
    let units = pieces.iter().filter_map(|p| {
        let mut images = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for &(gx, gy, key) in &p.glyphs {
            let Some(img) = ink.get_image(fonts, key).clone() else { continue };
            if img.placement.width == 0 { continue; }
            let (x, y) = (gx + img.placement.left, gy - img.placement.top);
            x0 = x0.min(x); y0 = y0.min(y);
            x1 = x1.max(x + img.placement.width as i32); y1 = y1.max(y + img.placement.height as i32);
            images.push((x, y, img));
        }
        if images.is_empty() { return None; }
        x0 -= pad; y0 -= pad; x1 += pad; y1 += pad;
        let (uw, uh) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut mask = vec![0.0f32; uw * uh];
        let mut fill = Frame::new(uw, uh);
        let mut hot = Frame::new(uw, uh);
        let mut painted = false;
        for (x, y, img) in &images {
            let iw = img.placement.width as usize;
            for j in 0..img.placement.height as usize {
                for i in 0..iw {
                    let at = (*y - y0) as usize + j;
                    let at = at * uw + (*x - x0) as usize + i;
                    let n = j * iw + i;
                    match img.content {
                        SwashContent::Color => {
                            painted = true;
                            let c = &img.data[n * 4..n * 4 + 4];
                            let a = f32::from(c[3]) / 255.0;
                            mask[at] = mask[at].max(a);
                            for f in [&mut fill, &mut hot] { over(f, at, [c[0], c[1], c[2]].map(f32::from), a); }
                        }
                        _ => {
                            let a = f32::from(img.data[n]) / 255.0;
                            mask[at] = mask[at].max(a);
                            let t = ((at / uw) as f32 + y0 as f32) / em;
                            let t = (t.rem_euclid(1.22) - 0.25).clamp(0.0, 0.8) / 0.8;
                            let mix = |a: [u8; 3], b: [u8; 3], t: f32| -> [f32; 3] { std::array::from_fn(|k| f32::from(a[k]) * (1.0 - t) + f32::from(b[k]) * t) };
                            let c = match (colour, s.band) {
                                (Some(c), _) => c.map(f32::from),
                                (None, Some(mid)) => {
                                    // Thirds of a capital letter, which stands on the line and is about 0.86 tall.
                                    let up = (line_of(*y as f32 + j as f32) - (*y as f32 + j as f32)) / em;
                                    let t = 1.0 - (up / 0.86).clamp(0.0, 1.0);
                                    let step = |at: f32| super::smooth((t - at) / 0.05 + 0.5);
                                    let top = mix(s.fill, mid, step(0.333));
                                    let low = s.fill2.unwrap_or(s.fill);
                                    std::array::from_fn(|k| top[k] + (f32::from(low[k]) - top[k]) * step(0.667))
                                }
                                (None, None) => mix(s.fill, s.fill2.unwrap_or(s.fill), t),
                            };
                            over(&mut fill, at, c, a);
                            over(&mut hot, at, s.hot.map(f32::from), a);
                        }
                    }
                }
            }
        }
        let mut under = Frame::new(uw, uh);
        let sticker = painted && s.name == "Sticker";
        let shape = if edge > 0.0 { grow(&mask, uw, uh, edge) } else { mask.clone() };
        if let Some(c) = s.glow {
            let wide = soften(&mask, uw, uh, (em * 0.13) as usize + 1);
            let tight = soften(&mask, uw, uh, (em * 0.035) as usize + 1);
            for i in 0..uw * uh { over(&mut under, i, c.map(f32::from), (wide[i] * 1.5 + tight[i] * 0.9).min(1.0)); }
        } else if s.shadow > 0.0 || sticker {
            let blur = soften(&shape, uw, uh, (em * 0.035) as usize + 1);
            let drop = (em * 0.045) as usize;
            for i in drop * uw..uw * uh { over(&mut under, i, [0.0; 3], blur[i - drop * uw] * s.shadow.max(0.3)); }
        }
        if let Some((c, _)) = s.edge {
            for i in 0..uw * uh { over(&mut under, i, c.map(f32::from), shape[i]); }
        }
        Some(Unit { under: Some(under), fill, hot: Some(hot), x: x0 as f32 - left, y: y0 as f32 })
    }).collect();

    let pad = if s.back.is_some() { em * 0.34 } else { 0.0 };
    let back = s.back.map(|(c, a)| {
        let (bw, bh) = ((w + pad * 2.0).ceil() as usize, (h + pad * 1.1).ceil() as usize);
        let r = em * 0.3;
        let mut f = Frame::new(bw, bh);
        for y in 0..bh {
            for x in 0..bw {
                let qx = ((x as f32 + 0.5 - bw as f32 / 2.0).abs() - bw as f32 / 2.0 + r).max(0.0);
                let qy = ((y as f32 + 0.5 - bh as f32 / 2.0).abs() - bh as f32 / 2.0 + r).max(0.0);
                over(&mut f, y * bw + x, c.map(f32::from), (r + 0.5 - qx.hypot(qy)).clamp(0.0, 1.0) * a);
            }
        }
        f
    });
    Block { w, h, back, units, pad }
}

#[derive(Clone, Copy)]
struct Move { zoom: f32, x: f32, y: f32, angle: f32, alpha: f32 }

/// A springy 0 to 1 that overshoots a little.
fn spring(t: f32) -> f32 {
    if t <= 0.0 { 0.0 } else { 1.0 - (-9.0 * t).exp() * (t * 15.0).cos() }
}

/// Draw a sprite whose top left rests at `(x, y)`, moved about the point `(cx, cy)`.
fn stamp(f: &mut Frame, s: &Frame, x: f32, y: f32, cx: f32, cy: f32, m: Move) {
    if m.alpha <= 0.003 || m.zoom <= 0.01 { return; }
    let (sin, cos) = m.angle.sin_cos();
    let to = |px: f32, py: f32| {
        let (dx, dy) = ((px - cx) * m.zoom, (py - cy) * m.zoom);
        (dx * cos - dy * sin + cx + m.x, dx * sin + dy * cos + cy + m.y)
    };
    let (sw, sh) = (s.w as f32, s.h as f32);
    let c = [to(x, y), to(x + sw, y), to(x, y + sh), to(x + sw, y + sh)];
    let lo = |v: [f32; 4]| v.into_iter().fold(f32::MAX, f32::min).floor().max(0.0) as usize;
    let hi = |v: [f32; 4], n: usize| (v.into_iter().fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(n);
    let (x0, x1) = (lo(c.map(|p| p.0)), hi(c.map(|p| p.0), f.w));
    let (y0, y1) = (lo(c.map(|p| p.1)), hi(c.map(|p| p.1), f.h));
    if x0 >= x1 || y0 >= y1 { return; }
    let w = f.w;
    f.data[y0 * w * 4..y1 * w * 4].par_chunks_exact_mut(w * 4).enumerate().for_each(|(j, row)| {
        let py = (y0 + j) as f32 + 0.5 - cy - m.y;
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - cx - m.x;
            let u = (dx * cos + py * sin) / m.zoom + cx - x;
            let v = (-dx * sin + py * cos) / m.zoom + cy - y;
            if u < 0.0 || v < 0.0 || u >= sw || v >= sh { continue; }
            let c = sample(s, u - 0.5, v - 0.5);
            let a = c[3] / 255.0 * m.alpha;
            if a <= 0.0 { continue; }
            let out = &mut row[px * 4..px * 4 + 3];
            for k in 0..3 { out[k] = (f32::from(out[k]) * (1.0 - a) + c[k] * m.alpha + 0.5) as u8; }
        }
    });
}

impl Letters {
    pub fn draw(&mut self, f: &mut Frame, w: &Words, t: f32) {
        if w.text.trim().is_empty() { return; }
        let s = style(&w.style);
        let em = (f.w.min(f.h) as f32 * 0.085 * s.size * w.size).max(4.0);
        let letters = w.anim == "Typewriter";
        let key = format!("{}|{}|{:?}|{em:.1}|{letters}|{}", w.text, s.name, w.colour, f.w);
        if self.kept.len() > 160 { self.kept.clear(); }
        let block = self.kept.entry(key).or_insert_with(|| Arc::new(build(&w.text, s, w.colour, em, f.w as f32 * 0.9, letters))).clone();

        let (cx, cy) = (w.x * f.w as f32, w.y * f.h as f32);
        let (left, top) = ((cx - block.w / 2.0).round(), (cy - block.h / 2.0).round());
        let pad = block.pad.max(em * 0.1);
        self.boxes.push((w.id, [
            (left - pad) / f.w as f32, (top - pad * 0.55) / f.h as f32,
            (block.w + pad * 2.0) / f.w as f32, (block.h + pad * 1.1) / f.h as f32,
        ]));

        let len = w.len as f32;
        let go = |t: f32| (t / 0.25).clamp(0.0, 1.0);
        let mut m = Move { zoom: 1.0, x: 0.0, y: 0.0, angle: 0.0, alpha: 1.0 };
        // Half a frame in, so the very first frame already shows something.
        let t = t + 0.017;
        match w.anim.as_str() {
            "Pop" => { m.zoom = spring(t); m.alpha = go(t * 2.5); }
            "Fade" => m.alpha = smooth(t / 0.4),
            "Slide up" => { m.y = em * 1.2 * (1.0 - spring(t * 0.8)); m.alpha = go(t); }
            "Drop" => { m.y = -(f.h as f32) * 0.4 * (-7.0 * t).exp() * (t * 13.0).cos().abs(); m.alpha = go(t * 2.0); }
            "Slam" => {
                m.zoom = 1.0 + 2.6 * (1.0 - smooth(t / 0.14));
                m.alpha = go(t * 2.5);
                let k = (1.0 - (t - 0.14) / 0.25).clamp(0.0, 1.0) * f32::from(u8::from(t > 0.14)) * em * 0.12;
                m.x = (hash((t * 30.0) as u32, 1, 3) - 0.5) * k;
                m.y = (hash((t * 30.0) as u32, 2, 3) - 0.5) * k;
            }
            "Spin" => { let k = 1.0 - smooth(t / 0.45); m.angle = -5.0 * k; m.zoom = 1.0 - k * 0.9; }
            "Shake" => {
                let n = (t * 22.0) as u32;
                m.x = (hash(n, 1, 8) - 0.5) * em * 0.14;
                m.y = (hash(n, 2, 8) - 0.5) * em * 0.14;
                m.angle = (hash(n, 3, 8) - 0.5) * 0.04;
            }
            "Wobble" => { m.angle = 0.09 * (t * 5.0).sin(); m.zoom = spring(t); }
            "Pulse" => m.zoom = 1.0 + 0.07 * (t * 6.5).sin(),
            "Float" => { m.y = em * 0.16 * (t * 2.6).sin(); m.alpha = go(t); }
            _ => {}
        }
        if len > 0.6 && !w.caption { m.alpha *= ((len - t) / 0.14).clamp(0.0, 1.0); }

        if let Some(b) = &block.back {
            stamp(f, b, left - block.pad, top - block.pad * 0.55, cx, cy, m);
        }
        let n = block.units.len().max(1) as f32;
        // Spread the words over the time they are up, leaving a moment to read the last one.
        let talk = if w.caption { len } else { (len * 0.75).min(n * 0.4) };
        let mut own = vec![m; block.units.len()];
        let mut lit = usize::MAX;
        for (i, u) in own.iter_mut().enumerate() {
            let at = t - i as f32 * talk / n;
            match w.anim.as_str() {
                "Typewriter" => u.alpha *= f32::from(u8::from(t > i as f32 * (len * 0.6 / n).min(0.06))),
                "Word by word" => { u.zoom = spring(at * 1.4); u.alpha *= go(at * 3.0); }
                "Highlight words" => {
                    if at >= 0.0 { lit = i; }
                    if at >= 0.0 && at < talk / n { u.zoom = 1.0 + 0.09 * smooth(at / 0.08); }
                }
                _ => {}
            }
        }
        let alone = matches!(w.anim.as_str(), "Word by word" | "Highlight words");
        for pass in 0..2 {
            for (i, u) in block.units.iter().enumerate() {
                let sprite = match pass {
                    0 => u.under.as_ref(),
                    _ if i == lit => u.hot.as_ref(),
                    _ => Some(&u.fill),
                };
                let (x, y) = (left + u.x, top + u.y);
                let (px, py) = if alone { (x + u.fill.w as f32 / 2.0, y + u.fill.h as f32 / 2.0) } else { (cx, cy) };
                if let Some(s) = sprite { stamp(f, s, x, y, px, py, own[i]); }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(text: &str, style: &str, anim: &str, t: f32) -> usize {
        let mut f = Frame::filled(360, 640, [90, 90, 90, 255]);
        let before = f.clone();
        let w = Words { text: text.into(), style: style.into(), anim: anim.into(), ..Default::default() };
        Letters::default().draw(&mut f, &w, t);
        f.data.chunks(4).zip(before.data.chunks(4)).filter(|(a, b)| a != b).count()
    }

    #[test]
    fn every_style_and_animation_shows_words() {
        for s in STYLES { assert!(ink("Hello you", s.name, "", 1.0) > 400, "{}", s.name); }
        for (a, _) in ANIMS { assert!(ink("Hello you", "Bold", a, 1.5) > 400, "{a}"); }
    }

    #[test]
    fn hindi_and_emoji_are_drawn_and_empty_text_is_not() {
        assert!(ink("नमस्ते दोस्तों", "Bold", "", 1.0) > 400);
        assert!(ink("😂", "Sticker", "", 1.0) > 2000);
        assert_eq!(ink("   ", "Bold", "Pop", 1.0), 0);
    }

    #[test]
    fn the_typewriter_types() {
        let at = |t| ink("Typing all of this", "Bold", "Typewriter", t);
        assert!(at(0.05) > 0 && at(0.05) < at(0.4) && at(0.4) < at(1.6));
    }
}
