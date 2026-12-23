//! Sounds that come with the app. Most are made from maths when first used, so they add nothing to
//! the download and nobody can claim them. The human ones are public-domain recordings.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{Arc, LazyLock, Mutex};

const SR: f32 = 48_000.0;

pub struct Builtin {
    pub name: &'static str,
    pub emoji: &'static str,
    pub group: &'static str,
    /// Extra words people might search for.
    pub also: &'static str,
}

const fn b(name: &'static str, emoji: &'static str, group: &'static str, also: &'static str) -> Builtin {
    Builtin { name, emoji, group, also }
}

pub const GROUPS: &[&str] = &["Funny", "People", "Suspense", "Swoosh", "Taps", "Party", "Music"];

pub const BUILTINS: &[Builtin] = &[
    b("Boing", "🤸", "Funny", "spring jump bounce cartoon"),
    b("Sad trombone", "🎺", "Funny", "fail wah wah lose womp"),
    b("Ba dum tss", "🥁", "Funny", "joke drums rimshot"),
    b("Record scratch", "💿", "Funny", "wait what stop freeze"),
    b("Wrong answer", "❌", "Funny", "buzzer no error fail"),
    b("Crickets", "🦗", "Funny", "awkward silence quiet"),
    b("Slide whistle up", "📈", "Funny", "cartoon rise"),
    b("Slide whistle down", "📉", "Funny", "cartoon fall drop"),
    b("Squeak", "🐭", "Funny", "toy mouse"),
    b("Raspberry", "💨", "Funny", "fart toot gas"),
    b("Dreamy harp", "🎶", "Funny", "dream time later memory flashback"),
    b("Big laugh", "🤣", "People", "laughing laughter audience crowd haha funny lol"),
    b("Sitcom laugh", "😂", "People", "laughing laughter track tv haha"),
    b("Cartoon crying", "😭", "People", "cry crying baby waah sad tears"),
    b("Applause", "👏", "People", "clap clapping cheer bravo"),
    b("Scream", "🙀", "People", "scream aaah yell fall"),
    b("Relief", "😌", "People", "ahh sigh satisfied drink"),
    b("Boom", "💥", "Suspense", "vine explosion hit bass impact dramatic"),
    b("Dun dun dun", "😱", "Suspense", "dramatic reveal shock"),
    b("Heartbeat", "💓", "Suspense", "nervous scared love"),
    b("Riser", "🚀", "Suspense", "build up tension"),
    b("Ticking clock", "🕐", "Suspense", "time waiting countdown"),
    b("Drum roll", "🪘", "Suspense", "announce winner reveal"),
    b("Scary drone", "👻", "Suspense", "horror creepy dark"),
    b("Thunder", "⛈️", "Suspense", "storm rain"),
    b("Whoosh", "🌬️", "Swoosh", "swoosh transition fast wind"),
    b("Quick swish", "💫", "Swoosh", "fast swipe transition"),
    b("Deep whoosh", "🌊", "Swoosh", "slow big transition"),
    b("Rewind", "⏪", "Swoosh", "back tape"),
    b("Pop", "🫧", "Taps", "bubble text appear"),
    b("Click", "🖱️", "Taps", "mouse button tap"),
    b("Camera", "📸", "Taps", "photo shutter snap picture"),
    b("Typing", "⌨️", "Taps", "keyboard text"),
    b("Ding", "🔔", "Taps", "bell correct idea notification"),
    b("Coin", "🪙", "Taps", "money game cash"),
    b("Message", "💬", "Taps", "phone notification text"),
    b("Correct", "✅", "Party", "right yes success"),
    b("Ta-da", "🎉", "Party", "win success surprise fanfare"),
    b("Magic", "✨", "Party", "sparkle twinkle fairy shine"),
    b("Level up", "🆙", "Party", "game win"),
    b("Air horn", "📣", "Party", "dj loud"),
    b("Happy ukulele", "🏝️", "Music", "background song cheerful vlog"),
    b("Chill beat", "🎧", "Music", "background lofi relax"),
    b("Upbeat dance", "🪩", "Music", "background party energy workout"),
    b("Soft piano", "🎹", "Music", "background emotional sad love"),
    b("Sneaky", "🕵️", "Music", "background funny comedy tiptoe"),
];

struct Rng(u32);
impl Rng {
    fn n(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// A mono strip to draw sound on.
struct Tape(Vec<f32>);

impl Tape {
    fn new(secs: f32) -> Tape { Tape(vec![0.0; (secs * SR) as usize]) }
    /// Add `f(t)` for `len` seconds from `at`.
    fn add(&mut self, at: f32, len: f32, mut f: impl FnMut(f32) -> f32) {
        let from = (at.max(0.0) * SR) as usize;
        let n = (len * SR) as usize;
        for i in 0..n {
            let Some(s) = self.0.get_mut(from + i) else { break };
            let t = i as f32 / SR;
            // Tiny fades so nothing clicks.
            let edge = (t / 0.002).min((len - t) / 0.004).clamp(0.0, 1.0);
            *s += f(t) * edge;
        }
    }
    /// A tone whose pitch moves: `hz(t)`, `amp(t)`, `wave(phase in turns)`.
    fn tone(&mut self, at: f32, len: f32, hz: impl Fn(f32) -> f32, amp: impl Fn(f32) -> f32, wave: fn(f32) -> f32) {
        let mut phase = 0.0f32;
        self.add(at, len, |t| {
            phase = (phase + hz(t) / SR).fract();
            wave(phase) * amp(t)
        });
    }
    /// Noise through a band around `hz(t)`; `q` narrows it.
    fn noise(&mut self, at: f32, len: f32, seed: u32, hz: impl Fn(f32) -> f32, q: f32, amp: impl Fn(f32) -> f32) {
        let mut r = Rng(seed | 1);
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        self.add(at, len, |t| {
            // A filter form that stays stable at any pitch.
            let g = (std::f32::consts::PI * hz(t).clamp(20.0, 16_000.0) / SR).tan();
            let k = 1.0 / q;
            let band = (s1 + g * (r.n() - s2)) / (1.0 + g * (g + k));
            let low = s2 + g * band;
            s1 = 2.0 * band - s1;
            s2 = 2.0 * low - s2;
            band * amp(t) / q.sqrt()
        });
    }
    fn echo(&mut self, delay: f32, keep: f32) {
        let d = (delay * SR) as usize;
        for i in d..self.0.len() { self.0[i] += self.0[i - d] * keep; }
    }
}

fn sine(p: f32) -> f32 { (p * TAU).sin() }
fn tri(p: f32) -> f32 { 1.0 - 4.0 * (p - 0.5).abs() }
fn saw(p: f32) -> f32 { 2.0 * p - 1.0 }
fn square(p: f32) -> f32 { if p < 0.5 { 0.6 } else { -0.6 } }
/// A few harmonics: close to a brass or reed.
fn brass(p: f32) -> f32 { (sine(p) + 0.6 * sine(p * 2.0) + 0.45 * sine(p * 3.0) + 0.25 * sine(p * 4.0) + 0.12 * sine(p * 5.0)) * 0.5 }
fn midi(n: f32) -> f32 { 440.0 * ((n - 69.0) / 12.0).exp2() }

fn kick(t: &mut Tape, at: f32, v: f32) {
    t.tone(at, 0.35, |t| 48.0 + 110.0 * (-38.0 * t).exp(), move |t| v * (-10.0 * t).exp(), sine);
}
fn snare(t: &mut Tape, at: f32, v: f32) {
    t.noise(at, 0.2, 77, |_| 3400.0, 0.7, move |t| v * 0.9 * (-22.0 * t).exp());
    t.tone(at, 0.12, |_| 190.0, move |t| v * 0.5 * (-28.0 * t).exp(), tri);
}
fn hat(t: &mut Tape, at: f32, v: f32) {
    t.noise(at, 0.06, 991, |_| 8800.0, 1.2, move |t| v * (-70.0 * t).exp());
}
fn pluck(t: &mut Tape, at: f32, note: f32, v: f32, rate: f32) {
    t.tone(at, 3.0 / rate + 0.1, move |_| midi(note), move |t| v * (-rate * t).exp(), |p| 0.7 * tri(p) + 0.3 * sine(p * 2.0));
}
fn piano(t: &mut Tape, at: f32, note: f32, v: f32) {
    for (k, a, r) in [(1.0, 1.0, 1.6), (2.002, 0.42, 2.3), (3.005, 0.18, 3.2), (4.01, 0.08, 4.5)] {
        t.tone(at, 2.4, move |_| midi(note) * k, move |t| v * a * (-r * t).exp(), sine);
    }
}
fn whoosh(t: &mut Tape, at: f32, len: f32, lo: f32, hi: f32) {
    let up = move |t: f32| (t / len * std::f32::consts::PI).sin().max(0.0);
    t.noise(at, len, 4242, move |t| lo + (hi - lo) * up(t), 1.1, move |t| 1.3 * up(t).powi(2));
}

fn make(name: &str) -> Option<Tape> {
    let mut t;
    match name {
        "Boing" => {
            t = Tape::new(0.9);
            t.tone(0.0, 0.85, |t| 190.0 + 210.0 * t + 95.0 * (t * 62.0).sin() * (-3.0 * t).exp(), |t| 0.8 * (-3.6 * t).exp(), |p| 0.6 * sine(p) + 0.35 * tri(p * 2.0 % 1.0));
        }
        "Sad trombone" => {
            t = Tape::new(3.1);
            for (i, n) in [58.0, 57.0, 56.0].into_iter().enumerate() {
                t.tone(i as f32 * 0.5, 0.45, move |t| midi(n) * (1.0 + 0.006 * (t * 34.0).sin()), |t| 0.6 * (t / 0.04).min(1.0) * (1.0 - t * 0.7), brass);
            }
            t.tone(1.5, 1.5, |t| midi(55.0) * (1.0 - 0.03 * t) * (1.0 + 0.028 * (t * 33.0).sin()), |t| 0.62 * (t / 0.04).min(1.0) * (1.0 - t / 1.5).max(0.0).sqrt(), brass);
        }
        "Ba dum tss" => {
            t = Tape::new(1.9);
            snare(&mut t, 0.0, 0.9);
            t.tone(0.17, 0.3, |t| 95.0 + 60.0 * (-20.0 * t).exp(), |t| 0.9 * (-9.0 * t).exp(), sine);
            kick(&mut t, 0.4, 0.8);
            t.noise(0.4, 1.4, 31, |_| 7600.0, 0.6, |t| 1.0 * (-3.2 * t).exp());
        }
        "Record scratch" => {
            t = Tape::new(0.75);
            let pull = |t: f32| 900.0 + 2600.0 * ((t * 15.0).sin().abs());
            t.noise(0.0, 0.3, 5, pull, 3.5, |t| 1.7 * (1.0 - t * 1.5));
            t.tone(0.0, 0.3, |t| 240.0 + 700.0 * (t * 15.0).sin().abs(), |_| 0.25, saw);
            t.noise(0.32, 0.36, 9, |t| 3600.0 - 7600.0 * t, 3.0, |t| 1.9 * (1.0 - t / 0.36));
            t.tone(0.32, 0.3, |t| 900.0 - 2500.0 * t, |t| 0.3 * (1.0 - t / 0.3), saw);
        }
        "Wrong answer" => {
            t = Tape::new(0.85);
            for at in [0.0, 0.0] { t.tone(at, 0.75, |_| 116.0, |_| 0.42, square); }
            t.tone(0.0, 0.75, |_| 155.0, |_| 0.35, square);
        }
        "Crickets" => {
            t = Tape::new(4.0);
            for k in 0..5 {
                for c in 0..4 {
                    let at = k as f32 * 0.78 + c as f32 * 0.062 + 0.1;
                    t.tone(at, 0.045, |_| 4550.0, |t| 0.4 * (t / 0.045 * std::f32::consts::PI).sin(), sine);
                    t.tone(at + 0.33, 0.045, |_| 4100.0, |t| 0.18 * (t / 0.045 * std::f32::consts::PI).sin(), sine);
                }
            }
            t.noise(0.0, 4.0, 88, |_| 500.0, 0.5, |_| 0.02);
        }
        "Slide whistle up" => { t = Tape::new(0.8); t.tone(0.0, 0.75, |t| 480.0 + 1500.0 * (t / 0.75).powi(2) + 14.0 * (t * 45.0).sin(), |t| 0.6 * (t / 0.05).min(1.0), sine); }
        "Slide whistle down" => { t = Tape::new(1.0); t.tone(0.0, 0.95, |t| 1900.0 - 1480.0 * (t / 0.95).sqrt() + 14.0 * (t * 45.0).sin(), |t| 0.6 * (1.0 - t * 0.5), sine); }
        "Squeak" => { t = Tape::new(0.5); for (at, k) in [(0.0, 1.0), (0.22, 1.18)] { t.tone(at, 0.16, move |t| k * (1300.0 + 900.0 * (t * 19.0).sin()), |t| 0.55 * (t / 0.16 * 3.14).sin(), tri); } }
        "Raspberry" => {
            t = Tape::new(1.0);
            t.tone(0.0, 0.9, |t| 88.0 - 30.0 * t + 16.0 * (t * 41.0).sin() + 9.0 * (t * 97.0).sin(), |t| 0.75 * (1.0 - t / 0.9).powf(0.6) * (0.75 + 0.25 * (t * 130.0).sin()), saw);
            t.noise(0.0, 0.9, 3, |_| 420.0, 1.0, |t| 0.5 * (1.0 - t / 0.9));
        }
        // Its first name, still used by older projects.
        "Dreamy harp" | "One hour later" => {
            // A dreamy harp up and down: time passing.
            t = Tape::new(3.6);
            let scale = [60.0, 62.0, 64.0, 66.0, 68.0, 70.0];
            for i in 0..18 { pluck(&mut t, i as f32 * 0.055, scale[i % 6] + 12.0 * (i / 6) as f32, 0.3, 3.4); }
            for i in 0..18 { let j = 17 - i; pluck(&mut t, 1.05 + i as f32 * 0.06, scale[j % 6] + 12.0 * (j / 6) as f32, 0.28, 3.0); }
            t.echo(0.19, 0.3);
        }
        "Boom" => {
            t = Tape::new(2.6);
            t.tone(0.0, 2.5, |t| 38.0 + 75.0 * (-9.0 * t).exp(), |t| 1.0 * (-1.7 * t).exp(), |p| (sine(p) * 1.8).tanh());
            t.noise(0.0, 0.7, 11, |t| 240.0 + 1500.0 * (-16.0 * t).exp(), 0.7, |t| 1.2 * (-6.5 * t).exp());
            t.echo(0.11, 0.25);
        }
        "Dun dun dun" => {
            t = Tape::new(3.2);
            for (at, len, root) in [(0.0, 0.42, 43.0), (0.45, 0.42, 42.0), (0.95, 2.1, 37.0)] {
                for (k, a) in [(0.0, 0.32), (3.0, 0.24), (6.0, 0.24), (12.0, 0.3)] {
                    t.tone(at, len, move |_| midi(root + k), move |t| a * (t / 0.02).min(1.0) * (1.0 - t / len).max(0.0).powf(0.6), brass);
                }
                kick(&mut t, at, 0.7);
            }
            t.echo(0.13, 0.28);
        }
        "Heartbeat" => { t = Tape::new(3.4); for i in 0..4 { let at = i as f32 * 0.85; for (d, v) in [(0.0, 1.0), (0.24, 0.72)] { t.tone(at + d, 0.24, |t| 44.0 + 34.0 * (-30.0 * t).exp(), move |t| v * (-14.0 * t).exp(), |p| (sine(p) * 1.5).tanh()); } } }
        "Riser" => {
            t = Tape::new(3.0);
            t.noise(0.0, 2.95, 21, |t| 300.0 * (t * 1.55).exp2(), 1.6, |t| 1.2 * (t / 2.95).powi(2));
            t.tone(0.0, 2.95, |t| 110.0 * (t * 0.95).exp2(), |t| 0.28 * (t / 2.95).powi(2), saw);
        }
        "Ticking clock" => { t = Tape::new(4.0); for i in 0..8 { let hz = if i % 2 == 0 { 2500.0 } else { 1900.0 }; t.noise(i as f32 * 0.5, 0.05, 7 + i, move |_| hz, 7.0, |t| 3.6 * (-95.0 * t).exp()); } }
        "Drum roll" => {
            t = Tape::new(3.0);
            for i in 0..58 { let at = i as f32 * 0.04; snare(&mut t, at, 0.16 + 0.34 * at / 2.3); }
            t.noise(2.35, 0.64, 31, |_| 7000.0, 0.6, |t| 1.2 * (-5.0 * t).exp());
            kick(&mut t, 2.35, 1.0);
        }
        "Scary drone" => {
            t = Tape::new(5.0);
            for (hz, a) in [(55.0, 0.4), (58.4, 0.34), (82.6, 0.2), (117.0, 0.12)] { t.tone(0.0, 4.95, move |t| hz * (1.0 + 0.004 * (t * 2.1).sin()), move |t| a * (t / 1.2).min(1.0) * ((4.95 - t) / 1.2).min(1.0), saw); }
            t.noise(0.0, 4.95, 66, |t| 600.0 + 300.0 * t.sin(), 5.0, |t| 0.5 * (t / 2.0).min(1.0) * ((4.95 - t) / 1.2).min(1.0));
        }
        "Thunder" => {
            t = Tape::new(4.0);
            t.noise(0.0, 0.25, 101, |_| 2500.0, 0.6, |t| 1.6 * (-16.0 * t).exp());
            t.noise(0.05, 3.9, 102, |t| 130.0 + 260.0 * (-2.0 * t).exp(), 0.6, |t| 2.4 * (-0.95 * t).exp() * (0.6 + 0.4 * (t * 7.0).sin() * (t * 3.1).cos()));
        }
        "Whoosh" => { t = Tape::new(0.7); whoosh(&mut t, 0.0, 0.65, 350.0, 2600.0); }
        "Quick swish" => { t = Tape::new(0.35); whoosh(&mut t, 0.0, 0.3, 900.0, 5200.0); }
        "Deep whoosh" => { t = Tape::new(1.4); whoosh(&mut t, 0.0, 1.35, 90.0, 900.0); t.tone(0.0, 1.35, |t| 50.0 + 40.0 * t, |t| 0.35 * (t / 1.35 * 3.14).sin().max(0.0), sine); }
        "Rewind" => { t = Tape::new(1.2); t.tone(0.0, 1.15, |t| 500.0 + 1700.0 * t + 420.0 * (t * 80.0).sin(), |_| 0.25, saw); t.noise(0.0, 1.15, 13, |t| 2000.0 + 1500.0 * (t * 50.0).sin(), 2.0, |_| 0.8); }
        "Pop" => { t = Tape::new(0.16); t.tone(0.0, 0.13, |t| 340.0 + 5200.0 * t, |t| 0.9 * (-26.0 * t).exp(), sine); }
        "Click" => { t = Tape::new(0.1); t.noise(0.0, 0.02, 5, |_| 3800.0, 2.0, |t| 3.0 * (-260.0 * t).exp()); t.noise(0.055, 0.02, 6, |_| 2900.0, 2.0, |t| 1.9 * (-260.0 * t).exp()); }
        "Camera" => {
            t = Tape::new(0.5);
            t.noise(0.0, 0.05, 15, |_| 4200.0, 1.4, |t| 2.4 * (-80.0 * t).exp());
            t.noise(0.07, 0.12, 16, |t| 2200.0 + 9000.0 * t, 1.6, |t| 0.8 * (1.0 - t / 0.12));
            t.noise(0.2, 0.07, 17, |_| 3000.0, 1.4, |t| 2.7 * (-60.0 * t).exp());
        }
        "Typing" => {
            t = Tape::new(2.2);
            let mut r = Rng(1234);
            let mut at = 0.0;
            while at < 2.0 { let (v, hz) = (1.6 + r.n() * 0.5, 2600.0 + r.n() * 700.0); t.noise(at, 0.04, (at * 9999.0) as u32, move |_| hz, 2.2, move |t| v * (-110.0 * t).exp()); at += 0.1 + r.n().abs() * 0.09; }
        }
        "Ding" => { t = Tape::new(1.8); for (k, a, r) in [(1.0, 0.55, 2.8), (2.76, 0.22, 4.5), (5.4, 0.1, 8.0)] { t.tone(0.0, 1.75, move |_| 1318.5 * k, move |t| a * (-r * t).exp(), sine); } }
        "Coin" => { t = Tape::new(0.8); t.tone(0.0, 0.08, |_| 987.8, |_| 0.45, square); t.tone(0.08, 0.7, |_| 1318.5, |t| 0.5 * (-5.0 * t).exp(), square); }
        "Message" => { t = Tape::new(0.7); for (at, n) in [(0.0, 79.0), (0.11, 84.0), (0.22, 91.0)] { t.tone(at, 0.4, move |_| midi(n), |t| 0.4 * (-10.0 * t).exp(), sine); } }
        "Correct" => { t = Tape::new(0.9); for (at, n) in [(0.0, 76.0), (0.13, 83.0)] { for k in [1.0, 2.0] { t.tone(at, 0.7, move |_| midi(n) * k, move |t| 0.42 / k * (-6.0 * t).exp(), sine); } } }
        "Ta-da" => {
            t = Tape::new(2.0);
            for (at, len) in [(0.0, 0.13), (0.18, 1.75)] {
                for n in [60.0, 64.0, 67.0, 72.0] { t.tone(at, len, move |t| midi(n) * (1.0 + 0.004 * (t * 36.0).sin()), move |t| 0.26 * (t / 0.02).min(1.0) * (1.0 - t / len).max(0.0).powf(0.5), brass); }
            }
            t.noise(0.18, 1.7, 31, |_| 7600.0, 0.6, |t| 0.5 * (-3.0 * t).exp());
        }
        "Magic" => { t = Tape::new(2.0); let s = [84.0, 86.0, 88.0, 91.0, 93.0]; for i in 0..22 { let n = s[i % 5] + 12.0 * (i / 10) as f32; t.tone(i as f32 * 0.045, 0.8, move |_| midi(n), |t| 0.17 * (-7.0 * t).exp(), sine); } t.echo(0.12, 0.35); }
        "Level up" => { t = Tape::new(1.2); for (i, n) in [72.0, 76.0, 79.0, 84.0].into_iter().enumerate() { let last = i == 3; t.tone(i as f32 * 0.1, if last { 0.8 } else { 0.1 }, move |_| midi(n), move |t| 0.45 * if last { (-4.0 * t).exp() } else { 1.0 }, square); } }
        "Air horn" => { t = Tape::new(1.5); for (at, len) in [(0.0, 0.13), (0.18, 0.13), (0.36, 1.1)] { for hz in [466.0, 470.0, 587.0] { t.tone(at, len, move |t| hz * (1.0 - 0.08 * (-30.0 * t).exp()), |_| 0.24, saw); } } }
        "Happy ukulele" => {
            t = Tape::new(16.0);
            // C, G, Am, F, twice over: 120 beats a minute.
            let chords = [[60.0, 64.0, 67.0, 72.0], [59.0, 62.0, 67.0, 71.0], [57.0, 64.0, 69.0, 72.0], [57.0, 60.0, 65.0, 69.0]];
            let tune = [76.0, 79.0, 81.0, 79.0, 74.0, 79.0, 83.0, 79.0, 76.0, 81.0, 84.0, 81.0, 77.0, 81.0, 79.0, 76.0];
            for bar in 0..8 {
                let at = bar as f32 * 2.0;
                for (beat, v) in [(0.0, 0.22), (1.0, 0.15), (1.5, 0.17), (2.5, 0.17), (3.0, 0.15), (3.5, 0.17)] {
                    for (i, n) in chords[bar % 4].into_iter().enumerate() { pluck(&mut t, at + beat * 0.5 + i as f32 * 0.012, n, v, 6.5); }
                }
                pluck(&mut t, at, chords[bar % 4][0] - 12.0, 0.4, 4.0);
                pluck(&mut t, at + 1.0, chords[bar % 4][0] - 5.0, 0.32, 4.0);
                for i in 0..4 { pluck(&mut t, at + i as f32 * 0.5, tune[(bar % 4) * 4 + i], 0.24, 5.0); }
                for i in 0..2 { kick(&mut t, at + i as f32, 0.4); t.noise(at + i as f32 + 0.5, 0.08, 45, |_| 1900.0, 1.5, |t| 0.7 * (-45.0 * t).exp()); }
            }
        }
        "Chill beat" => {
            t = Tape::new(24.0);
            let beat = 0.75;
            let chords = [[57.0, 60.0, 64.0, 67.0], [53.0, 57.0, 60.0, 64.0], [60.0, 64.0, 67.0, 71.0], [55.0, 59.0, 62.0, 65.0]];
            for bar in 0..8 {
                let at = bar as f32 * beat * 4.0;
                for n in chords[bar % 4] { for (d, v) in [(0.0, 0.17), (2.5, 0.1)] { t.tone(at + d * beat, 1.7, move |t| midi(n) * (1.0 + 0.003 * (t * 5.0).sin()), move |t| v * (t / 0.02).min(1.0) * (-1.5 * t).exp(), |p| sine(p) + 0.25 * sine(p * 2.0)); } }
                for d in [0.0, 2.5] { t.tone(at + d * beat, 0.8, move |_| midi(chords[bar % 4][0] - 24.0), |t| 0.45 * (-2.5 * t).exp(), sine); }
                for d in [0.0, 1.75, 2.5] { kick(&mut t, at + d * beat, 0.55); }
                for d in [1.0, 3.0] { snare(&mut t, at + d * beat, 0.26); }
                for d in 0..8 { hat(&mut t, at + (d as f32 * 0.5 + if d % 2 == 1 { 0.08 } else { 0.0 }) * beat, 0.35); }
            }
            t.noise(0.0, 23.9, 71, |_| 2600.0, 0.5, |_| 0.012);
        }
        "Upbeat dance" => {
            t = Tape::new(15.0);
            let beat = 60.0 / 128.0;
            let roots = [45.0, 41.0, 48.0, 43.0];
            for b in 0..32 {
                let at = b as f32 * beat;
                let r = roots[(b / 4) % 4];
                kick(&mut t, at, 0.8);
                if b % 2 == 1 { snare(&mut t, at, 0.4); }
                hat(&mut t, at + beat * 0.5, 0.8);
                for k in 1..4 { t.tone(at + k as f32 * beat / 4.0, beat / 4.4, move |_| midi(r - 12.0), |t| 0.3 * (-5.0 * t).exp(), saw); }
                let notes = [r + 12.0, r + 15.0 + f32::from(u8::from(r != 45.0)), r + 19.0, r + 24.0];
                for k in 0..4 { let n = notes[(k + b) % 4] + 12.0; t.tone(at + k as f32 * beat / 4.0, beat / 4.5, move |_| midi(n), |t| 0.16 * (-9.0 * t).exp(), square); }
            }
        }
        "Soft piano" => {
            t = Tape::new(26.0);
            let chords = [[57.0, 64.0, 69.0, 72.0], [53.0, 60.0, 65.0, 69.0], [48.0, 60.0, 64.0, 67.0], [55.0, 59.0, 62.0, 67.0]];
            for bar in 0..8 {
                let at = bar as f32 * 3.0;
                piano(&mut t, at, chords[bar % 4][0] - 12.0, 0.26);
                for (i, k) in [0usize, 1, 2, 3, 2, 1].into_iter().enumerate() { piano(&mut t, at + i as f32 * 0.5, chords[bar % 4][k], 0.17); }
                piano(&mut t, at, [76.0, 77.0, 79.0, 74.0][bar % 4], 0.22);
                piano(&mut t, at + 1.5, [81.0, 84.0, 76.0, 79.0][bar % 4], 0.18);
            }
            t.echo(0.31, 0.22);
        }
        "Sneaky" => {
            t = Tape::new(16.0);
            let line = [45.0, 0.0, 48.0, 0.0, 47.0, 0.0, 44.0, 0.0, 45.0, 0.0, 52.0, 0.0, 51.0, 50.0, 47.0, 0.0];
            for i in 0..64 {
                let at = i as f32 * 0.25;
                let n = line[i % 16];
                if n > 0.0 { t.tone(at, 0.24, move |_| midi(n), |t| 0.55 * (-11.0 * t).exp(), |p| tri(p) + 0.2 * saw(p)); }
                if i % 8 == 4 { t.noise(at, 0.08, 61, |_| 2400.0, 2.0, |t| 1.1 * (-50.0 * t).exp()); }
                if i % 16 >= 12 && (i / 16) % 2 == 1 { pluck(&mut t, at, line[(i + 4) % 16].max(45.0) + 24.0, 0.25, 9.0); }
            }
        }
        "Cartoon crying" => {
            t = Tape::new(3.0);
            // "Waah, waah, waaah": a voice-like buzz whose mouth opens as the pitch climbs.
            for (at, len, top) in [(0.0, 0.8, 520.0), (0.95, 0.75, 545.0), (1.85, 1.1, 580.0)] {
                let shape = move |t: f32| (t / len * std::f32::consts::PI).sin().max(0.0);
                let hz = move |t: f32| top * (0.72 + 0.3 * shape(t)) * (1.0 + 0.018 * (t * 44.0).sin());
                for k in 1..12 {
                    let k = k as f32;
                    let voice = move |t: f32| {
                        let f = hz(t) * k;
                        let bump = |c: f32, w: f32| (-((f - c) / w).powi(2)).exp();
                        shape(t).powf(0.6) * (bump(700.0 + 500.0 * shape(t), 420.0) + 0.7 * bump(1700.0, 500.0) + 0.35 * bump(3400.0, 800.0)) * 0.4
                    };
                    t.tone(at, len, move |t| hz(t) * k, voice, sine);
                }
                t.noise(at + len - 0.02, 0.14, 19, |_| 2300.0, 1.4, |t| 0.25 * (t / 0.14 * 3.14).sin());
            }
        }
        "Applause" => {
            t = Tape::new(4.0);
            let mut r = Rng(20_231);
            for i in 0..620 {
                let at = (r.n() * 0.5 + 0.5) * 3.85;
                let swell = (at / 0.35).min(1.0) * ((3.95 - at) / 1.3).clamp(0.0, 1.0);
                let (hz, v) = (1500.0 + 900.0 * r.n(), (0.45 + 0.4 * r.n()) * swell);
                t.noise(at, 0.035, 500 + i * 7, move |_| hz, 1.6, move |t| v * (-150.0 * t).exp());
            }
        }
        _ => return None,
    }
    // Even out the loudness so nothing jumps out.
    let peak = t.0.iter().fold(0.0f32, |a, s| a.max(s.abs())).max(1e-6);
    let quiet = matches!(name, "Crickets" | "Ticking clock" | "Typing" | "Click");
    let music = BUILTINS.iter().any(|b| b.name == name && b.group == "Music");
    let to = if quiet { 0.4 } else if music { 0.6 } else { 0.82 };
    for s in &mut t.0 { *s *= to / peak; }
    Some(t)
}

/// Real recordings; where they came from is in `assets/sounds/CREDITS.md`.
fn recorded(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "Big laugh" => include_bytes!("../assets/sounds/crowd-laugh.s16"),
        "Sitcom laugh" => include_bytes!("../assets/sounds/sitcom-laugh.s16"),
        "Scream" => include_bytes!("../assets/sounds/scream.s16"),
        "Relief" => include_bytes!("../assets/sounds/relief.s16"),
        _ => return None,
    })
}

/// The credit a built-in sound needs, if any.
pub fn credit(name: &str) -> &'static str {
    match name {
        "Sitcom laugh" => "\"approx 800 laughter only 1\" by lonemonk, CC BY 3.0, https://freesound.org/s/72843/",
        _ => "",
    }
}

type Kept = HashMap<String, Arc<Vec<f32>>>;
static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

/// A built-in sound as stereo floats at 48 kHz.
pub fn builtin(name: &str) -> Option<Arc<Vec<f32>>> {
    if let Some(s) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).get(name) {
        return Some(s.clone());
    }
    let mono = match recorded(name) {
        Some(bytes) => bytes.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect(),
        None => make(name)?.0,
    };
    let s = Arc::new(mono.into_iter().flat_map(|s| [s, s]).collect::<Vec<f32>>());
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_owned(), s.clone());
    Some(s)
}

/// Built-in sounds matching what was typed, best first.
pub fn search(words: &str) -> Vec<&'static Builtin> {
    let q = words.trim().to_lowercase();
    if q.is_empty() { return BUILTINS.iter().collect(); }
    let score = |b: &Builtin| {
        let name = b.name.to_lowercase();
        if name.starts_with(&q) { 3 } else if name.contains(&q) { 2 } else if q.split_whitespace().any(|w| w.len() > 2 && (b.also.contains(w) || name.contains(w))) { 1 } else { 0 }
    };
    let mut v: Vec<_> = BUILTINS.iter().filter(|b| score(b) > 0).collect();
    v.sort_by_key(|b| std::cmp::Reverse(score(b)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_sound_is_audible_clean_and_ends_quietly() {
        use rayon::prelude::*;
        BUILTINS.par_iter().for_each(|b| {
            let s = builtin(b.name).unwrap_or_else(|| panic!("{} is listed but can't be made", b.name));
            assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{} is distorted", b.name);
            let loud = (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
            assert!(loud > 0.008, "{} is nearly silent: {loud}", b.name);
            assert!(s.last().unwrap().abs() < 0.2, "{} ends with a click", b.name);
            assert!(GROUPS.contains(&b.group));
        });
    }

    #[test]
    fn searching_finds_sounds_by_what_people_call_them() {
        for (q, want) in [("fail", "Sad trombone"), ("whoosh", "Whoosh"), ("awkward", "Crickets"), ("vine", "Boom")] {
            assert!(search(q).iter().any(|b| b.name == want), "{q}");
        }
        assert!(search("zzzz").is_empty());
    }
}
