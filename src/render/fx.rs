//! Picture effects. Each takes a finished frame and changes it; `t` is seconds since it began.

use super::{blur, each, hash, paint, sample, shrink, smooth};
use crate::media::Frame;

pub const FX: &[(&str, &str)] = &[
    ("", "None"),
    ("Dreamy glow", "Soft light around bright parts"),
    ("Blur", "Out of focus"),
    ("Dark edges", "Draws the eye to the middle"),
    ("Film grain", "A little movie texture"),
    ("Old film", "Scratches, dust and flicker"),
    ("VHS tape", "An old home video"),
    ("Old TV", "Lines and a curved screen"),
    ("Glitch", "Broken digital picture"),
    ("Colour split", "Red and blue drift apart"),
    ("Mirror", "The left side, reflected"),
    ("Upside-down mirror", "Like water below"),
    ("Kaleidoscope", "Repeating triangles"),
    ("Four screens", "The same picture four times"),
    ("Blocks", "Chunky pixels"),
    ("Cartoon", "Flat colours with dark lines"),
    ("Pencil", "A sketch on paper"),
    ("Neon lines", "Glowing outlines on black"),
    ("Heat camera", "Purple for cold, yellow for hot"),
    ("Inside out", "Colours reversed"),
    ("Two colours", "A bold poster"),
    ("Wavy", "Underwater wobble"),
    ("Fisheye", "A bulging lens"),
    ("Light leak", "Warm light drifting across"),
    ("Sparkles", "Twinkling stars"),
    ("Snow", "Falling snow"),
    ("Confetti", "Party time"),
    ("Tricolour confetti", "Saffron, white and green"),
    ("Movie bars", "Black bars, top and bottom"),
    ("Flash", "One bright flash"),
    ("Strobe", "Flashing. Take care: can affect some viewers"),
    ("Red alert", "Pulsing red"),
    ("Spotlight", "Everything dark but the middle"),
];

fn luma(c: [f32; 3]) -> f32 {
    c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722
}

/// How strongly brightness changes around a pixel: outlines.
fn outline(f: &Frame, x: usize, y: usize, step: i32) -> f32 {
    let l = |dx: i32, dy: i32| {
        let c = f.at(
            (x as i32 + dx * step).clamp(0, f.w as i32 - 1) as usize,
            (y as i32 + dy * step).clamp(0, f.h as i32 - 1) as usize,
        );
        luma([f32::from(c[0]), f32::from(c[1]), f32::from(c[2])])
    };
    let gx = l(1, -1) + 2.0 * l(1, 0) + l(1, 1) - l(-1, -1) - 2.0 * l(-1, 0) - l(-1, 1);
    let gy = l(-1, 1) + 2.0 * l(0, 1) + l(1, 1) - l(-1, -1) - 2.0 * l(0, -1) - l(1, -1);
    gx.hypot(gy) / 4.0
}

/// Soft dots added on top, limited to the rows they touch.
struct Dot { x: f32, y: f32, r: f32, color: [f32; 3], a: f32, star: bool }

fn dots(f: &mut Frame, list: &[Dot]) {
    each(f, |x, y, mut c| {
        for d in list {
            let (dx, dy) = ((x as f32 - d.x).abs(), (y as f32 - d.y).abs());
            if dx > d.r || dy > d.r { continue; }
            let k = if d.star {
                let (u, v) = (dx / d.r, dy / d.r);
                (1.0 - (u.sqrt() + v.sqrt())).max(0.0).sqrt()
            } else {
                smooth((1.0 - dx.hypot(dy) / d.r) * 2.0)
            } * d.a;
            for i in 0..3 { c[i] += (d.color[i] - c[i]) * k; }
        }
        c
    });
}

/// Pieces of paper that fall, sway and tumble. Near ones are large, quick and a little out of focus.
fn paper(f: &mut Frame, t: f32, len: f32, colours: &[[f32; 3]]) {
    let (w, h) = (f.w as f32, f.h as f32);
    let long = w.max(h);
    struct Bit { x: f32, y: f32, sin: f32, cos: f32, a: f32, b: f32, soft: f32, reach: f32, color: [f32; 3], round: bool, alpha: f32 }
    let bits: Vec<Bit> = (0..130u32).map(|k| {
        let near = hash(k, 1, 5).powi(2);
        let y = hash(k, 3, 5) * -1.15 + t * (0.30 + 0.26 * near + 0.12 * hash(k, 4, 5));
        // A long shower keeps falling; a short one falls once.
        let y = if len > 3.0 { y.rem_euclid(1.16) - 0.08 } else { y };
        let phase = k as f32 * 1.7;
        let x = hash(k, 2, 5) * 1.1 - 0.05 + (0.012 + 0.02 * near) * (t * (1.6 + hash(k, 5, 5)) + phase).sin();
        let size = long / 155.0 * (0.75 + 1.15 * near);
        // Tumbling shows as one side growing thin, and the light on it changing.
        let flip = (t * (3.5 + 4.0 * hash(k, 6, 5)) + phase).sin();
        let spin = phase + t * (hash(k, 7, 5) - 0.5) * 5.0;
        let light = 0.72 + 0.28 * flip.abs() + if flip > 0.93 { 0.12 } else { 0.0 };
        let (a, b) = (size * (1.0 + 0.5 * hash(k, 8, 5)), size * 0.75 * flip.abs().max(0.1));
        let soft = 0.6 + near * near * long / 700.0;
        Bit { x: x * w, y: y * h, sin: spin.sin(), cos: spin.cos(), a, b, soft, reach: a.hypot(b) + soft, color: colours[k as usize % colours.len()].map(|c| (c * light).min(255.0)), round: k % 5 == 0, alpha: 0.95 - 0.2 * near }
    }).collect();
    let row = f.w * 4;
    use rayon::prelude::*;
    f.data.par_chunks_exact_mut(row).enumerate().for_each(|(y, line)| {
        let py = y as f32 + 0.5;
        for b in bits.iter().filter(|b| (py - b.y).abs() < b.reach) {
            let (x0, x1) = (((b.x - b.reach).max(0.0)) as usize, ((b.x + b.reach).ceil().clamp(0.0, w)) as usize);
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - b.x, py - b.y);
                let (u, v) = ((dx * b.cos + dy * b.sin).abs(), (dy * b.cos - dx * b.sin).abs());
                let out = if b.round { ((u / b.a).hypot(v / b.b) - 1.0) * b.b } else { (u - b.a).max(v - b.b) };
                let k = (0.5 - out / b.soft).clamp(0.0, 1.0) * b.alpha;
                if k <= 0.0 { continue; }
                for i in 0..3 { let p = &mut line[x * 4 + i]; *p = (f32::from(*p) + (b.color[i] - f32::from(*p)) * k + 0.5) as u8; }
            }
        }
    });
}

/// Move pixels: `from` gives the place each one is read at.
fn warp(f: &mut Frame, from: impl Fn(f32, f32) -> (f32, f32) + Sync) {
    let src = f.clone();
    *f = paint(f.w, f.h, |x, y| {
        let (u, v) = from(x as f32, y as f32);
        let c = sample(&src, u, v);
        [c[0], c[1], c[2]]
    });
}

pub fn apply(name: &str, f: &mut Frame, t: f32, len: f32) {
    let (w, h) = (f.w as f32, f.h as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let long = w.max(h);
    let n = (t * 30.0) as u32;
    // Distance from the middle: 0 there, 1 in the corners.
    let far = move |x: usize, y: usize| ((x as f32 - cx) / cx).hypot((y as f32 - cy) / cy) / std::f32::consts::SQRT_2;
    match name {
        "Dreamy glow" => {
            let b = blur(f, long / 90.0);
            each(f, |x, y, c| {
                let g = b.at(x, y);
                std::array::from_fn(|i| {
                    let g = f32::from(g[i]) * 0.62;
                    255.0 - (255.0 - c[i]) * (255.0 - g) / 255.0
                })
            });
        }
        "Blur" => *f = blur(f, long / 60.0),
        "Dark edges" => each(f, |x, y, c| c.map(|c| c * (1.0 - 0.75 * smooth((far(x, y) - 0.35) / 0.65)))),
        "Film grain" => each(f, |x, y, c| {
            let g = (hash(x as u32, y as u32, n) - 0.5) * 44.0;
            c.map(|c| c + g)
        }),
        "Old film" => {
            let flick = 0.88 + 0.16 * hash(n / 2, 3, 1);
            let lines: Vec<f32> = (0..3).filter(|k| hash(n / 4, *k, 2) > 0.45).map(|k| hash(n / 4, k, 3) * w).collect();
            each(f, |x, y, c| {
                let l = luma(c) * flick * (1.0 - 0.6 * smooth((far(x, y) - 0.4) / 0.6)) + (hash(x as u32, y as u32, n) - 0.5) * 38.0;
                let l = if lines.iter().any(|q| (x as f32 - q).abs() < long / 1400.0 + 0.5) { l + 70.0 } else { l };
                [l * 1.07 + 8.0, l * 0.98 + 4.0, l * 0.8]
            });
            let specks: Vec<Dot> = (0..5)
                .map(|k| Dot { x: hash(n / 2, k, 5) * w, y: hash(n / 2, k, 6) * h, r: long / 260.0 * (0.5 + hash(n, k, 7)), color: [15.0; 3], a: 0.8, star: false })
                .collect();
            dots(f, &specks);
        }
        "VHS tape" => {
            let src = f.clone();
            let band = (t * 0.35).fract() * 1.3 * h;
            let split = long / 260.0;
            *f = paint(f.w, f.h, |x, y| {
                let (fx, fy) = (x as f32, y as f32);
                let near = 1.0 - ((fy - band).abs() / (h * 0.03)).min(1.0);
                let jit = (hash((fy / h * 260.0) as u32, n, 1) - 0.5) * (long / 420.0 + near * long / 28.0);
                let r = sample(&src, fx + jit + split, fy)[0];
                let g = sample(&src, fx + jit, fy)[1];
                let b = sample(&src, fx + jit - split, fy)[2];
                let l = luma([r, g, b]);
                let line = if (fy / h * 480.0) as u32 % 2 == 0 { 0.93 } else { 1.0 };
                let noise = (hash(x as u32, y as u32, n) - 0.5) * (22.0 + near * 120.0);
                [r, g, b].map(|c| (l + (c - l) * 1.15) * line + noise + 6.0)
            });
        }
        "Old TV" => {
            warp(f, |x, y| {
                let (u, v) = ((x - cx) / cx, (y - cy) / cy);
                (cx + u * (1.0 + 0.09 * v * v) * cx, cy + v * (1.0 + 0.09 * u * u) * cy)
            });
            let roll = (t * 0.25).fract() * h;
            each(f, |x, y, c| {
                let (u, v) = ((x as f32 - cx) / cx, (y as f32 - cy) / cy);
                let out = (u * (1.0 + 0.09 * v * v)).abs().max((v * (1.0 + 0.09 * u * u)).abs());
                if out > 1.0 { return [0.0; 3]; }
                let line = 0.78 + 0.22 * (y as f32 / h * 300.0f32.min(h / 3.0) * std::f32::consts::TAU).cos();
                let bar = 1.0 + 0.12 * (1.0 - ((y as f32 - roll).abs() / (h * 0.1)).min(1.0));
                c.map(|c| c * line * bar * 1.12)
            });
        }
        "Glitch" => {
            let burst = hash(n / 5, 1, 9) > 0.35;
            if burst {
                let src = f.clone();
                let split = long / 70.0 * (0.4 + hash(n / 2, 2, 9));
                *f = paint(f.w, f.h, |x, y| {
                    let block = (y as f32 / h * 22.0) as u32;
                    let shift = if hash(block, n / 2, 4) > 0.72 { (hash(block, n / 2, 5) - 0.5) * w * 0.28 } else { 0.0 };
                    let fx = x as f32 + shift;
                    [
                        sample(&src, fx + split, y as f32)[0],
                        sample(&src, fx, y as f32)[1],
                        sample(&src, fx - split, y as f32)[2],
                    ]
                });
            }
        }
        "Colour split" => {
            let src = f.clone();
            let s = long / 85.0 * (1.0 + 0.4 * (t * 5.0).sin());
            *f = paint(f.w, f.h, |x, y| {
                let (x, y) = (x as f32, y as f32);
                [sample(&src, x + s, y)[0], sample(&src, x, y)[1], sample(&src, x - s, y)[2]]
            });
        }
        "Mirror" => warp(f, |x, y| (if x < cx { x } else { w - 1.0 - x }, y)),
        "Upside-down mirror" => warp(f, |x, y| {
            if y < cy { (x, y) } else {
                (x + (y * 0.12 * 900.0 / h + t * 4.0).sin() * (y - cy) / h * long / 60.0, h - 1.0 - y)
            }
        }),
        "Kaleidoscope" => warp(f, |x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let seg = std::f32::consts::TAU / 6.0;
            let a = (dy.atan2(dx) + t * 0.3).rem_euclid(seg);
            let a = if a > seg / 2.0 { seg - a } else { a };
            let r = dx.hypot(dy) * 0.8;
            (cx + r * (a - 0.5).cos() * w.min(h) / long, cy + r * (a - 0.5).sin())
        }),
        "Four screens" => warp(f, |x, y| ((x * 2.0) % w, (y * 2.0) % h)),
        "Blocks" => {
            let s = (long / 60.0).max(2.0);
            warp(f, |x, y| (((x / s).floor() + 0.5) * s, ((y / s).floor() + 0.5) * s));
        }
        "Cartoon" => {
            let src = blur(f, long / 900.0);
            let step = (long / 960.0).round().max(1.0) as i32;
            each(f, |x, y, _| {
                let c = src.at(x, y);
                let c = [f32::from(c[0]), f32::from(c[1]), f32::from(c[2])];
                let l = luma(c).max(1.0);
                let flat = ((l / 255.0 * 6.0).round() / 6.0 * 255.0) / l;
                let ink = 1.0 - smooth((outline(&src, x, y, step) - 14.0) / 22.0);
                c.map(|c| (l + (c - l) * 1.5) * flat * ink)
            });
        }
        "Pencil" => {
            let src = blur(f, long / 1200.0);
            let step = (long / 1100.0).round().max(1.0) as i32;
            each(f, |x, y, c| {
                let paper = 246.0 + (hash(x as u32, y as u32, n / 6) - 0.5) * 16.0;
                let ink = smooth((outline(&src, x, y, step) - 3.0) / 26.0);
                let hatch = if luma(c) < 90.0 && (x + y) % 6 < 2 { 0.28 } else { 0.0 };
                let v = paper * (1.0 - (ink + hatch).min(0.92));
                [v, v * 0.985, v * 0.95]
            });
        }
        "Neon lines" => {
            let src = f.clone();
            let step = (long / 700.0).round().max(1.0) as i32;
            let mut e = paint(f.w, f.h, |x, y| {
                let k = smooth((outline(&src, x, y, step) - 8.0) / 40.0) * 255.0;
                let a = (y as f32 / h * 3.0 + x as f32 / w * 2.0 + t).sin() * 0.5 + 0.5;
                [k * (0.35 + 0.65 * a), k * (0.9 - 0.7 * a), k]
            });
            let g = blur(&e, long / 220.0);
            each(&mut e, |x, y, c| {
                let g = g.at(x, y);
                std::array::from_fn(|i| c[i] + f32::from(g[i]) * 1.4 + 6.0)
            });
            *f = e;
        }
        "Heat camera" => each(f, |_, _, c| {
            const STOPS: [[f32; 3]; 5] = [[8.0, 4.0, 50.0], [120.0, 10.0, 140.0], [230.0, 50.0, 60.0], [255.0, 170.0, 20.0], [255.0, 255.0, 200.0]];
            let p = (luma(c) / 255.0).clamp(0.0, 1.0) * 3.999;
            let i = p as usize;
            std::array::from_fn(|k| STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * p.fract())
        }),
        "Inside out" => each(f, |_, _, c| c.map(|c| 255.0 - c)),
        "Two colours" => each(f, |_, _, c| {
            let l = smooth((luma(c) / 255.0 - 0.12) / 0.76);
            let (a, b) = ([48.0, 18.0, 110.0], [255.0, 196.0, 120.0]);
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * l)
        }),
        "Wavy" => warp(f, |x, y| {
            let s = long / 75.0;
            (x + (y / h * 14.0 + t * 3.0).sin() * s, y + (x / w * 10.0 + t * 2.4).cos() * s)
        }),
        "Fisheye" => warp(f, |x, y| {
            let (u, v) = ((x - cx) / cx, (y - cy) / cy);
            let r = (u * u + v * v) / 2.0;
            let k = 0.5 + 0.5 * r;
            (cx + u * k * cx, cy + v * k * cy)
        }),
        "Light leak" => {
            let a = t * 0.7;
            each(f, |x, y, c| {
                let (u, v) = (x as f32 / w, y as f32 / h);
                let glow = |px: f32, py: f32, r: f32| smooth(1.0 - (u - px).hypot((v - py) * h / w * 0.6) / r);
                let one = glow(0.05 + 0.25 * a.sin(), 0.2 + 0.2 * a.cos(), 0.75) * 190.0;
                let two = glow(1.0 - 0.2 * (a * 0.8).cos(), 0.8, 0.55) * 130.0;
                let add = [one + two, one * 0.42 + two * 0.2, one * 0.1 + two * 0.35];
                std::array::from_fn(|i| 255.0 - (255.0 - c[i]) * (255.0 - add[i].min(255.0)) / 255.0)
            });
        }
        "Sparkles" => {
            let list: Vec<Dot> = (0..26u32)
                .filter_map(|k| {
                    let life = t * 0.9 + hash(k, 1, 1) * 3.0;
                    let turn = life as u32;
                    let a = (life.fract() * std::f32::consts::PI).sin();
                    (a > 0.05).then(|| Dot {
                        x: hash(k, turn, 2) * w, y: hash(k, turn, 3) * h, r: long / 28.0 * a * (0.4 + hash(k, turn, 4)),
                        color: [255.0, 250.0, 215.0], a, star: true,
                    })
                })
                .collect();
            dots(f, &list);
        }
        "Snow" => {
            let list: Vec<Dot> = (0..70u32)
                .map(|k| {
                    let near = 0.35 + hash(k, 1, 1);
                    Dot {
                        x: (hash(k, 2, 1) + 0.03 * (t * 1.3 + k as f32).sin()).rem_euclid(1.0) * w,
                        y: (hash(k, 3, 1) + t * 0.16 * near).rem_euclid(1.04) * h - 0.02 * h,
                        r: long / 170.0 * near, color: [255.0; 3], a: 0.45 + 0.4 * near.min(1.0), star: false,
                    }
                })
                .collect();
            dots(f, &list);
        }
        "Confetti" => paper(f, t, len, &[[255.0, 84.0, 98.0], [255.0, 203.0, 62.0], [58.0, 196.0, 145.0], [70.0, 140.0, 255.0], [190.0, 100.0, 255.0]]),
        "Tricolour confetti" => paper(f, t, len, &[[255.0, 153.0, 51.0], [255.0, 255.0, 255.0], [30.0, 170.0, 60.0]]),
        "Movie bars" => {
            let bar = (h * if h > w { 0.13 } else { 0.11 } * smooth(t / 0.35)) as usize;
            let end = f.h - bar;
            each(f, |_, y, c| if y < bar || y >= end { [0.0; 3] } else { c });
        }
        "Flash" => {
            let k = (1.0 - t / 0.35).clamp(0.0, 1.0);
            each(f, |_, _, c| c.map(|c| c + (255.0 - c) * k));
        }
        // Three flashes a second at most, the accepted limit for photosensitive viewers.
        "Strobe" => if (t * 3.0).fract() < 0.25 {
            each(f, |_, _, c| c.map(|c| c + (255.0 - c) * 0.8));
        },
        "Red alert" => {
            let k = 0.28 + 0.24 * (t * 6.0).sin();
            each(f, |x, y, c| {
                let k = (k * (0.5 + far(x, y))).clamp(0.0, 1.0);
                [c[0] + (235.0 - c[0]) * k, c[1] * (1.0 - k), c[2] * (1.0 - k)]
            });
        }
        "Spotlight" => {
            let grow = smooth(t / 0.4);
            each(f, |x, y, c| {
                let d = (x as f32 - cx).hypot(y as f32 - h * 0.45) / w.min(h);
                let k = 1.0 - 0.9 * grow * smooth((d - 0.3) / 0.12);
                c.map(|c| c * k)
            });
        }
        _ => {}
    }
}

/// A small sample of every effect for the picker.
pub fn sample_of(name: &str, picture: &Frame, w: usize, h: usize) -> Frame {
    let plain = shrink(picture, w, h);
    // Effects that come and go are shown at a moment when they can be seen.
    let mut best = plain.clone();
    let mut most = 0;
    for t in [0.17, 0.5, 0.9, 1.4, 1.9] {
        let mut f = plain.clone();
        apply(name, &mut f, t, 4.0);
        let moved = f.data.iter().zip(&plain.data).filter(|(a, b)| a.abs_diff(**b) > 6).count();
        if moved > most * 3 / 2 { most = moved; best = f; }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Frame {
        paint(90, 160, |x, y| [x as f32 * 2.8, y as f32 * 1.6, if (x / 12 + y / 12) % 2 == 0 { 220.0 } else { 40.0 }])
    }

    #[test]
    fn every_effect_does_something_and_repeats_exactly() {
        let src = picture();
        for (name, _) in FX.iter().skip(1) {
            let at = |t: f32| {
                let mut f = src.clone();
                apply(name, &mut f, t, 4.0);
                f
            };
            assert_eq!((at(0.5).w, at(0.5).h), (90, 160));
            assert_eq!(at(0.5), at(0.5), "{name} must be repeatable, or export won't match the preview");
            let moved = (0..12).any(|i| at(i as f32 * 0.17) != src);
            assert!(moved, "{name} never changes the picture");
        }
    }

    #[test]
    fn an_unknown_effect_from_a_newer_version_is_ignored() {
        let mut f = picture();
        apply("From the future", &mut f, 0.0, 1.0);
        assert_eq!(f, picture());
    }
}
