//! The real thing, over the internet: `cargo test --test youtube -- --ignored`. It fetches the
//! helper programs and a few seconds of a Creative Commons film.

use edithelp::{media, youtube};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[test]
#[ignore = "needs the internet"]
fn a_clip_and_its_sound_really_arrive() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("youtube");
    let _ = std::fs::remove_dir_all(d.join("clips"));
    let (tools, clips, go) = (d.join("tools"), d.join("clips"), AtomicBool::new(false));
    let v = youtube::look(&tools, "aqz-KE-bpKQ", &go).unwrap();
    assert!(youtube::ready(&tools) && v.free && v.by == "Blender" && v.secs > 600.0, "{v:?}");
    let (clip, sound) = std::thread::scope(|s| {
        let a = s.spawn(|| youtube::fetch(&tools, &clips, &v, 60.0, 66.0, false, &go));
        let b = s.spawn(|| youtube::fetch(&tools, &clips, &v, 60.0, 64.0, true, &go));
        (a.join().unwrap().unwrap(), b.join().unwrap().unwrap())
    });
    let i = media::probe(&clip).unwrap();
    assert!(i.has_audio && (i.width, i.height) == (1920, 1080) && (i.len - 6.0).abs() < 0.2, "{i:?}");
    let i = media::probe(&sound).unwrap();
    assert!(i.media.is_none() && i.has_audio && (i.len - 4.0).abs() < 0.2, "{i:?}");

    // Pressing Stop ends it quickly and leaves nothing half made.
    let stop = AtomicBool::new(false);
    let t = std::time::Instant::now();
    std::thread::scope(|s| {
        s.spawn(|| { std::thread::sleep(std::time::Duration::from_secs(4)); stop.store(true, Ordering::Relaxed); });
        assert_eq!(youtube::fetch(&tools, &clips, &v, 100.0, 160.0, false, &stop), Err(youtube::STOPPED.into()));
    });
    assert!(t.elapsed().as_secs() < 8);
    assert_eq!(std::fs::read_dir(clips.join(&v.id)).unwrap().count(), 2);
}
