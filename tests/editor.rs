//! Drives the real interface without a window: clicks, drags, typing and dropped files.

use edithelp::app::*;
use edithelp::media::{self, ffmpeg};
use edithelp::project::*;
use rune::{Env, Key, KeyEvent, Runtime};
use std::path::PathBuf;
use std::sync::LazyLock;

static DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("editor");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let make = |name: &str, args: &[&str]| assert!(ffmpeg().arg("-y").args(args).arg(d.join(name)).status().unwrap().success());
    make("Holiday.mp4", &["-f", "lavfi", "-i", "testsrc2=s=360x640:r=30:d=6", "-f", "lavfi", "-i", "aevalsrc='0.35*sin(2*PI*220*t)*(lt(t,2)+gt(t,4))':s=48000:d=6", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"]);
    make("Beach.png", &["-f", "lavfi", "-i", "color=c=0x2060c0:s=300x400", "-frames:v", "1"]);
    std::fs::write(d.join("notes.txt"), "not a video").unwrap();
    d
});

struct Ui { rt: Runtime<Ed> }

impl Ui {
    fn new(name: &str) -> Ui {
        let data = DIR.join(format!("data-{name}"));
        let mut ui = Ui { rt: edithelp::spec().with_init(move || Ed::new(false, data)).headless_runtime((1320.0, 860.0), Env::new(false, 1.0)) };
        ui.frames(3);
        ui
    }
    fn editing(name: &str) -> Ui {
        let mut ui = Ui::new(name);
        ui.click("new-Reel or Short");
        ui.drop(&["Holiday.mp4", "Beach.png"]);
        ui
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.rt.invalidate();
            self.rt.frame(1.0 / 30.0);
        }
    }
    fn at(&mut self, key: &str) -> (f32, f32) { self.rt.find(key).unwrap_or_else(|| panic!("nothing called {key:?} is on screen")) }
    fn click(&mut self, key: &str) {
        let (x, y) = self.at(key);
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frames(3);
    }
    fn drag(&mut self, key: &str, dx: f32, dy: f32) {
        let (x, y) = self.at(key);
        self.rt.pointer_down(x, y);
        for i in 1..=6 { let k = i as f32 / 6.0; self.rt.pointer_move(x + dx * k, y + dy * k); self.frames(1); }
        self.rt.pointer_up(x + dx, y + dy);
        self.frames(3);
    }
    fn key(&mut self, k: Key) {
        self.rt.key(KeyEvent::from(k));
        self.frames(2);
    }
    fn drop(&mut self, names: &[&str]) {
        let v: Vec<PathBuf> = names.iter().map(|n| DIR.join(n)).collect();
        self.rt.drop_files(v, Some((660.0, 300.0)));
        self.frames(4);
    }
    fn p(&self) -> &Project { &self.rt.state.project }
    fn note(&self) -> &str { self.rt.state.note.as_ref().map_or("", |n| n.0.as_str()) }
}

#[test]
fn from_an_empty_start_to_a_finished_file() {
    let mut ui = Ui::editing("whole");
    assert_eq!(ui.p().clips.len(), 2);
    assert!((ui.p().len() - 9.0).abs() < 0.1);
    ui.click("tab-Moments");
    ui.click("moment-Big laugh");
    assert_eq!((ui.p().moments.len(), ui.p().sounds.len(), ui.p().words.len()), (1, 1, 1));
    ui.click("save");
    ui.click("quality-Small file");
    let to = DIR.join("finished");
    ui.rt.state.export_to(to.clone());
    ui.frames(3);
    let to = to.with_extension("mp4");
    assert_eq!(ui.rt.state.saving, Some(Saving::Done(to.clone())));
    let i = media::probe(&to).unwrap();
    assert_eq!((i.width, i.height, i.has_audio), (720, 1280, true));
    assert!((i.len - ui.p().len()).abs() < 0.1);
    ui.click("save-done");
    assert!(ui.rt.state.saving.is_none());
}

#[test]
fn cutting_and_deleting_the_middle_then_undoing() {
    let mut ui = Ui::editing("cut");
    let start = ui.p().clone();
    ui.rt.state.seek(2.0);
    ui.click("tool-Cut");
    ui.rt.state.seek(4.0);
    ui.click("tool-Cut");
    assert_eq!(ui.p().clips.len(), 4);
    let middle = ui.p().clips[1].id;
    ui.click(&format!("clip-{middle}"));
    ui.click("tool-Delete");
    assert_eq!(ui.p().clips.len(), 3);
    assert!((ui.p().len() - 7.0).abs() < 0.1);
    for _ in 0..3 { ui.click("tool-Undo"); }
    assert_eq!(*ui.p(), start);
}

#[test]
fn dragging_a_clip_changes_the_order_and_its_edge_changes_its_length() {
    let mut ui = Ui::editing("drag");
    let (a, b) = (ui.p().clips[0].id, ui.p().clips[1].id);
    ui.drag(&format!("clip-{b}"), -900.0, 0.0);
    assert_eq!(ui.p().clips.iter().map(|c| c.id).collect::<Vec<_>>(), [b, a]);
    ui.click(&format!("clip-{a}"));
    let zoom = ui.rt.state.zoom;
    ui.drag(&format!("edge-{a}-right"), -2.0 * zoom, 0.0);
    let c = ui.p().clips.iter().find(|c| c.id == a).unwrap();
    assert!((c.len() - 4.0).abs() < 0.1, "{}", c.len());
    ui.click("tool-Undo");
    let c = ui.p().clips.iter().find(|c| c.id == a).unwrap();
    assert!((c.len() - 6.0).abs() < 0.1, "one drag is one undo step");
}

#[test]
fn words_can_be_added_typed_moved_and_styled() {
    let mut ui = Ui::editing("words");
    ui.click("tab-Words");
    ui.click("style-Meme");
    let id = ui.p().words[0].id;
    assert_eq!(ui.p().words[0].style, "Meme");
    ui.click("words");
    ui.key(Key::Command('a'));
    for c in ["C", "a", "k", "e"] { ui.key(Key::Text(c.into())); }
    assert_eq!(ui.p().words[0].text, "Cake");
    ui.click("anim-Typewriter");
    assert_eq!(ui.p().words[0].anim, "Typewriter");
    ui.rt.state.seek(1.5);
    ui.frames(2);
    let y = ui.p().words[0].y;
    ui.drag(&format!("box-{id}"), 0.0, 120.0);
    assert!(ui.p().words[0].y > y + 0.15, "{} to {}", y, ui.p().words[0].y);
    assert_eq!(ui.p().words[0].x, 0.5, "it sticks to the middle");
}

#[test]
fn sounds_are_found_added_and_dragged() {
    let mut ui = Ui::editing("sounds");
    ui.click("tab-Sounds");
    ui.click("search");
    for c in "laugh".chars() { ui.key(Key::Text(c.to_string())); }
    ui.rt.state.seek(1.0);
    ui.click("sound-Big laugh-add");
    let id = ui.p().sounds[0].id;
    assert!((ui.p().sounds[0].start - 1.0).abs() < 0.01);
    let zoom = ui.rt.state.zoom;
    ui.drag(&format!("item-{id}"), 1.6 * zoom, 0.0);
    assert!((ui.p().sounds[0].start - 2.6).abs() < 0.06, "{}", ui.p().sounds[0].start);
}

#[test]
fn effects_and_joins_apply_to_the_clip_that_was_clicked() {
    let mut ui = Ui::editing("fx");
    let b = ui.p().clips[1].id;
    ui.click(&format!("clip-{b}"));
    ui.click("tab-Effects");
    ui.click("pick-fx:Dreamy glow");
    assert_eq!((ui.p().clips[0].fx.as_str(), ui.p().clips[1].fx.as_str()), ("", "Dreamy glow"));
    ui.rt.state.fx_tab = FxTab::Between;
    ui.frames(3);
    ui.click("pick-cut:Slide left");
    assert_eq!(ui.p().clips[1].transition, "Slide left");
    let t = ui.rt.state.player.time();
    assert!(t > 6.0 && t < 6.5, "it shows the join: {t}");
}

#[test]
fn pauses_go_with_one_click_and_captions_follow_the_talking() {
    let mut ui = Ui::editing("pauses");
    ui.rt.state.captions = rune::TextEdit::new("hello everyone welcome back to my kitchen\ntoday we make a mango cake");
    ui.rt.state.add_captions();
    ui.frames(2);
    let w = &ui.p().words;
    assert!(w.len() >= 3 && w.iter().all(|w| w.caption));
    assert!(w.iter().all(|w| !(w.start > 2.3 && w.start < 3.8)), "none start in the silence: {:?}", w.iter().map(|w| w.start).collect::<Vec<_>>());
    let a = ui.p().clips[0].id;
    ui.click(&format!("clip-{a}"));
    ui.click("pauses");
    assert_eq!(ui.p().clips.len(), 3, "{}", ui.note());
    assert!(ui.p().len() < 7.6);
}

#[test]
fn an_end_card_goes_last_and_a_freeze_goes_in_where_the_line_is() {
    let mut ui = Ui::editing("cards");
    ui.rt.state.seek(3.0);
    ui.click("tab-Add");
    ui.click("card-The end");
    assert_eq!(ui.p().clips.len(), 3);
    assert!((ui.p().clip_start(2) - 9.0).abs() < 0.1 && (ui.p().words[0].start - 9.1).abs() < 0.1);
    ui.rt.state.seek(1.0);
    ui.click("tool-Freeze");
    assert_eq!(ui.p().clips.len(), 5);
    assert!((ui.p().words[0].start - 10.6).abs() < 0.1, "the card's words moved with it: {}", ui.p().words[0].start);
}

#[test]
fn wrong_files_and_empty_projects_get_a_plain_explanation() {
    let mut ui = Ui::new("wrong");
    ui.click("new-YouTube video");
    ui.click("tab-Moments");
    ui.click("moment-Fail");
    assert!(ui.note().contains("Add a video"), "{}", ui.note());
    ui.drop(&["notes.txt", "Holiday.mp4"]);
    assert!(ui.note().contains("notes.txt"), "{}", ui.note());
    assert_eq!(ui.p().clips.len(), 1, "the good file still went in");
}

#[test]
fn work_is_saved_and_can_be_carried_on_with() {
    let mut ui = Ui::editing("save");
    ui.click("tool-All my videos");
    assert!(ui.rt.state.home);
    assert_eq!(ui.rt.state.recents.len(), 1);
    ui.click("recent-0");
    assert_eq!(ui.p().clips.len(), 2);
}

/// Stands in for yt-dlp: answers like it, and hands over a file made here.
#[cfg(unix)]
fn pretend_youtube(ui: &Ui, licence: &str) {
    use std::os::unix::fs::PermissionsExt;
    let t = ui.rt.state.data.join("tools");
    std::fs::create_dir_all(&t).unwrap();
    let clip = DIR.join("Holiday.mp4");
    let script = format!(r#"#!/bin/sh
printf '%s\n' "$*" >> '{log}'
case "$*" in
  *--print*) echo '{{"title":"Cat: 100% funny","channel":"Cat Person","duration":90,"license":{licence},"is_live":false}}';;
  *) while [ $# -gt 0 ]; do [ "$1" = -P ] && d="$2"; [ "$1" = -x ] && a=1; shift; done
     if [ "$a" ]; then '{ff}' -v error -y -i '{clip}' -t 3 -vn "$d/clip.m4a"; else cp '{clip}' "$d/clip.mp4"; fi;;
esac
"#, log = t.join("log").display(), clip = clip.display(), ff = media::installed("ffmpeg").unwrap().display());
    for (n, s) in [("yt-dlp", script.as_str()), ("deno", "#!/bin/sh\n")] {
        std::fs::write(t.join(n), s).unwrap();
        std::fs::set_permissions(t.join(n), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_clip_and_a_sound_come_in_from_a_youtube_link() {
    let mut ui = Ui::editing("tube");
    pretend_youtube(&ui, r#""Creative Commons Attribution license (reuse allowed)""#);
    ui.click("tab-Add");
    ui.click("tube-open");
    ui.click("tube-link");
    for c in "https://youtu.be/abcdefghijk?t=12".chars() { ui.key(Key::Text(c.to_string())); }
    ui.click("tube-find");
    assert_eq!(ui.rt.state.tube.error, None);
    assert_eq!((ui.rt.state.tube.from, ui.rt.state.tube.to), (12.0, 27.0));
    ui.click("tube-clip");
    assert_eq!(ui.p().clips.len(), 3, "{:?}", ui.rt.state.tube.error);
    assert!(ui.p().clips[2].name().starts_with("Cat 100 funny"));
    assert!(ui.rt.state.tube.pick.is_none(), "the window closes by itself");
    ui.click("tab-Sounds");
    ui.click("tube-again-part");
    ui.click("tube-sound");
    assert_eq!(ui.p().sounds.len(), 1, "{:?}", ui.rt.state.tube.error);
    assert_eq!(edithelp::export::credits(ui.p()), "\"Cat: 100% funny\" by Cat Person, CC BY, https://youtu.be/abcdefghijk");
    let log = std::fs::read_to_string(ui.rt.state.data.join("tools/log")).unwrap();
    assert!(log.contains("*12.00-27.00"), "only that part was asked for: {log}");
}

#[cfg(unix)]
#[test]
fn a_youtube_video_that_is_found_never_ends_a_recording() {
    let mut ui = Ui::editing("tube-take");
    pretend_youtube(&ui, "null");
    rune::FakeMicrophone::sine(220.0, 0.5).install();
    ui.click("tool-Record");
    ui.frames(120);
    assert!(ui.rt.state.player.playing());
    ui.rt.state.tube.link = rune::TextEdit::new("https://youtu.be/abcdefghijk");
    ui.rt.state.tube_look();
    ui.frames(5);
    assert!(ui.rt.state.tube.video.is_some() && ui.rt.state.tube.pick.is_none());
    assert!(ui.rt.state.take.is_some() && ui.rt.state.player.playing(), "still recording");
    ui.click("record-stop");
    ui.rt.state.go_home();
    ui.rt.state.tube_look();
    assert!(ui.rt.state.tube.video.is_some() && ui.rt.state.tube.pick.is_none(), "nor does it open over the first screen");
}

#[test]
fn a_clip_without_pauses_leaves_the_edit_before_alone() {
    let mut ui = Ui::editing("flows");
    let talk = DIR.join("Talk.mov");
    assert!(ffmpeg().args(["-y", "-f", "lavfi", "-i", "testsrc2=s=360x640:r=30:d=3", "-f", "lavfi", "-i", "sine=f=220:d=3", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]).arg(&talk).status().unwrap().success());
    ui.rt.state.import(vec![talk], None, false);
    let id = ui.p().clips.last().unwrap().id;
    ui.rt.state.add_words("Keep me", "Bold", 0.5);
    let before = ui.p().clone();
    ui.rt.state.select(Some((edithelp::app::Kind::Clip, id)));
    ui.rt.state.remove_pauses();
    assert_eq!(ui.p(), &before);
}

#[cfg(unix)]
#[test]
fn mistakes_with_youtube_links_are_explained() {
    let mut ui = Ui::editing("tube-wrong");
    pretend_youtube(&ui, "null");
    ui.rt.state.tube.link = rune::TextEdit::new("https://example.com/watch?v=abcdefghijk");
    ui.rt.state.tube_look();
    assert!(ui.rt.state.tube.error.as_ref().unwrap().contains("Copy link"));
    ui.rt.state.tube.link = rune::TextEdit::new("https://youtu.be/abcdefghijk");
    ui.rt.state.tube_look();
    assert!(!ui.rt.state.tube.video.as_ref().unwrap().free);
}

/// A film to choose from, as if YouTube had answered. Its light copy is a file here.
fn watching(name: &str) -> Ui {
    let mut ui = Ui::editing(name);
    let film = DIR.join(format!("{name}.mp4"));
    assert!(ffmpeg().args(["-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=10:d=200", "-f", "lavfi", "-i", "sine=d=200", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"]).arg(&film).status().unwrap().success());
    ui.rt.state.tube.to = 15.0;
    ui.rt.state.tube_show(edithelp::youtube::Video { id: "abcdefghijk".into(), title: "Film".into(), secs: 200.0, aspect: 16.0 / 9.0, stream: Some(film.to_string_lossy().into_owned()), ..Default::default() });
    ui.frames(3);
    ui
}

#[test]
fn a_part_of_a_youtube_video_is_chosen_by_looking() {
    let mut ui = watching("choose");
    let part = |ui: &Ui| (ui.rt.state.tube.from, ui.rt.state.tube.to);
    let at = |ui: &Ui| ui.rt.state.tube.pick.as_ref().unwrap().at;
    assert_eq!(ui.rt.state.tube.pictures.len(), 24, "with no sheets, pictures come from the light copy");
    assert!(ui.rt.state.tube.pick.as_ref().unwrap().picture().is_some(), "it can be watched");

    // The middle of the whole video: the part goes there and keeps its length.
    ui.click("tube-all");
    let (a, b) = part(&ui);
    assert!((a - 100.0).abs() < 1.0 && (b - a - 15.0).abs() < 1e-6, "{a} {b}");
    assert!((at(&ui) - a).abs() < 1e-6);

    // Pulling an end changes only that end, and shows the moment being cut at.
    ui.drag("tube-right", 60.0, 0.0);
    let (a2, b2) = part(&ui);
    assert!(a2 == a && b2 > b + 1.0 && (at(&ui) - b2).abs() < 1e-6, "{a2} {b2}");
    ui.drag("tube-left", -4000.0, 0.0);
    let (a3, b3) = part(&ui);
    assert!(b3 == b2 && a3 < a && a3 >= 0.0, "{a3} {b3}");
    ui.drag("tube-left", 4000.0, 0.0);
    assert!((part(&ui).1 - part(&ui).0 - 0.5).abs() < 1e-6, "never shorter than half a second");

    // Marking while watching.
    ui.rt.state.tube_seek(150.0);
    ui.click("tube-start");
    assert_eq!(part(&ui), (150.0, 165.0), "an end before the start moves along");
    ui.key(Key::Right);
    ui.key(Key::Right);
    ui.click("tube-end");
    assert_eq!(part(&ui), (150.0, 152.0));

    ui.click("tube-play");
    assert!(ui.rt.state.tube.playing());
    ui.key(Key::Text(" ".into()));
    assert!(!ui.rt.state.tube.playing() && !ui.rt.state.player.playing(), "space is for this window, not the video behind it");
    ui.key(Key::Escape);
    assert!(ui.rt.state.tube.pick.is_none());
    assert_eq!(ui.p().clips.len(), 2);
}

#[test]
fn without_anything_to_watch_a_part_can_still_be_chosen() {
    let mut ui = Ui::editing("blind");
    ui.rt.state.tube.to = 15.0;
    ui.rt.state.tube_show(edithelp::youtube::Video { id: "abcdefghijk".into(), title: "Film".into(), secs: 3000.0, aspect: 1.0, ..Default::default() });
    ui.frames(3);
    assert!(ui.rt.find("tube-play").is_none() && ui.rt.find("tube-clip").is_some());
    ui.drag("tube-right", 100.0, 0.0);
    assert!(ui.rt.state.tube.to > 16.0);
}

/// The Mac draws its close, minimise and zoom buttons over the app.
#[cfg(target_os = "macos")]
#[test]
fn nothing_hides_under_the_mac_window_buttons() {
    let ui = Ui::editing("buttons");
    let edge = rune::Chrome::DEFAULT.titlebar_inset();
    let (x, _) = ui.rt.find("tool-All my videos").unwrap();
    assert!(edge > 50.0 && x - 18.0 > edge, "{x} {edge}");
}

#[test]
fn a_saved_video_is_only_deleted_after_saying_yes_and_older_ones_can_be_reached() {
    let mut ui = Ui::editing("delete");
    ui.rt.state.go_home();
    ui.frames(2);
    let file = ui.rt.state.recents[0].path.clone();
    let clip = Project::load(&file).unwrap().clips[0].path.clone();
    ui.click("delete-0");
    ui.click("delete-no");
    assert!(ui.rt.state.deleting.is_none() && ui.rt.take_trash_requests().is_empty(), "keeping it does nothing");
    ui.click("delete-0");
    ui.click("delete-yes");
    let asked = ui.rt.take_trash_requests();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].paths, [file.clone()], "only the project goes, never the clips");
    std::fs::remove_file(&file).unwrap(); // what the system does
    assert!(ui.rt.complete_trash(asked[0].id, Ok(())));
    ui.frames(3);
    assert!(ui.rt.state.recents.is_empty() && clip.is_file());
    assert!(ui.note().contains("still where they were"), "{}", ui.note());

    for n in 0..14 { Project::new(format!("Video {n}"), Shape::Tall).save(&file.with_file_name(format!("v{n}.json"))).unwrap(); }
    ui.rt.state.go_home();
    ui.frames(2);
    assert_eq!(ui.rt.state.recents.len(), 12);
    ui.rt.state.list_more();
    ui.frames(2);
    assert_eq!(ui.rt.state.recents.len(), 14);
}

#[test]
fn a_voice_is_recorded_over_the_video_and_lands_where_the_line_was() {
    let mut ui = Ui::editing("voice");
    rune::FakeMicrophone::sine(220.0, 0.5).install();
    ui.rt.state.seek(1.0);
    ui.click("tool-Record");
    ui.frames(30);
    assert!(ui.rt.state.take.as_ref().unwrap().count(ui.rt.state.now()).is_some(), "3, 2, 1 comes first");
    ui.key(Key::Text("s".into()));
    assert_eq!(ui.p().clips.len(), 2, "nothing else can happen meanwhile");
    ui.frames(75);
    assert!(ui.rt.state.player.playing(), "then the video plays");
    ui.frames(60);
    ui.click("record-stop");
    let v = ui.p().sounds.last().unwrap().clone();
    assert_eq!(v.kind, SoundKind::Voice);
    assert!((v.start - 1.0).abs() < 0.05 && v.from > 2.5 && (v.from + v.len - v.source_len).abs() < 0.01 && (2.2..3.0).contains(&v.len), "{v:?}");
    let heard = media::decode_audio(std::path::Path::new(&v.source), v.from, 1.0, 1.0);
    assert!(heard.iter().any(|s| s.abs() > 0.2), "the voice is really in the file");
    assert!(!ui.rt.state.player.playing());

    // Throwing one away leaves no file and no change.
    let files = || std::fs::read_dir(DIR.join("data-voice/voice")).unwrap().count();
    let (n, before) = (files(), ui.p().clone());
    ui.click("tool-Record");
    ui.frames(110);
    ui.click("record-cancel");
    assert_eq!((files(), ui.p()), (n, &before));
}

#[test]
fn a_microphone_that_is_not_allowed_is_explained() {
    let mut ui = Ui::editing("no-mic");
    rune::FakeMicrophone::silence().permission(rune::MicPermission::Denied).install();
    ui.click("tool-Record");
    ui.frames(5);
    assert!(ui.rt.state.take.is_none() && ui.note().contains("Microphone"), "{}", ui.note());
    assert!(ui.p().sounds.is_empty());
}

#[test]
fn a_background_goes_and_comes_back_with_undo() {
    let mut ui = Ui::editing("cutout");
    let id = ui.p().clips[1].id;
    ui.rt.state.select(Some((Kind::Clip, id)));
    ui.frames(3);
    ui.click("cut-out");
    ui.frames(45);
    let c = ui.p().clips[1].clone();
    assert!(c.cut.as_ref().is_some_and(|m| m.path.is_file()), "{:?} {}", c.cut, ui.note());
    ui.click("behind-Pink");
    assert_eq!(ui.p().clips[1].behind, Behind::Colour([248, 187, 208]));
    ui.click("cut-out");
    assert!(ui.p().clips[1].cut.is_none());
    ui.rt.state.undo();
    ui.frames(45);
    assert!(ui.p().clips[1].cut.as_ref().is_some_and(|m| m.path.is_file()));
}

#[test]
fn a_clip_is_made_smooth_and_undo_brings_it_back() {
    let mut ui = Ui::editing("smooth");
    let id = ui.p().clips.iter().find(|c| c.media == Media::Video).unwrap().id;
    let get = |ui: &Ui| ui.p().clips.iter().find(|c| c.id == id).unwrap().clone();
    ui.rt.state.select(Some((Kind::Clip, id)));
    ui.frames(3);
    ui.click("smooth");
    for _ in 0..40 { if get(&ui).flowing().is_some() { break; } ui.frames(30); }
    assert!(get(&ui).flowing().is_some_and(|s| s.path.is_file()), "{:?} {}", get(&ui).smooth, ui.note());
    ui.click("smooth");
    assert!(get(&ui).smooth.is_none());
    ui.rt.state.undo();
    ui.frames(3);
    assert!(get(&ui).flowing().is_some());
}

#[test]
fn clips_can_be_muted_one_at_a_time_or_all_together() {
    let mut ui = Ui::editing("mute");
    ui.drop(&["Holiday.mp4"]);
    let ids: Vec<u64> = ui.p().clips.iter().filter(|c| c.has_audio).map(|c| c.id).collect();
    assert_eq!(ids.len(), 2);
    let muted = |ui: &Ui| ui.p().clips.iter().filter(|c| c.has_audio).map(|c| c.mute).collect::<Vec<_>>();
    ui.rt.state.select(Some((Kind::Clip, ids[0])));
    ui.rt.state.clip(None, false, |c| c.volume = 1.4);
    ui.frames(3);
    ui.click("mute");
    assert_eq!(muted(&ui), [true, false]);
    assert_eq!(ui.p().clips[0].loudness(), 0.0);
    ui.click("mute");
    assert_eq!(ui.p().clips[0].loudness(), 1.4, "the old loudness comes back");
    ui.click("mute-every");
    assert_eq!(muted(&ui), [true, true]);
    ui.click("tab-Sounds");
    ui.click("mute-all");
    assert_eq!(muted(&ui), [false, false]);
    ui.click("mute-all");
    assert_eq!(muted(&ui), [true, true]);
    ui.rt.state.undo();
    assert_eq!(muted(&ui), [false, false], "one press of Undo is enough");
    assert!(ui.p().clips.iter().all(|c| c.has_audio || !c.mute), "photos are left alone");
}

#[test]
fn a_piece_kept_as_a_favourite_can_be_used_in_the_next_video() {
    let mut ui = Ui::editing("favourite");
    let id = ui.p().clips[0].id;
    ui.rt.state.select(Some((Kind::Clip, id)));
    ui.rt.state.clip(None, true, |c| { c.from = 1.0; c.to = 2.5; c.credit = "Thank Ann".into(); c.fx = "Blur".into(); });
    ui.frames(3);
    ui.click("star");
    assert_eq!(ui.rt.state.is_favourite(), Some(true));
    // Another part of the same file is another piece.
    ui.rt.state.clip(None, true, |c| c.to = 2.0);
    assert_eq!(ui.rt.state.is_favourite(), Some(false));

    // A new video, after closing and opening the app.
    let mut ui = Ui::new("favourite");
    assert_eq!(ui.rt.state.favourites.len(), 1);
    ui.click("new-YouTube video");
    ui.click("fav-0-add");
    let c = ui.p().clips[0].clone();
    assert_eq!((c.from, c.to, c.credit.as_str(), c.fx.as_str()), (1.0, 2.5, "Thank Ann", ""));
    assert_eq!(c.fit, Fit::Blur, "an upright clip in a wide video keeps its shape");
    ui.click("fav-0-add");
    assert!(ui.p().clips.len() == 2 && ui.p().clips[0].id != ui.p().clips[1].id);

    // Taking it out leaves the videos that use it alone.
    ui.click("fav-0-drop");
    assert_eq!((ui.rt.state.favourites.len(), ui.p().clips.len()), (0, 2));
    assert!(ui.rt.find("fav-0").is_none());
    assert_eq!(Ui::new("favourite").rt.state.favourites.len(), 0);
}

#[test]
fn a_sound_can_be_a_favourite_and_a_missing_file_is_explained() {
    let mut ui = Ui::editing("favourite-sound");
    let song = DIR.join("Song 0-50.m4a");
    assert!(ffmpeg().args(["-y", "-f", "lavfi", "-i", "sine=d=5"]).arg(&song).status().unwrap().success());
    ui.drop(&["Song 0-50.m4a"]);
    ui.click("star");
    assert_eq!((ui.rt.state.favourites.len(), ui.rt.state.favourites[0].name().as_str()), (1, "Song"));
    ui.click("tab-Sounds");
    ui.click("fav-0-add");
    assert_eq!(ui.p().sounds.len(), 2);
    // The app's own sounds are always there, so they have no star.
    ui.rt.state.add_builtin("Boing");
    ui.frames(3);
    assert!(ui.rt.find("star").is_none());
    std::fs::remove_file(&song).unwrap();
    ui.click("fav-0-add");
    assert!(ui.note().contains("isn't on this computer"), "{}", ui.note());
    assert_eq!(ui.p().sounds.len(), 3);
}
