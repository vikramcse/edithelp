//! Ways for one clip to become the next. `p` runs from 0 (all of the first) to 1 (all of the second).

use super::{blur, hash, paint, sample, smooth};
use crate::media::Frame;

pub const TRANSITIONS: &[(&str, &str)] = &[
    ("", "Straight cut"),
    ("Fade", "One melts into the other"),
    ("Fade through black", "A pause between scenes"),
    ("White flash", "Like a camera"),
    ("Slide left", "Pushes the old clip out"),
    ("Slide right", "Pushes the old clip out"),
    ("Slide up", "Like scrolling"),
    ("Slide down", "Like pulling a blind"),
    ("Whip", "A fast blurred swing"),
    ("Zoom through", "Flies into the next clip"),
    ("Spin", "Twirls into the next clip"),
    ("Blur", "Out of focus, then back"),
    ("Circle", "Opens from the middle"),
    ("Heart", "Opens as a heart"),
    ("Wipe", "A soft edge sweeps across"),
    ("Clock", "Sweeps round like a clock"),
    ("Blinds", "Strips open together"),
    ("Blocks", "Breaks into squares"),
    ("Glitch", "A digital break"),
    ("Film burn", "Burns away in orange"),
];

pub fn blend(name: &str, a: &Frame, b: &Frame, p: f32) -> Frame {
    let p = p.clamp(0.0, 1.0);
    let (w, h) = (b.w as f32, b.h as f32);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let e = smooth(p);
    let get = |f: &Frame, x: f32, y: f32| { let c = sample(f, x, y); [c[0], c[1], c[2]] };
    let mix = |a: [f32; 3], b: [f32; 3], k: f32| -> [f32; 3] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0)) };
    // Show the second clip where `k` says so.
    let reveal = |k: &(dyn Fn(f32, f32) -> f32 + Sync)| {
        paint(b.w, b.h, |x, y| {
            let (x, y) = (x as f32, y as f32);
            mix(get(a, x, y), get(b, x, y), k(x, y))
        })
    };
    let slide = |dx: f32, dy: f32| {
        paint(b.w, b.h, |x, y| {
            let (u, v) = (x as f32 - dx * e * w, y as f32 - dy * e * h);
            if u >= 0.0 && u < w && v >= 0.0 && v < h { get(a, u, v) } else { get(b, u + dx * w, v + dy * h) }
        })
    };
    // Each half shows one clip, thrown about its own centre.
    let throw = |zoom: f32, angle: f32, f: &Frame| {
        let (s, c) = (-angle).sin_cos();
        paint(b.w, b.h, |x, y| {
            let (dx, dy) = ((x as f32 - cx) / zoom, (y as f32 - cy) / zoom);
            get(f, dx * c - dy * s + cx, dx * s + dy * c + cy)
        })
    };
    match name {
        "Fade" => reveal(&|_, _| p),
        "Fade through black" => {
            let (f, k) = if p < 0.5 { (a, 1.0 - p * 2.0) } else { (b, p * 2.0 - 1.0) };
            paint(b.w, b.h, |x, y| get(f, x as f32, y as f32).map(|c| c * k))
        }
        "White flash" => {
            let (f, k) = if p < 0.3 { (a, p / 0.3) } else { (b, (1.0 - p) / 0.7) };
            paint(b.w, b.h, |x, y| mix(get(f, x as f32, y as f32), [255.0; 3], k * k))
        }
        "Slide left" => slide(-1.0, 0.0),
        "Slide right" => slide(1.0, 0.0),
        "Slide up" => slide(0.0, -1.0),
        "Slide down" => slide(0.0, 1.0),
        "Whip" => {
            let q = if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (2.0 - 2.0 * p).powi(3) / 2.0 };
            let smear = (p * std::f32::consts::PI).sin() * w * 0.22;
            paint(b.w, b.h, |x, y| {
                let mut sum = [0.0; 3];
                for i in 0..9 {
                    let u = x as f32 + q * w + (i as f32 / 8.0 - 0.5) * smear;
                    let c = if u < w { get(a, u, y as f32) } else { get(b, u - w, y as f32) };
                    for k in 0..3 { sum[k] += c[k] / 9.0; }
                }
                sum
            })
        }
        "Zoom through" => {
            let one = throw(1.0 + e * 2.2, 0.0, a);
            let two = throw((0.45 + 0.55 * e).max(0.05), 0.0, b);
            let k = smooth((p - 0.3) / 0.4);
            paint(b.w, b.h, |x, y| mix(get(&one, x as f32, y as f32), get(&two, x as f32, y as f32), k))
        }
        "Spin" => {
            if p < 0.5 { throw(1.0 + p * 1.6, smooth(p) * 3.1, a) } else { throw(1.0 + (1.0 - p) * 1.6, (smooth(p) - 1.0) * 3.1, b) }
        }
        "Blur" => {
            let k = (p * std::f32::consts::PI).sin();
            let (x1, x2) = (blur(a, k * w / 22.0), blur(b, k * w / 22.0));
            paint(b.w, b.h, |x, y| mix(get(&x1, x as f32, y as f32), get(&x2, x as f32, y as f32), smooth((p - 0.25) / 0.5)))
        }
        "Circle" => {
            let r = e * cx.hypot(cy) * 1.05;
            reveal(&|x, y| (r - (x - cx).hypot(y - cy)) / (w * 0.01) + 0.5)
        }
        "Heart" => {
            let s = (e * 2.6 * w.max(h) / w.min(h)).max(1e-3) * w.min(h) / 2.0;
            reveal(&|x, y| {
                let (u, v) = ((x - cx) / s, -(y - cy * 0.96) / s);
                let k = u * u + v * v - 1.0;
                if p >= 1.0 || k * k * k - u * u * v * v * v < 0.0 { 1.0 } else { 0.0 }
            })
        }
        "Wipe" => reveal(&|x, _| (p * 1.2 - x / w) / 0.2),
        "Clock" => reveal(&|x, y| {
            let turn = ((x - cx).atan2(cy - y) / std::f32::consts::TAU).rem_euclid(1.0);
            (p * 1.01 - turn) / 0.004
        }),
        "Blinds" => reveal(&|_, y| (e * 1.05 - (y / h * 9.0).fract()) / 0.05),
        "Blocks" => {
            let s = w.max(h) / 16.0;
            reveal(&|x, y| (p * 1.15 - hash((x / s) as u32, (y / s) as u32, 5)) / 0.12)
        }
        "Glitch" => paint(b.w, b.h, |x, y| {
            let row = (y as f32 / h * 26.0) as u32;
            let n = (p * 12.0) as u32;
            let k = (p * std::f32::consts::PI).sin();
            let shift = (hash(row, n, 1) - 0.5) * w * 0.4 * k;
            let f = if hash(row, n, 2) < p { b } else { a };
            let s = w * 0.02 * k;
            [
                get(f, x as f32 + shift + s, y as f32)[0],
                get(f, x as f32 + shift, y as f32)[1],
                get(f, x as f32 + shift - s, y as f32)[2],
            ]
        }),
        "Film burn" => paint(b.w, b.h, |x, y| {
            let (fx, fy) = (x as f32, y as f32);
            let edge = fx / w * 0.7 + 0.12 * (fy / h * 9.0).sin() + 0.08 * (fy / h * 23.0 + p * 8.0).sin() + 0.1;
            let k = p * 1.3 - edge;
            let base = if k > 0.0 { get(b, fx, fy) } else { get(a, fx, fy) };
            let hot = (1.0 - (k.abs() / 0.17)).max(0.0) * (p * std::f32::consts::PI).sin().max(0.0).sqrt();
            mix(base, [255.0, 150.0 + 100.0 * hot, 40.0 + 170.0 * hot * hot], hot * 1.3)
        }),
        _ => b.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_transition_starts_on_the_first_clip_and_ends_on_the_second() {
        let (a, b) = (Frame::filled(64, 96, [200, 30, 30, 255]), Frame::filled(64, 96, [20, 60, 210, 255]));
        let off = |f: &Frame, to: &Frame| {
            f.data.iter().zip(&to.data).map(|(x, y)| f64::from(x.abs_diff(*y))).sum::<f64>() / f.data.len() as f64
        };
        for (name, _) in TRANSITIONS.iter().skip(1) {
            let (start, end) = (blend(name, &a, &b, 0.0), blend(name, &a, &b, 1.0));
            assert!(off(&start, &a) < 6.0, "{name} starts {} away from the first clip", off(&start, &a));
            assert!(off(&end, &b) < 6.0, "{name} ends {} away from the second clip", off(&end, &b));
            let mid = blend(name, &a, &b, 0.5);
            assert_eq!((mid.w, mid.h), (64, 96));
        }
    }
}
