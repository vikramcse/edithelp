//! Colour looks: each is one line of numbers, so adding another is one more line.

use super::each;
use crate::media::Frame;
use crate::project::Clip;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    /// -1 to 1 each; 0 leaves the picture alone.
    pub bright: f32,
    pub contrast: f32,
    pub colour: f32,
    pub warmth: f32,
    /// Lifts the blacks, like a faded print.
    pub fade: f32,
    /// Colour pushed into the dark and the bright parts.
    pub dark: [f32; 3],
    pub light: [f32; 3],
}

const NONE: Grade = Grade { bright: 0.0, contrast: 0.0, colour: 0.0, warmth: 0.0, fade: 0.0, dark: [0.0; 3], light: [0.0; 3] };

#[allow(clippy::too_many_arguments)]
const fn g(bright: f32, contrast: f32, colour: f32, warmth: f32, fade: f32, dark: [f32; 3], light: [f32; 3]) -> Grade {
    Grade { bright, contrast, colour, warmth, fade, dark, light }
}

const Z: [f32; 3] = [0.0; 3];

pub const LOOKS: &[(&str, Grade)] = &[
    ("", NONE),
    ("Bright", g(0.12, 0.08, 0.12, 0.02, 0.0, Z, Z)),
    ("Pop", g(0.03, 0.22, 0.38, 0.0, 0.0, Z, Z)),
    ("Warm", g(0.03, 0.05, 0.08, 0.28, 0.0, Z, [0.03, 0.01, -0.02])),
    ("Golden hour", g(0.04, 0.08, 0.15, 0.42, 0.04, [0.03, 0.0, -0.03], [0.08, 0.04, -0.06])),
    ("Cool", g(0.0, 0.08, 0.0, -0.28, 0.0, Z, [-0.02, 0.0, 0.03])),
    ("Cinema", g(-0.02, 0.18, 0.02, 0.02, 0.02, [-0.05, 0.01, 0.07], [0.07, 0.02, -0.05])),
    ("Film", g(0.02, 0.05, -0.12, 0.1, 0.09, [0.02, 0.01, 0.03], [0.03, 0.02, -0.02])),
    ("Faded", g(0.05, -0.12, -0.25, 0.04, 0.16, Z, Z)),
    ("Pastel", g(0.14, -0.14, -0.12, 0.05, 0.1, [0.02, 0.0, 0.04], [0.02, 0.0, 0.02])),
    ("Tasty", g(0.07, 0.12, 0.3, 0.2, 0.0, Z, [0.03, 0.01, -0.01])),
    ("Fresh", g(0.09, 0.1, 0.2, -0.08, 0.0, [0.0, 0.02, 0.01], [0.0, 0.02, 0.01])),
    ("Beach", g(0.1, 0.06, 0.18, 0.08, 0.03, [-0.02, 0.02, 0.05], [0.04, 0.02, -0.02])),
    ("Forest", g(-0.02, 0.1, 0.05, 0.05, 0.03, [-0.02, 0.03, 0.0], [0.02, 0.03, -0.03])),
    ("Night", g(-0.12, 0.2, -0.08, -0.22, 0.0, [-0.02, 0.0, 0.06], Z)),
    ("Neon", g(0.0, 0.25, 0.45, -0.05, 0.02, [0.05, -0.03, 0.1], [0.05, -0.02, 0.06])),
    ("Pink", g(0.07, 0.0, 0.05, 0.05, 0.05, [0.05, 0.0, 0.04], [0.06, -0.02, 0.03])),
    ("Vintage", g(0.0, 0.02, -0.3, 0.3, 0.1, [0.04, 0.02, -0.02], [0.05, 0.03, -0.05])),
    ("Retro 90s", g(0.03, 0.1, 0.1, 0.12, 0.08, [0.0, 0.02, 0.05], [0.06, 0.03, -0.04])),
    ("Moody", g(-0.1, 0.18, -0.28, -0.06, 0.05, [0.0, 0.01, 0.03], [0.02, 0.01, 0.0])),
    ("Dreamy", g(0.13, -0.08, -0.05, 0.08, 0.1, [0.03, 0.0, 0.05], [0.03, 0.01, 0.03])),
    ("Black and white", g(0.02, 0.15, -1.0, 0.0, 0.0, Z, Z)),
    ("Old photo", g(0.03, 0.05, -1.0, 0.0, 0.08, [0.06, 0.03, -0.02], [0.08, 0.05, -0.04])),
    ("Silver", g(0.06, 0.32, -1.0, 0.0, 0.0, Z, [0.0, 0.0, 0.02])),
    ("Sad", g(-0.09, 0.02, -0.65, -0.16, 0.05, [0.0, 0.0, 0.04], Z)),
    ("Angry", g(-0.04, 0.3, 0.0, 0.1, 0.0, [0.14, -0.04, -0.05], [0.1, -0.08, -0.1])),
];

impl Grade {
    pub fn look(name: &str) -> Grade {
        LOOKS.iter().find(|(n, _)| *n == name).map_or(NONE, |(_, g)| *g)
    }
    pub fn of_clip(c: &Clip) -> Grade {
        let mut g = Grade::look(&c.look);
        g.bright += c.bright * 0.35;
        g.contrast += c.contrast * 0.5;
        g.colour += c.colour * 0.8;
        g.warmth += c.warmth * 0.5;
        g
    }

    pub fn pixel(&self, c: [f32; 3]) -> [f32; 3] {
        let mut v = c.map(|c| c / 255.0);
        v[0] *= 1.0 + self.warmth * 0.28;
        v[2] *= 1.0 - self.warmth * 0.28;
        // Brightness as a curve, so whites don't clip and blacks stay black.
        let gamma = (-self.bright * 1.6).exp2();
        for v in &mut v {
            *v = v.clamp(0.0, 1.0).powf(gamma);
            *v = (*v - 0.5) * (1.0 + self.contrast) + 0.5;
        }
        let y = v[0] * 0.2126 + v[1] * 0.7152 + v[2] * 0.0722;
        let hi = y.clamp(0.0, 1.0);
        for i in 0..3 {
            v[i] = y + (v[i] - y) * (1.0 + self.colour).max(0.0);
            v[i] += self.dark[i] * (1.0 - hi) + self.light[i] * hi;
            v[i] = v[i] * (1.0 - self.fade) + self.fade;
        }
        v.map(|v| v.clamp(0.0, 1.0) * 255.0)
    }

    pub fn apply(&self, f: &mut Frame) {
        if *self == NONE {
            return;
        }
        // Work the maths out once on a grid of colours, then blend between grid points.
        const N: usize = 25;
        let k = (N - 1) as f32 / 255.0;
        let mut grid = Vec::with_capacity(N * N * N);
        for r in 0..N {
            for gr in 0..N {
                for b in 0..N {
                    grid.push(self.pixel([r as f32 / k, gr as f32 / k, b as f32 / k]));
                }
            }
        }
        each(f, |_, _, c| {
            let p = c.map(|c| c * k);
            let lo = p.map(|p| (p as usize).min(N - 2));
            let t: [f32; 3] = std::array::from_fn(|i| p[i] - lo[i] as f32);
            let at = |r: usize, g: usize, b: usize| &grid[((lo[0] + r) * N + lo[1] + g) * N + lo[2] + b];
            std::array::from_fn(|i| {
                let e = |r, g| at(r, g, 0)[i] * (1.0 - t[2]) + at(r, g, 1)[i] * t[2];
                let r0 = e(0, 0) * (1.0 - t[1]) + e(0, 1) * t[1];
                let r1 = e(1, 0) * (1.0 - t[1]) + e(1, 1) * t[1];
                r0 * (1.0 - t[0]) + r1 * t[0]
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_and_white_has_no_colour_and_plain_changes_nothing() {
        let src = Frame { w: 2, h: 1, data: vec![200, 40, 90, 255, 10, 220, 30, 255] };
        let mut f = src.clone();
        NONE.apply(&mut f);
        assert_eq!(f, src);
        Grade::look("Black and white").apply(&mut f);
        for p in f.data.chunks(4) {
            assert!(p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1, "{p:?}");
        }
    }

    #[test]
    fn every_look_changes_a_normal_picture() {
        for (name, g) in LOOKS.iter().skip(1) {
            let c = g.pixel([180.0, 120.0, 90.0]);
            let moved = (c[0] - 180.0).abs() + (c[1] - 120.0).abs() + (c[2] - 90.0).abs();
            assert!(moved > 6.0, "{name} does almost nothing: {c:?}");
        }
    }
}
