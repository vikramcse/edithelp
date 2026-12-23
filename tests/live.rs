//! The parts that run on their own threads, on a real clock, with a silent sound device.

use edithelp::app::*;
use edithelp::media::ffmpeg;
use edithelp::project::*;
use rune::Env;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[test]
fn playing_keeps_time_and_the_picture_follows() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("live");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let clip = d.join("clip.mp4");
    assert!(ffmpeg().args(["-y", "-f", "lavfi", "-i", "testsrc2=s=720x1280:r=30:d=4", "-f", "lavfi", "-i", "sine=f=300:d=4", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"]).arg(&clip).status().unwrap().success());
    let data = d.join("data");
    let mut rt = edithelp::spec().with_init(move || Ed::new(true, data)).headless_runtime((1320.0, 860.0), Env::new(false, 1.0));
    let wait = |rt: &mut rune::Runtime<Ed>, what: &str, ok: &dyn Fn(&Ed) -> bool| {
        let t = Instant::now();
        while !ok(&rt.state) {
            assert!(t.elapsed() < Duration::from_secs(10), "waited too long for {what}");
            rt.frame(1.0 / 60.0);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    rt.frame(0.0);
    rt.state.create(Shape::Tall);
    rt.state.import(vec![clip], None, false);
    wait(&mut rt, "the clip to arrive", &|s| s.project.clips.len() == 1 && s.busy == 0);
    wait(&mut rt, "the first picture", &|s| s.player.pixels.size() == (540, 960));
    let look = |s: &Ed| s.player.pixels.with_rgba(|_, _, p| p.iter().step_by(97).map(|v| u64::from(*v)).sum::<u64>());
    let first = look(&rt.state);

    rt.state.toggle_play();
    let t = Instant::now();
    wait(&mut rt, "one second of playing", &|s| s.player.time() > 1.0);
    let took = t.elapsed().as_secs_f64();
    assert!((0.7..1.6).contains(&took), "one second took {took:.2}");
    assert_ne!(look(&rt.state), first, "the picture moved");
    wait(&mut rt, "it to stop at the end", &|s| !s.player.playing());
    assert!((rt.state.player.time() - rt.state.project.len()).abs() < 0.01);

    // Stopping a save half way leaves the app ready to go on.
    rt.state.export_to(d.join("half.mp4"));
    wait(&mut rt, "saving to begin", &|s| s.progress() > 0.02);
    rt.state.stop_save();
    wait(&mut rt, "saving to stop", &|s| s.saving.is_none());
    assert!(!d.join("half.mp4").exists());
}
