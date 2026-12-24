//! The engine against real video files, made here with FFmpeg.

use edithelp::audio::{Shelf, talking};
use edithelp::export::{Quality, export};
use edithelp::media::{self, Source, ffmpeg};
use edithelp::project::*;
use edithelp::render::Renderer;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;

static DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("engine");
    std::fs::create_dir_all(&d).unwrap();
    let make = |name: &str, args: &[&str]| {
        let ok = ffmpeg().arg("-y").args(args).arg(d.join(name)).status().unwrap().success();
        assert!(ok, "FFmpeg couldn't make {name}");
    };
    // Every frame a little brighter than the last, so a picture says which frame it is.
    make("count.mp4", &["-f", "lavfi", "-i", "color=black:s=64x64:r=30:d=4,geq=lum='round(16+N*1.8)':cb=128:cr=128", "-c:v", "libx264", "-qp", "0", "-pix_fmt", "yuv420p"]);
    make("talk.mp4", &["-f", "lavfi", "-i", "testsrc2=s=640x360:r=30:d=6", "-f", "lavfi", "-i", "aevalsrc='0.35*sin(2*PI*220*t)*(lt(t,2)+gt(t,4))':s=48000:d=6", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"]);
    make("photo.png", &["-f", "lavfi", "-i", "color=c=0x2060c0:s=300x400", "-frames:v", "1"]);
    let ok = ffmpeg().args(["-y", "-display_rotation", "90", "-i"]).arg(d.join("talk.mp4")).args(["-c", "copy"]).arg(d.join("turned.mp4")).status().unwrap().success();
    assert!(ok);
    d
});

fn clip(p: &mut Project, name: &str) -> u64 {
    let path = DIR.join(name);
    let i = media::probe(&path).unwrap();
    let id = p.fresh_id();
    let len = if i.media == Some(Media::Photo) { 3.0 } else { i.len };
    p.clips.push(Clip {
        id, origin: id, path, media: i.media.unwrap(), width: i.width, height: i.height, has_audio: i.has_audio,
        hdr: i.hdr, source_len: len, to: len, ..Default::default()
    });
    id
}

fn number(p: &Path, w: usize, h: usize, speed: f64, times: &[f64]) -> Vec<f64> {
    let s = Source { path: p.to_owned(), media: Media::Video, turn: 0, flip: false, hdr: false, speed, w, h };
    let mut r = media::Readers::default();
    times.iter().map(|t| {
        let f = r.get(1, &s, *t);
        // Undo the video range: frame N was drawn at 16 + 1.8 N.
        (f64::from(f.at(w / 2, h / 2)[0]) * 219.0 / 255.0) / 1.8
    }).collect()
}

#[test]
fn the_right_frame_is_shown_forwards_backwards_and_after_jumps() {
    let p = DIR.join("count.mp4");
    let times: Vec<f64> = [0u32, 1, 2, 3, 30, 31, 90, 10, 11, 5, 60, 119].iter().map(|n| f64::from(*n) / 30.0).collect();
    for (t, got) in times.iter().zip(number(&p, 32, 32, 1.0, &times)) {
        assert!((got - t * 30.0).abs() < 0.8, "asked for frame {} and got {got:.1}", t * 30.0);
    }
}

#[test]
fn fast_clips_skip_frames_evenly_and_the_end_holds() {
    let p = DIR.join("count.mp4");
    let times: Vec<f64> = (0..20).map(|n| 1.0 + f64::from(n) * 2.0 / 30.0).collect();
    for (t, got) in times.iter().zip(number(&p, 32, 32, 2.0, &times)) {
        assert!((got - t * 30.0).abs() < 1.3, "asked for frame {} and got {got:.1}", t * 30.0);
    }
    let end = number(&p, 32, 32, 1.0, &[3.9, 4.0, 4.5]);
    assert!(end.iter().all(|n| *n > 115.0), "{end:?}");
}

#[test]
fn phone_videos_stand_the_right_way_up() {
    let i = media::probe(&DIR.join("turned.mp4")).unwrap();
    assert_eq!((i.width, i.height), (360, 640));
    let wide = media::probe(&DIR.join("talk.mp4")).unwrap();
    assert_eq!((wide.width, wide.height, wide.has_audio, wide.hdr), (640, 360, true, false));
    assert!(media::probe(&DIR.join("nothing.mp4")).is_err());
}

#[test]
fn a_whole_project_becomes_the_video_it_shows() {
    let mut p = Project::new("t", Shape::Tall);
    clip(&mut p, "talk.mp4");
    p.clips[0].to = 1.0;
    let b = clip(&mut p, "photo.png");
    let i = p.clip_index(b).unwrap();
    p.clips[i].to = 1.0;
    p.clips[i].transition = "Slide left".into();
    p.clips[i].motion = "Slow zoom in".into();
    let id = p.fresh_id();
    p.words.push(Words { id, text: "Hello 😂".into(), start: 1.2, len: 0.7, ..Default::default() });
    let id = p.fresh_id();
    p.sounds.push(Sound { id, source: "builtin:Boom".into(), start: 1.3, len: 0.6, ..Default::default() });

    let out = DIR.join("out.mp4");
    let seen = std::sync::Mutex::new(Vec::new());
    export(&p, &out, Quality::Small, &AtomicBool::new(false), |v| seen.lock().unwrap().push(v)).unwrap();
    let i = media::probe(&out).unwrap();
    assert_eq!((i.width, i.height, i.has_audio), (720, 1280, true));
    assert!((i.len - 2.0).abs() < 0.05, "{}", i.len);
    let seen = seen.into_inner().unwrap();
    assert!(seen.windows(2).all(|w| w[0] <= w[1]) && seen.last() == Some(&1.0));

    // The file must show what the editor showed.
    let source = Source { path: out.clone(), media: Media::Video, turn: 0, flip: false, hdr: false, speed: 1.0, w: 180, h: 320 };
    let mut files = media::Readers::default();
    let mut r = Renderer::new(720, 1280);
    for n in [3u32, 33, 40, 50] {
        let t = f64::from(n) / 30.0;
        let want = edithelp::render::shrink(&r.frame(&p, t), 180, 320);
        let got = files.get(1, &source, t);
        let off = want.data.iter().zip(&got.data).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / want.data.len() as f64;
        assert!(off < 5.0, "frame {n} differs by {off:.1}");
    }
    // The sound must be where it was put, and the untouched photo silent.
    let a = media::decode_audio(&out, 0.0, 2.0, 1.0);
    let loud = |x: f64, y: f64| a[(x * 48000.0) as usize * 2..(y * 48000.0) as usize * 2].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(loud(0.2, 0.8) > 0.2 && loud(1.08, 1.25) < 0.03 && loud(1.35, 1.6) > 0.3, "{} {} {}", loud(0.2, 0.8), loud(1.08, 1.25), loud(1.35, 1.6));
    assert!(!DIR.join("out.part.mp4").exists() && !DIR.join("out.part.f32").exists());
}

#[test]
fn stopping_leaves_nothing_behind_and_missing_files_are_explained() {
    let mut p = Project::new("t", Shape::Square);
    clip(&mut p, "talk.mp4");
    let out = DIR.join("stopped.mp4");
    let e = export(&p, &out, Quality::Small, &AtomicBool::new(true), |_| ()).unwrap_err();
    assert_eq!(e, "Stopped.");
    assert!(!out.exists() && !DIR.join("stopped.part.mp4").exists());
    p.clips[0].path = "/nowhere/holiday.mp4".into();
    assert!(export(&p, &out, Quality::Small, &AtomicBool::new(false), |_| ()).unwrap_err().contains("holiday"));
}

#[test]
fn the_pause_in_a_real_recording_is_found_and_removed() {
    let mut p = Project::new("t", Shape::Wide);
    let id = clip(&mut p, "talk.mp4");
    let parts = talking(&media::decode_audio(&p.clips[0].path, 0.0, 6.0, 1.0), 0.0);
    assert_eq!(parts.len(), 2, "{parts:?}");
    p.keep_parts(id, &parts);
    assert!((p.len() - 4.24).abs() < 0.15, "{}", p.len());
    let m = Shelf::default().mix(&p, true);
    assert_eq!(m.len() / 2, (p.len() * 48000.0).round() as usize);
}

#[test]
fn faster_clips_keep_sound_and_picture_together() {
    let mut p = Project::new("t", Shape::Wide);
    clip(&mut p, "talk.mp4");
    p.clips[0].speed = 2.0;
    let m = Shelf::default().mix(&p, true);
    let loud = |x: f64, y: f64| m[(x * 48000.0) as usize * 2..(y * 48000.0) as usize * 2].iter().fold(0.0f32, |a, v| a.max(v.abs()));
    assert!((p.len() - 3.0).abs() < 0.05);
    assert!(loud(0.2, 0.9) > 0.2 && loud(1.15, 1.85) < 0.03 && loud(2.15, 2.8) > 0.2);
}

#[test]
fn best_quality_is_full_hd_in_every_shape() {
    for (shape, w, h) in [(Shape::Tall, 1080, 1920), (Shape::Wide, 1920, 1080), (Shape::Square, 1080, 1080)] {
        let mut p = Project { shape, ..Default::default() };
        let id = clip(&mut p, "talk.mp4");
        p.clips.iter_mut().find(|c| c.id == id).unwrap().to = 1.0;
        let to = DIR.join(format!("best-{w}x{h}.mp4"));
        export(&p, &to, Quality::Best, &AtomicBool::new(false), |_| {}).unwrap();
        let i = media::probe(&to).unwrap();
        assert_eq!((i.width, i.height, i.has_audio), (w, h, true));
        assert!((i.len - 1.0).abs() < 0.1, "{}", i.len);
    }
}

#[test]
fn hdr_phone_video_becomes_normal_colours() {
    // Mid grey as an iPhone stores it (HLG, wide colour): untouched it would look washed out.
    let path = DIR.join("hdr.mp4");
    let ok = ffmpeg().args(["-y", "-f", "lavfi", "-i", "color=c=gray:s=320x180:r=30:d=1", "-vf",
        "scale=out_color_matrix=bt2020nc:out_range=tv,format=yuv420p10le,setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc",
        "-c:v", "libx265", "-x265-params", "log-level=error", "-tag:v", "hvc1", "-color_primaries", "bt2020", "-color_trc", "arib-std-b67", "-colorspace", "bt2020nc"]).arg(&path).status().unwrap().success();
    assert!(ok);
    let mut p = Project { shape: Shape::Wide, ..Default::default() };
    clip(&mut p, "hdr.mp4");
    assert!(p.clips[0].hdr, "it is recognised as HDR");
    let to = DIR.join("from-hdr.mp4");
    export(&p, &to, Quality::Small, &AtomicBool::new(false), |_| {}).unwrap();
    let i = media::probe(&to).unwrap();
    assert!(!i.hdr);
    let s = Source { path: to, media: Media::Video, turn: 0, flip: false, hdr: false, speed: 1.0, w: 64, h: 36 };
    let f = media::Readers::default().get(1, &s, 0.5).at(32, 18);
    println!("HDR grey came out as {f:?}");
    assert!(f[0].abs_diff(f[1]) < 6 && f[1].abs_diff(f[2]) < 6, "grey stays grey: {f:?}");
    assert!((60..230).contains(&f[0]), "neither black nor blown out: {f:?}");
}

#[test]
fn a_new_background_goes_behind_the_person_and_nothing_glows() {
    // A red "person" in the middle of a blue room, and where that person is.
    let make = |name: &str, back: &str, front: &str| assert!(ffmpeg().args(["-y", "-f", "lavfi", "-i", &format!("color=c={back}:s=360x640,drawbox=x=120:y=200:w=120:h=240:color={front}:t=fill"), "-frames:v", "1"]).arg(DIR.join(name)).status().unwrap().success());
    make("room.png", "0x2040c0", "0xd02020");
    make("who.png", "black", "white");
    let mut p = Project::new("t", Shape::Tall);
    p.clips.push(Clip { id: 1, path: DIR.join("room.png"), media: Media::Photo, width: 360, height: 640, to: 1.0, source_len: 1.0, cut: Some(Mask { path: DIR.join("who.png"), from: 0.0, to: 0.0 }), ..Default::default() });
    let mut r = Renderer::new(360, 640);
    let mut look = |p: &Project, x: usize, y: usize| { let f = r.frame(p, 0.5); let i = (y * f.w + x) * 4; [f.data[i], f.data[i + 1], f.data[i + 2]] };
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 14);
    let (red, blue) = ([0xd0, 0x20, 0x20], [0x20, 0x40, 0xc0]);
    assert!(near(look(&p, 180, 320), red), "{:?}", look(&p, 180, 320));
    for (x, y) in [(20, 20), (340, 620), (112, 320), (180, 190)] { assert!(near(look(&p, x, y), blue), "at {x},{y}: {:?}", look(&p, x, y)); }
    p.clips[0].behind = Behind::Colour([10, 200, 30]);
    assert!(near(look(&p, 180, 320), red) && near(look(&p, 20, 20), [10, 200, 30]));
    p.clips[0].behind = Behind::Photo { path: DIR.join("photo.png"), width: 300, height: 400 };
    assert!(near(look(&p, 180, 320), red) && !near(look(&p, 20, 20), blue));
    // Turned and mirrored pictures keep the person in the right place.
    p.clips[0].behind = Behind::Colour([0, 0, 0]);
    p.clips[0].turn = 2;
    p.clips[0].flip = true;
    assert!(near(look(&p, 180, 320), red) && near(look(&p, 20, 20), [0, 0, 0]));
}

#[test]
fn iphone_photos_made_of_tiles_are_joined_up_and_the_right_way_up() {
    // A made-up photo: red and green above, blue and yellow below. 1200 x 900, in 512 x 512 tiles.
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/files/iphone.heic")).unwrap();
    let (r, g, b, y) = ([0xd0u8, 0x20, 0x20], [0x20, 0xb0, 0x40], [0x20, 0x40, 0xc0], [0xe0, 0xc0, 0x20]);
    let turn = bytes.windows(4).position(|w| w == b"irot").unwrap() + 4;
    // How the phone was held is one number in the file: quarter turns to the left.
    for (held, size, corners) in [(0u8, (1200, 900), [r, g, b, y]), (1, (900, 1200), [g, y, r, b]), (3, (900, 1200), [b, r, y, g])] {
        let mut bytes = bytes.clone();
        bytes[turn] = held;
        let path = DIR.join(format!("held-{held}.HEIC"));
        std::fs::write(&path, bytes).unwrap();
        let i = media::probe(&path).unwrap();
        assert_eq!((i.media, i.width, i.height), (Some(Media::Photo), size.0, size.1), "held {held}");
        let source = Source { path: path.clone(), media: Media::Photo, turn: 0, flip: false, hdr: false, speed: 1.0, w: 120, h: 120 };
        let f = media::Readers::default().get(1, &source, 0.0);
        for (at, want) in [(30, 30), (90, 30), (30, 90), (90, 90)].into_iter().zip(corners) {
            let got = f.at(at.0, at.1);
            assert!(want.iter().zip(got).all(|(a, b)| a.abs_diff(b) < 24), "held {held}, at {at:?}: {got:?}, not {want:?}");
        }
        assert_eq!(media::thumbnails(&path, Media::Photo, 0.0, 60, 1, false, 1.0).len(), 1);
    }
}

#[test]
fn a_muted_clip_is_silent_but_the_music_is_not() {
    let mut p = Project::new("t", Shape::Tall);
    clip(&mut p, "talk.mp4");
    let loud = |p: &Project| edithelp::audio::Shelf::default().mix(p, true).iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(loud(&p) > 0.1);
    p.clips[0].mute = true;
    assert_eq!(loud(&p), 0.0);
    p.sounds.push(Sound { id: 9, source: "builtin:Boing".into(), len: 0.5, source_len: 0.5, volume: 1.0, ..Default::default() });
    assert!(loud(&p) > 0.1);
}

/// Windows shows the icon that is inside the program, so it has to really be there.
#[cfg(windows)]
#[test]
fn the_windows_program_carries_its_icon() {
    let ico = include_bytes!("../assets/win/icon.ico");
    let exe = std::fs::read(env!("CARGO_BIN_EXE_edithelp")).unwrap();
    for n in 0..usize::from(ico[4]) {
        let e = &ico[6 + n * 16..22 + n * 16];
        let num = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap()) as usize;
        let pic = &ico[num(12)..num(12) + num(8)];
        // Its first line of pixels may be empty, so compare all of it.
        assert!(memchr(&exe, pic), "the {} pixel picture is missing", e[0]);
    }
}
#[cfg(windows)]
fn memchr(all: &[u8], part: &[u8]) -> bool {
    all.windows(16).enumerate().any(|(i, w)| w == &part[..16] && all[i..].starts_with(part))
}

/// How far each picture of a clip has moved from the one before, across, in points.
fn movement(p: &mut Project, frames: usize) -> Vec<f64> {
    let mut r = Renderer::new(360, 640);
    let rows: Vec<Vec<f64>> = (0..frames).map(|n| {
        let f = r.frame(p, n as f64 / 30.0);
        (60..300).map(|x| (300..340).map(|y| f64::from(f.at(x, y)[1])).sum::<f64>() / 40.0).collect()
    }).collect();
    rows.windows(2).map(|w| {
        let (mut top, mut low) = (0.0, 0.0);
        for x in 1..w[0].len() - 1 { let g = (w[0][x + 1] - w[0][x - 1]) / 2.0; top += g * (w[1][x] - w[0][x]); low += g * g; }
        -top / low
    }).collect()
}

#[test]
fn shaky_hands_are_steadied_and_slow_motion_never_repeats_a_picture() {
    let path = DIR.join("shaky.mp4");
    // A soft pattern, filmed by somebody walking slowly to the side with a trembling hand.
    let ok = ffmpeg().args(["-y", "-f", "lavfi", "-i", "nullsrc=s=460x740:r=30:d=3,format=gray,geq=lum='128+50*sin(X*0.09)*cos(Y*0.07)+45*sin(X*0.031+Y*0.043)',loop=1:1:0", "-vf",
        "scale=1840:2960:flags=bicubic,crop=1440:2560:x='150+n*1.2+7*sin(n*2.1)+5*sin(n*1.3)':y='200+6*sin(n*1.7)',scale=360:640:flags=area,format=yuv420p", "-c:v", "libx264", "-qp", "8"]).arg(&path).status().unwrap().success();
    assert!(ok);
    let mut p = Project::new("t", Shape::Tall);
    clip(&mut p, "shaky.mp4");
    let uneven = |v: &[f64]| (v.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
    let before = uneven(&movement(&mut p, 80));
    let make = |c: &mut Clip| {
        c.smooth = Some(Smooth::default());
        let job = edithelp::smooth::Job { path: c.path.clone(), hdr: false, source_len: c.source_len, from: c.from, to: c.to, speed: c.speed, w: 360, h: 640 };
        c.smooth = Some(edithelp::smooth::prepare(&job, &DIR.join("smooth"), &AtomicBool::new(false), |_| {}).unwrap());
        assert!(c.flowing().is_some());
    };
    make(&mut p.clips[0]);
    let after = uneven(&movement(&mut p, 80));
    assert!(before > 1.0 && after < before / 5.0, "{before:.2} became {after:.2}");
    p.clips[0].speed = 0.5;
    assert!(p.clips[0].flowing().is_none(), "made for another speed");
    make(&mut p.clips[0]);
    let mut r = Renderer::new(360, 640);
    let all: Vec<_> = (10..100).map(|n| r.frame(&p, f64::from(n) / 30.0)).collect();
    for w in all.windows(2) {
        let d = w[0].data.iter().zip(&w[1].data).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / w[0].data.len() as f64;
        assert!(d > 0.02, "a picture came twice");
    }
}
