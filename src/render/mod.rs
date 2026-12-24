//! Turns a moment of the project into a picture. The preview and the export both use this, so the
//! file always matches what was on screen.

pub mod color;
pub mod fx;
pub mod text;
pub mod transition;

use crate::media::{Frame, Readers, Source};
use crate::project::{Behind, Clip, FRAME, Fit, Mask, Media, Overlay, Project};
use rayon::prelude::*;

/// Repeatable randomness: the same moment always looks the same.
pub fn hash(a: u32, b: u32, c: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77) ^ c.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h as f32 / u32::MAX as f32
}

pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How the picture is moved: zoom about the centre, shift (share of the frame), turn (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
    pub angle: f32,
}

impl Pose {
    pub const STILL: Pose = Pose { zoom: 1.0, x: 0.0, y: 0.0, angle: 0.0 };
    fn then(self, o: Pose) -> Pose {
        Pose { zoom: self.zoom * o.zoom, x: self.x + o.x, y: self.y + o.y, angle: self.angle + o.angle }
    }
}

pub const MOTIONS: &[(&str, &str)] = &[
    ("", "Still"),
    ("Slow zoom in", "Creeps closer. Good for photos and stories"),
    ("Slow zoom out", "Slowly shows more"),
    ("Punch in", "Jumps closer. Hides a cut and wakes people up"),
    ("Dramatic zoom", "A long push in on a face"),
    ("Shake", "An earthquake"),
    ("Bounce", "Lands with a bounce"),
    ("Pulse", "Thumps like a heartbeat"),
    ("Sway", "Rocks gently side to side"),
    ("Drift left", "Glides across a photo"),
    ("Drift right", "Glides across a photo"),
    ("Spin in", "Twirls into place"),
];

/// The movement `name` at `t` seconds into `len`.
pub fn motion(name: &str, t: f32, len: f32) -> Pose {
    let p = if len > 0.0 { (t / len).clamp(0.0, 1.0) } else { 0.0 };
    let zoom = |zoom: f32| Pose { zoom, ..Pose::STILL };
    match name {
        "Slow zoom in" => zoom(1.0 + 0.14 * p),
        "Slow zoom out" => zoom(1.14 - 0.14 * p),
        "Punch in" => zoom(1.0 + 0.18 * smooth(t / 0.12)),
        "Dramatic zoom" => zoom(1.0 + 0.55 * smooth(p)),
        "Shake" => {
            let n = (t * 24.0) as u32;
            let fade = (1.0 - p * 0.5).max(0.0);
            let r = |k| (hash(n, k, 7) - 0.5) * 2.0 * fade;
            Pose { zoom: 1.08, x: r(1) * 0.028, y: r(2) * 0.02, angle: r(3) * 0.02 }
        }
        "Bounce" => zoom(1.0 + 0.28 * (-7.0 * t).exp() * (t * 17.0).cos()),
        "Pulse" => zoom(1.0 + 0.09 * (-6.0 * (t % 0.5)).exp()),
        "Sway" => Pose { zoom: 1.1, x: 0.02 * (t * 2.2).sin(), y: 0.0, angle: 0.03 * (t * 2.2).sin() },
        "Drift left" => Pose { zoom: 1.16, x: 0.07 - 0.14 * p, ..Pose::STILL },
        "Drift right" => Pose { zoom: 1.16, x: 0.14 * p - 0.07, ..Pose::STILL },
        "Spin in" => {
            let k = 1.0 - smooth(t / 0.5);
            Pose { zoom: 1.0 + 0.8 * k, x: 0.0, y: 0.0, angle: -2.4 * k }
        }
        _ => Pose::STILL,
    }
}

/// Smoothly read a picture between pixels. Edges repeat.
#[inline]
pub fn sample(f: &Frame, x: f32, y: f32) -> [f32; 4] {
    let x = x.clamp(0.0, (f.w - 1) as f32);
    let y = y.clamp(0.0, (f.h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(f.w - 1), (y0 + 1).min(f.h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let (a, b) = ((y0 * f.w + x0) * 4, (y0 * f.w + x1) * 4);
    let (c, d) = ((y1 * f.w + x0) * 4, (y1 * f.w + x1) * 4);
    std::array::from_fn(|i| {
        let top = f32::from(f.data[a + i]) * (1.0 - fx) + f32::from(f.data[b + i]) * fx;
        let low = f32::from(f.data[c + i]) * (1.0 - fx) + f32::from(f.data[d + i]) * fx;
        top * (1.0 - fy) + low * fy
    })
}

/// Fill every pixel of a new picture from `f(x, y)`, on all cores.
pub fn paint(w: usize, h: usize, f: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Frame {
    let mut out = Frame::new(w, h);
    out.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let c = f(x, y);
            for i in 0..3 {
                px[i] = (c[i] + 0.5) as u8; // `as` clamps
            }
            px[3] = 255;
        }
    });
    out
}

/// Change every pixel in place.
pub fn each(f: &mut Frame, op: impl Fn(usize, usize, [f32; 3]) -> [f32; 3] + Sync) {
    let w = f.w;
    f.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
        for (x, px) in row.chunks_exact_mut(4).enumerate() {
            let c = op(x, y, [f32::from(px[0]), f32::from(px[1]), f32::from(px[2])]);
            for i in 0..3 {
                px[i] = (c[i] + 0.5) as u8;
            }
        }
    });
}

pub fn shrink(f: &Frame, w: usize, h: usize) -> Frame {
    let (kx, ky) = (f.w as f32 / w as f32, f.h as f32 / h as f32);
    paint(w, h, |x, y| {
        // Average a few points so small copies don't shimmer.
        let mut sum = [0.0; 3];
        for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
            let c = sample(f, (x as f32 + dx) * kx - 0.5, (y as f32 + dy) * ky - 0.5);
            for i in 0..3 { sum[i] += c[i] * 0.25; }
        }
        sum
    })
}

/// A cheap wide blur: shrink, soften, stretch back.
pub fn blur(f: &Frame, strength: f32) -> Frame {
    let k = (1.0 + strength).max(1.0);
    let (w, h) = (((f.w as f32 / k) as usize).max(4), ((f.h as f32 / k) as usize).max(4));
    let mut small = shrink(f, w, h);
    for _ in 0..2 {
        let src = small.clone();
        small = paint(w, h, |x, y| {
            let mut sum = [0.0; 3];
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let weight = [0.25, 0.5, 0.25][(dx + 1) as usize] * [0.25, 0.5, 0.25][(dy + 1) as usize];
                    let c = src.at(
                        (x as i32 + dx).clamp(0, w as i32 - 1) as usize,
                        (y as i32 + dy).clamp(0, h as i32 - 1) as usize,
                    );
                    for i in 0..3 { sum[i] += f32::from(c[i]) * weight; }
                }
            }
            sum
        });
    }
    let (kx, ky) = (w as f32 / f.w as f32, h as f32 / f.h as f32);
    paint(f.w, f.h, |x, y| {
        let c = sample(&small, (x as f32 + 0.5) * kx - 0.5, (y as f32 + 0.5) * ky - 0.5);
        [c[0], c[1], c[2]]
    })
}

/// Put a source picture in the frame.
fn place(src: &Frame, w: usize, h: usize, fit: Fit, pose: Pose) -> Frame {
    if pose == Pose::STILL && src.w == w && src.h == h {
        return src.clone();
    }
    let back = match fit {
        Fit::Blur if src.w < w || src.h < h => {
            let k = (w as f32 / src.w as f32).max(h as f32 / src.h as f32);
            let cover = paint(w / 8, h / 8, |x, y| {
                let sx = (x as f32 * 8.0 - w as f32 / 2.0) / k + src.w as f32 / 2.0;
                let sy = (y as f32 * 8.0 - h as f32 / 2.0) / k + src.h as f32 / 2.0;
                let c = sample(src, sx, sy);
                [c[0] * 0.6, c[1] * 0.6, c[2] * 0.6]
            });
            Some(blur(&cover, 5.0))
        }
        _ => None,
    };
    let (sin, cos) = (-pose.angle).sin_cos();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (sx, sy) = (src.w as f32 / 2.0, src.h as f32 / 2.0);
    let inv = 1.0 / pose.zoom;
    let fill = fit == Fit::Fill;
    paint(w, h, |x, y| {
        let dx = x as f32 + 0.5 - cx - pose.x * w as f32;
        let dy = y as f32 + 0.5 - cy - pose.y * h as f32;
        let u = (dx * cos - dy * sin) * inv + sx - 0.5;
        let v = (dx * sin + dy * cos) * inv + sy - 0.5;
        if !fill && (u < -0.5 || v < -0.5 || u > src.w as f32 - 0.5 || v > src.h as f32 - 0.5) {
            return match &back {
                Some(b) => {
                    let c = sample(b, x as f32 / 8.0, y as f32 / 8.0);
                    [c[0], c[1], c[2]]
                }
                None => [0.0; 3],
            };
        }
        let c = sample(src, u, v);
        [c[0], c[1], c[2]]
    })
}

/// Put only the people of a source picture over `back`. How much of each point is a person is in
/// the fourth value.
fn place_over(src: &Frame, back: &Frame, pose: Pose) -> Frame {
    let (w, h) = (back.w, back.h);
    let (sin, cos) = (-pose.angle).sin_cos();
    let inv = 1.0 / pose.zoom;
    paint(w, h, |x, y| {
        let b = back.at(x, y);
        let b = [b[0], b[1], b[2]].map(f32::from);
        let dx = x as f32 + 0.5 - w as f32 / 2.0 - pose.x * w as f32;
        let dy = y as f32 + 0.5 - h as f32 / 2.0 - pose.y * h as f32;
        let u = (dx * cos - dy * sin) * inv + src.w as f32 / 2.0 - 0.5;
        let v = (dx * sin + dy * cos) * inv + src.h as f32 / 2.0 - 0.5;
        // One point of slack: sizes are rounded to even numbers.
        if u < -1.5 || v < -1.5 || u > src.w as f32 + 0.5 || v > src.h as f32 + 0.5 { return b; }
        let c = sample(src, u, v);
        let a = c[3] / 255.0;
        std::array::from_fn(|i| b[i] + (c[i] - b[i]) * a)
    })
}

/// The place without the people, out of focus. They are left out of the softening, or their colours
/// would glow around them.
fn soft_place(src: &Frame, w: usize, h: usize, pose: Pose) -> Frame {
    // A quarter of the size is plenty for something blurred.
    let (sw, sh) = ((w / 4).max(8), (h / 4).max(8));
    let (mut seen, mut much) = (src.clone(), src.clone());
    for ((s, m), px) in seen.data.chunks_exact_mut(4).zip(much.data.chunks_exact_mut(4)).zip(src.data.chunks_exact(4)) {
        let keep = (1.0 - f32::from(px[3]) / 64.0).max(0.0);
        for i in 0..3 { s[i] = (f32::from(px[i]) * keep) as u8; m[i] = (255.0 * keep) as u8; }
        s[3] = 255;
        m[3] = 255;
    }
    let little = |f: &Frame| shrink(f, (src.w * sw / w).max(4), (src.h * sh / h).max(4));
    let (seen, much) = (little(&seen), little(&much));
    // Full of picture to the edges, whatever shape the clip is.
    let k = (sw as f32 / seen.w as f32).max(sh as f32 / seen.h as f32).max(1.0);
    let pose = Pose { zoom: pose.zoom * k, ..pose };
    let soft = |f: &Frame| blur(&place(f, sw, sh, Fit::Fill, pose), sh.max(sw) as f32 / 55.0);
    let (seen, much) = (soft(&seen), soft(&much));
    let (kx, ky) = (sw as f32 / w as f32, sh as f32 / h as f32);
    paint(w, h, |x, y| {
        let (u, v) = ((x as f32 + 0.5) * kx - 0.5, (y as f32 + 0.5) * ky - 0.5);
        let (s, m) = (sample(&seen, u, v), sample(&much, u, v)[0].max(4.0) / 255.0);
        [s[0] / m, s[1] / m, s[2] / m].map(|v| v.min(255.0))
    })
}

/// Pull the edge in a little, so a rim of the old background doesn't show.
fn firm(v: u8) -> u8 { (smooth((f32::from(v) / 255.0 - 0.12) / 0.8) * 255.0 + 0.5) as u8 }

/// Keys for a clip's extra pictures, beside its own.
const PEOPLE: u64 = 1 << 62;
const BEHIND: u64 = 1 << 61;

/// Draws frames at one size, keeping decoders and lettering ready between them.
pub struct Renderer {
    pub w: usize,
    pub h: usize,
    readers: Readers,
    text: text::Letters,
}

impl Renderer {
    pub fn new(w: usize, h: usize) -> Renderer {
        Renderer { w, h, readers: Readers::default(), text: text::Letters::default() }
    }

    /// For a preview whose long side is `long` pixels.
    pub fn preview_size(shape: crate::project::Shape, long: f64) -> (usize, usize) {
        let (w, h) = shape.size();
        let k = long / f64::from(w.max(h));
        (((f64::from(w) * k / 2.0).round() * 2.0) as usize, ((f64::from(h) * k / 2.0).round() * 2.0) as usize)
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if (w, h) != (self.w, self.h) {
            *self = Renderer::new(w, h);
        }
    }
    pub fn forget_files(&mut self) {
        self.readers.clear();
    }

    /// One clip, `into` seconds after it starts, with its own look, movement and effect.
    fn clip(&mut self, c: &Clip, into: f64, extra: Pose) -> Frame {
        let source = Source::of_clip(c, self.w, self.h);
        let src = match c.flowing() {
            Some(s) => {
                let made = Source { path: s.path.clone(), hdr: false, speed: 1.0, ..source.clone() };
                let end = (s.to - s.from) / s.speed - FRAME;
                self.readers.get(c.id, &made, ((c.from - s.from) / s.speed + into).clamp(0.0, end.max(0.0)))
            }
            None => self.readers.get(c.id, &source, c.from + into * c.speed),
        };
        let pose = motion(&c.motion, into as f32, c.len() as f32).then(extra);
        let mut f = match &c.cut {
            Some(m) if m.ready() => {
                let mut src = src;
                self.people(c.id, m, &source, c.from + into * c.speed, &mut src);
                let back = match &c.behind {
                    Behind::Blur => soft_place(&src, self.w, self.h, pose),
                    Behind::Colour(c) => Frame::filled(self.w, self.h, [c[0], c[1], c[2], 255]),
                    Behind::Photo { path, width, height } => {
                        let photo = Clip { path: path.clone(), media: Media::Photo, width: *width, height: *height, ..Default::default() };
                        let pic = self.readers.get(c.id | BEHIND, &Source::of_clip(&photo, self.w, self.h), 0.0);
                        place(&pic, self.w, self.h, Fit::Fill, Pose::STILL)
                    }
                };
                place_over(&src, &back, pose)
            }
            _ => place(&src, self.w, self.h, c.fit, pose),
        };
        color::Grade::of_clip(c).apply(&mut f);
        fx::apply(&c.fx, &mut f, into as f32, c.len() as f32);
        f
    }

    /// Write how much of each point is a person into a picture's fourth value.
    fn people(&mut self, id: u64, m: &Mask, of: &Source, t: f64, pic: &mut Frame) {
        let photo = of.media == Media::Photo;
        // Half a frame in, so rounding can't pick the neighbour.
        let source = Source { path: m.path.clone(), hdr: false, ..of.clone() };
        let mask = self.readers.get(id | PEOPLE, &source, if photo { 0.0 } else { (t - m.from).clamp(0.0, (m.to - m.from).max(0.0)) });
        for (p, m) in pic.data.chunks_exact_mut(4).zip(mask.data.chunks_exact(4)) { p[3] = firm(m[0]); }
    }

    /// Where words and pictures landed in the last frame, for picking them up with the mouse.
    pub fn boxes(&self) -> &[(u64, [f32; 4])] {
        &self.text.boxes
    }

    pub fn frame(&mut self, p: &Project, t: f64) -> Frame {
        self.text.boxes.clear();
        let Some((i, into)) = p.clip_at(t) else {
            return Frame::filled(self.w, self.h, [0, 0, 0, 255]);
        };
        let now = |start: f64, len: f64| t >= start - 1e-6 && t < start + len - 1e-6;
        let live: Vec<_> = p.moments.iter().filter(|m| now(m.start, m.len)).cloned().collect();
        let extra = live.iter().fold(Pose::STILL, |a, m| a.then(motion(&m.motion, (t - m.start) as f32, m.len as f32)));

        let c = &p.clips[i];
        let mut f = self.clip(c, into, extra);
        // The clip before keeps playing underneath while this one arrives.
        let arrive = c.transition_len.min(c.len());
        if i > 0 && !c.transition.is_empty() && into < arrive {
            let before = p.clips[i - 1].clone();
            let room = if before.media == Media::Photo {
                f64::MAX
            } else {
                (before.source_len - before.to) / before.speed
            };
            let from = self.clip(&before, before.len() - FRAME + into.min(room.max(0.0)), extra);
            f = transition::blend(&c.transition, &from, &f, ((into + FRAME * 0.5) / arrive) as f32);
        }
        for m in &live {
            if !m.look.is_empty() {
                color::Grade::look(&m.look).apply(&mut f);
            }
            fx::apply(&m.fx, &mut f, (t - m.start) as f32, m.len as f32);
        }
        for o in p.overlays.iter().filter(|o| now(o.start, o.len)) {
            self.overlay(o, t - o.start, &mut f);
        }
        for w in p.words.iter().filter(|w| now(w.start, w.len)) {
            self.text.draw(&mut f, w, (t - w.start) as f32);
        }
        f
    }

    fn overlay(&mut self, o: &Overlay, into: f64, f: &mut Frame) {
        let source = Source::of_overlay(o, self.w);
        let t = if o.source_len > 0.0 { into % o.source_len } else { into };
        let mut pic = self.readers.get(o.id, &source, t);
        let cut = o.cut.as_ref().filter(|m| m.ready());
        if let Some(m) = cut { self.people(o.id, m, &source, t, &mut pic); }
        let pop = smooth((into / 0.18) as f32).min(smooth(((o.len - into) / 0.15) as f32)).max(0.0);
        let k = (0.7 + 0.3 * pop).max(0.05);
        let (pw, ph) = (pic.w as f32 * k, pic.h as f32 * k);
        let (left, top) = (o.x * f.w as f32 - pw / 2.0, o.y * f.h as f32 - ph / 2.0);
        self.text.boxes.push((o.id, [left / f.w as f32, top / f.h as f32, pw / f.w as f32, ph / f.h as f32]));
        let corner = if o.round { pw.min(ph) / 2.0 } else if o.green || cut.is_some() { 0.0 } else { pw.min(ph) * 0.05 };
        let w = f.w;
        f.data.par_chunks_exact_mut(w * 4).enumerate().for_each(|(y, row)| {
            let v = y as f32 + 0.5 - top;
            if v < 0.0 || v >= ph { return; }
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let u = x as f32 + 0.5 - left;
                if u < 0.0 || u >= pw { continue; }
                // Rounded rectangle, softened over one pixel.
                let (qx, qy) = ((u - pw / 2.0).abs(), (v - ph / 2.0).abs());
                let edge = if o.round {
                    qx.hypot(qy) - corner
                } else {
                    (qx - pw / 2.0 + corner).max(0.0).hypot((qy - ph / 2.0 + corner).max(0.0)) - corner
                };
                let c = sample(&pic, u / k - 0.5, v / k - 0.5);
                let mut a = (0.5 - edge).clamp(0.0, 1.0) * (c[3] / 255.0) * pop;
                let mut rgb = [c[0], c[1], c[2]];
                if o.green {
                    let spill = rgb[1] - rgb[0].max(rgb[2]);
                    a *= 1.0 - smooth((spill - 18.0) / 50.0);
                    rgb[1] -= spill.max(0.0);
                }
                for i in 0..3 {
                    px[i] = (f32::from(px[i]) * (1.0 - a) + rgb[i] * a + 0.5) as u8;
                }
            }
        });
    }
}
