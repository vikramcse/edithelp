//! Edithelp: a simple video editor.

pub mod media;
pub mod project;
pub mod render;
pub mod audio;
pub mod cutout;
pub mod smooth;
pub mod record;
pub mod sfx;
pub mod export;
pub mod mcp;
pub mod favourites;
pub mod online;
pub mod preview;
pub mod app;
pub mod ui;
pub mod update;
pub mod youtube;

use app::{Ed, data_dir};

/// The app, for `main` and for tests.
pub fn spec() -> rune::AppSpec<Ed> {
    rune::AppSpec {
        min_size: Some((1080.0, 700.0)),
        scenes: scenes::ALL,
        setup: Some(|s, waker| {
            let _ = s.waker.set(waker.clone());
            if s.live { s.updates = Some(update::Updates::start(&s.data, waker)); }
        }),
        poll: Some(|s, now, tx| {
            let changed = s.tick(now);
            if s.closing() { tx.quit(); }
            // Keep the playhead on screen while playing.
            if s.player.playing() && s.follow {
                let x = 16.0 + s.player.time() as f32 * s.zoom;
                if x > s.view_x + s.view_w - 60.0 || x < s.view_x {
                    tx.scroll_to("timeline", (x - 120.0).max(0.0), 0.0);
                }
            }
            // An AI app may be editing the same video.
            if s.live { tx.wake_after(std::time::Duration::from_secs(1)); }
            if s.restless() {
                tx.wake_after(std::time::Duration::from_millis(if s.player.playing() || s.tube.playing() { 33 } else { 150 }));
            }
            changed
        }),
        on_key: Some(ui::on_key),
        ..rune::AppSpec::new("Edithelp", (1320.0, 860.0), || Ed::new(!headless(), data_dir()), ui::view)
    }
}

/// Pictures and scripts run on a pretend clock, so everything must finish at once.
fn headless() -> bool {
    std::env::args().any(|a| ["--snap", "--tree", "--script", "--strip", "--video", "--list-scenes"].iter().any(|f| a.starts_with(f)))
}

pub mod scenes;
