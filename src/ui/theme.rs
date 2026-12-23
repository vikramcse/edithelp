//! Every colour in the app. Dark and quiet, like the big editors, so the video is the brightest
//! thing on screen.

use rune::Color;
use rune_kit::{Kit, PaletteSeed};

/// Main buttons and whatever is switched on.
pub const ACCENT: u32 = 0x2A_6FDB;
/// The same blue, light enough to read as text on a dark panel.
pub const ACCENT_INK: u32 = 0x7F_B2FF;
/// What is picked in the strip, and where things will land.
pub const PICKED: u32 = 0xFF_C53D;
pub const WHITE: u32 = 0xFF_FFFF;
pub const VIEWER: u32 = 0x12_1213;
pub const NOTE: u32 = 0x45_4549;
pub const BAD: u32 = 0xB3_2034;

// Blocks in the strip. White words must be easy to read on all of them.
pub const CLIP: u32 = 0x2F_69B0;
pub const WORDS: u32 = 0x7A_58B8;
pub const SOUND: u32 = 0x2C_7D4F;
pub const MUSIC: u32 = 0x1E_7678;
/// The light that says the microphone is on.
pub const REC: u32 = 0xF0_4438;
pub const VOICE: u32 = 0x5B_7626;
pub const MOMENT: u32 = 0x97_6410;
pub const OVERLAY: u32 = 0x4B_6484;

pub fn c(v: u32) -> Color { Color::srgb(v) }

pub fn kit() -> Kit {
    let mut k = Kit::from_palette(PaletteSeed { bg: c(0x25_2527), fg: c(0xEC_ECEE), accent: c(ACCENT) });
    let t = &mut k.c;
    t.page = c(0x1B_1B1D);
    t.layer_01 = c(0x25_2527);
    t.layer_02 = c(0x31_3134);
    t.layer_03 = c(0x3E_3E42);
    t.bg_icon_button_contrast = c(ACCENT);
    t.submit_highlight = c(0x3A_7DE6);
    t.submit_hover = c(0x24_62C4);
    t.submit_fg = c(WHITE);
    t.submit_icon = c(WHITE);
    t.bg_contrast = c(ACCENT);
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f32 {
        let l = |v: u32| {
            let f = |s: u32| { let x = ((v >> s) & 255) as f32 / 255.0; if x <= 0.040_45 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
            0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
        };
        let (a, b) = (l(a) + 0.05, l(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn everything_written_can_be_read() {
        for back in [ACCENT, CLIP, WORDS, SOUND, MUSIC, VOICE, MOMENT, OVERLAY, NOTE, BAD] {
            assert!(contrast(WHITE, back) >= 4.5, "white on {back:06x}: {}", contrast(WHITE, back));
        }
        for panel in [0x1B_1B1D, 0x25_2527, 0x31_3134] { assert!(contrast(ACCENT_INK, panel) >= 4.5, "{panel:06x}"); }
    }
}
