//! Talks to the server the way an AI app does: messages in, messages out, real files.

use base64::Engine;
use edithelp::app::Ed;
use edithelp::media::{self, ffmpeg};
use edithelp::project::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

static DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mcp");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let make = |name: &str, args: &[&str]| assert!(ffmpeg().arg("-y").args(args).arg(d.join(name)).status().unwrap().success());
    // Talks for two seconds, is quiet for two, talks for two.
    make("Holiday.mp4", &["-f", "lavfi", "-i", "testsrc2=s=360x640:r=30:d=6", "-f", "lavfi", "-i", "aevalsrc='0.35*sin(2*PI*220*t)*(lt(t,2)+gt(t,4))':s=48000:d=6", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"]);
    make("Beach.png", &["-f", "lavfi", "-i", "color=c=0x2060c0:s=300x400", "-frames:v", "1"]);
    make("Voice.wav", &["-f", "lavfi", "-i", "sine=f=300:d=2"]);
    make("Story.wav", &["-f", "lavfi", "-i", "sine=f=300:d=45"]);
    // Talks all the way through, to the last sample.
    make("Talk.mov", &["-f", "lavfi", "-i", "testsrc2=s=360x640:r=30:d=3", "-f", "lavfi", "-i", "sine=f=220:d=3", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
    d
});
fn at(name: &str) -> String { DIR.join(name).to_string_lossy().into_owned() }

/// An AI app, joined to its own server with an empty data folder.
struct Ai { to: Option<std::io::PipeWriter>, from: BufReader<std::io::PipeReader>, data: PathBuf, last: u64, server: Option<std::thread::JoinHandle<()>> }

impl Ai {
    fn new(name: &str) -> Ai { Ai::patient(name, 45_000) }
    fn patient(name: &str, ms: u64) -> Ai {
        let data = DIR.join(format!("data-{name}"));
        let ((a, to), (from, b)) = (std::io::pipe().unwrap(), std::io::pipe().unwrap());
        let d = data.clone();
        let server = std::thread::spawn(move || edithelp::mcp::serve(BufReader::new(a), b, d, Duration::from_millis(ms)));
        Ai { to: Some(to), from: BufReader::new(from), data, last: 0, server: Some(server) }
    }
    fn say(&mut self, m: &Value) { writeln!(self.to.as_mut().unwrap(), "{m}").unwrap(); }
    fn hear(&mut self) -> Value {
        let mut l = String::new();
        self.from.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap_or_else(|_| panic!("not one JSON message a line: {l:?}"))
    }
    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.last += 1;
        let id = self.last;
        self.say(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let v = self.hear();
        assert_eq!(v["id"], id);
        v
    }
    fn call(&mut self, name: &str, args: Value) -> Value { self.ask("tools/call", json!({"name": name, "arguments": args}))["result"].clone() }
    /// Use a tool that should work.
    fn does(&mut self, name: &str, args: Value) -> Value {
        let v = self.call(name, args);
        assert_eq!(v["isError"], false, "{name}: {v}");
        serde_json::from_str(v["content"][0]["text"].as_str().unwrap()).unwrap_or(v)
    }
    /// Use a tool that should refuse, and give the reason.
    fn refused(&mut self, name: &str, args: Value) -> String {
        let v = self.call(name, args);
        assert_eq!(v["isError"], true, "{name} should refuse: {v}");
        v["content"][0]["text"].as_str().unwrap().to_owned()
    }
    /// A video called Trip with a talking clip of 6 seconds and a photo of 3.
    fn trip(name: &str) -> Ai {
        let mut ai = Ai::new(name);
        ai.does("create_video", json!({"name": "Trip", "shape": "tall"}));
        ai.does("add_media", json!({"video": "Trip", "files": [at("Holiday.mp4"), at("Beach.png")]}));
        ai
    }
    fn file(&self) -> PathBuf { self.data.join("projects/Trip.json") }
    fn saved(&self) -> Project { Project::load(&self.file()).unwrap() }
}

#[test]
fn old_and_new_ai_apps_are_both_understood() {
    let mut ai = Ai::new("hello");
    let v = ai.ask("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}))["result"].clone();
    assert_eq!((v["protocolVersion"].as_str(), v["serverInfo"]["name"].as_str()), (Some("2025-06-18"), Some("edithelp")));
    assert_eq!(ai.ask("initialize", json!({"protocolVersion": "1999-01-01"}))["result"]["protocolVersion"], "2025-11-25");
    ai.say(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!(ai.ask("ping", json!({}))["result"], json!({}), "and nothing was said to the notification");
    let old = ai.ask("tools/list", json!({}))["result"].clone();
    assert!(old.get("resultType").is_none());

    let meta = |v: &str| json!({"_meta": {"io.modelcontextprotocol/protocolVersion": v, "io.modelcontextprotocol/clientCapabilities": {}}});
    let v = ai.ask("server/discover", meta("2026-07-28"))["result"].clone();
    assert_eq!((v["supportedVersions"].clone(), v["resultType"].as_str(), v["cacheScope"].as_str()), (json!(["2026-07-28"]), Some("complete"), Some("public")));
    assert_eq!(ai.ask("tools/list", meta("2026-07-28"))["result"]["tools"], old["tools"]);
    assert_eq!(ai.ask("tools/list", meta("2031-01-01"))["error"]["code"], -32022);
    assert_eq!(ai.ask("tools/list", json!({"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}))["error"]["code"], -32602);
    assert_eq!(ai.ask("resources/list", json!({}))["error"]["code"], -32601);
    assert_eq!(ai.ask("tools/call", json!({"name": "format_disk"}))["error"]["code"], -32602);
    writeln!(ai.to.as_mut().unwrap(), "{{nonsense").unwrap();
    assert_eq!(ai.hear()["error"]["code"], -32700);

    // Closing the input is how an AI app says goodbye.
    ai.to = None;
    ai.server.take().unwrap().join().unwrap();
}

#[test]
fn every_tool_is_described_properly() {
    let mut ai = Ai::new("list");
    let v = ai.ask("tools/list", json!({}));
    for t in v["result"]["tools"].as_array().unwrap() {
        let s = &t["inputSchema"];
        assert!(t["description"].as_str().unwrap().len() > 15);
        for k in s["required"].as_array().unwrap() { assert!(s["properties"].get(k.as_str().unwrap()).is_some(), "{}: {k}", t["name"]); }
        assert_eq!(t["annotations"]["destructiveHint"], t["name"] == "export_video", "{}", t["name"]);
        for (k, p) in s["properties"].as_object().unwrap() { assert!(p["type"].is_string() && (p["description"].is_string() || p["type"] == "array"), "{}: {k}", t["name"]); }
    }
}

#[test]
fn from_nothing_to_a_finished_file() {
    let mut ai = Ai::trip("whole");
    let v = ai.does("get_video", json!({"video": "Trip"}));
    assert_eq!((v["clips"].as_array().unwrap().len(), v["size"].as_str()), (2, Some("1080x1920")));
    assert!((v["video_seconds"].as_f64().unwrap() - 9.0).abs() < 0.1);
    let photo = v["clips"][1]["id"].clone();
    ai.does("edit_clip", json!({"video": "Trip", "clips": [photo], "transition": "Fade", "look": "Warm", "seconds": 2}));
    ai.does("add_words", json!({"video": "Trip", "text": "Our trip", "at": 0.5, "seconds": 2, "style": "Comic", "y": 0.25}));
    ai.does("add_moment", json!({"video": "Trip", "moment": "Big laugh", "at": 3}));
    ai.does("add_sound", json!({"video": "Trip", "sound": "Chill beat", "volume": 0.3}));
    ai.does("add_media", json!({"video": "Trip", "files": [at("Voice.wav")], "at": 1, "sound_kind": "voice"}));
    ai.does("add_captions", json!({"video": "Trip", "lines": [{"text": "Hello there", "from": 0, "to": 1.5}, {"text": "Bye now", "from": 4.1, "to": 5.5}], "style": "Yellow box"}));

    let p = ai.saved();
    assert_eq!((p.clips[1].transition.as_str(), p.clips[1].look.as_str(), p.clips[1].len()), ("Fade", "Warm", 2.0));
    let title = p.words.iter().find(|w| w.text == "Our trip").unwrap();
    assert_eq!((title.style.as_str(), title.start, title.len, title.y), ("Comic", 0.5, 2.0, 0.25));
    assert!(p.words.iter().filter(|w| w.caption).all(|w| w.style == "Yellow box" && w.anim == "Highlight words"));
    let voice = p.sounds.iter().find(|s| s.kind == SoundKind::Voice).unwrap();
    assert_eq!((voice.name.as_str(), voice.start), ("Voice", 1.0));
    assert!(p.sounds.iter().filter(|s| s.kind == SoundKind::Music).all(|s| s.volume == 0.3));

    // What it is shown is what is in the video.
    let v = ai.call("look", json!({"video": "Trip", "times": [1, 7]}));
    let pic = base64::engine::general_purpose::STANDARD.decode(v["content"][1]["data"].as_str().unwrap()).unwrap();
    std::fs::write(DIR.join("look.jpg"), pic).unwrap();
    let i = media::probe(&DIR.join("look.jpg")).unwrap();
    assert_eq!((i.width, i.height, v["content"].as_array().unwrap().len()), (360, 640, 4));

    let to = at("trip-out.mp4");
    let _ = std::fs::remove_file(&to);
    let v = ai.does("export_video", json!({"video": "Trip", "path": to, "quality": "small"}));
    assert_eq!(v["file"], to);
    let i = media::probe(to.as_ref()).unwrap();
    assert_eq!((i.width, i.height, i.has_audio), (720, 1280, true));
    assert!((i.len - 8.0).abs() < 0.15, "{}", i.len);
    assert!(ai.refused("export_video", json!({"video": "Trip", "path": to})).contains("already exists"));
}

#[test]
fn only_files_it_made_itself_are_ever_replaced() {
    let mut ai = Ai::trip("replace");
    let own = |f: &str| std::fs::read(at(f)).unwrap();
    std::fs::copy(at("Talk.mov"), at("Wedding.mp4")).unwrap();
    for f in ["Wedding.mp4", "Holiday.mp4"] {
        let before = own(f);
        assert!(ai.refused("export_video", json!({"video": "Trip", "path": at(f), "replace": true})).contains("wasn't saved by this tool"));
        assert_eq!(own(f), before);
    }
    let _ = std::fs::remove_file(at("again.mp4"));
    let to = json!({"video": "Trip", "path": at("again.mp4"), "quality": "small", "replace": true});
    ai.does("export_video", to.clone());
    ai.does("add_words", json!({"video": "Trip", "text": "Better", "at": 0}));
    let before = own("again.mp4");
    ai.does("export_video", to.clone());
    assert!(own("again.mp4") != before);
    // Now it is a clip in another video, so it has to stay.
    ai.does("create_video", json!({"name": "Other", "shape": "tall"}));
    ai.does("add_media", json!({"video": "Other", "files": [at("again.mp4")]}));
    assert!(ai.refused("export_video", to.clone()).contains("used in a video"));
    ai.does("undo", json!({"video": "Other"}));
    // Somebody put another file there.
    std::fs::copy(at("Talk.mov"), at("again.mp4")).unwrap();
    assert!(ai.refused("export_video", to).contains("has changed since"));
}

#[test]
fn each_change_is_one_step_whatever_it_is() {
    let mut ai = Ai::trip("steps");
    ai.does("add_words", json!({"video": "Trip", "text": "Keep me", "at": 1}));
    ai.does("set_video", json!({"video": "Trip", "name": "Goa"}));
    ai.does("undo", json!({"video": "Trip"}));
    let p = ai.saved();
    assert_eq!((p.name.as_str(), p.words.len()), ("Trip", 1), "only the name goes back");

    ai.does("add_media", json!({"video": "Trip", "files": [at("Talk.mov")]}));
    let talk = ai.saved().clips[2].id;
    ai.does("add_words", json!({"video": "Trip", "text": "Me too", "at": 2}));
    let before = ai.saved();
    ai.does("remove_pauses", json!({"video": "Trip", "clips": [talk]}));
    assert_eq!(ai.saved(), before, "no pauses, no change");

    // Far more steps than are remembered.
    for i in 0..305 { let shape = if i % 2 == 0 { "wide" } else { "square" }; ai.does("set_video", json!({"video": "Trip", "shape": shape})); }
    let before = ai.saved();
    ai.does("add_words", json!({"video": "Trip", "text": "Big", "at": 1, "size": 2, "seconds": 1}));
    ai.does("undo", json!({"video": "Trip"}));
    assert_eq!(ai.saved().words, before.words);
}

#[test]
fn a_long_voice_is_loud_and_whole() {
    let mut ai = Ai::trip("story");
    let v = ai.does("add_media", json!({"video": "Trip", "files": [at("Story.wav")], "sound_kind": "voice"}));
    let s = &v["changed"][0];
    assert_eq!((s["sound_kind"].as_str(), s["volume"].as_f64(), s["seconds"].as_f64()), (Some("voice"), Some(1.0), Some(45.0)));
    ai.does("add_media", json!({"video": "Trip", "files": [at("Voice.wav")], "sound_kind": "music", "at": 8}));
    let s = ai.saved().sounds.last().unwrap().clone();
    assert!(s.volume == 0.5 && (s.start + s.len - 9.0).abs() < 0.05, "music is quiet and ends with the video: {s:?}");
}

#[test]
fn a_deleted_video_stays_deleted() {
    let mut ai = Ai::trip("deleted");
    ai.does("create_video", json!({"name": "My video 1", "shape": "tall"}));
    ai.does("add_media", json!({"video": "My video 1", "files": [at("Beach.png")]}));
    ai.does("set_video", json!({"video": "My video 1", "name": "Trip"}));
    std::fs::remove_file(ai.file()).unwrap();
    ai.does("add_words", json!({"video": "Trip", "text": "Hello", "at": 1}));
    assert!(!ai.file().exists());
    assert_eq!(Project::load(&ai.data.join("projects/My video 1.json")).unwrap().words.len(), 1);
}

#[test]
fn what_a_person_does_during_slow_work_is_kept_and_so_is_the_work() {
    drop(Ai::trip("during"));
    let mut ai = Ai::patient("during", 30);
    let mut app = Ed::new(false, ai.data.clone());
    app.open(&ai.file());
    let clip = app.project.clips[0].id;
    let v = ai.call("edit_clip", json!({"video": "Trip", "clips": [clip], "remove_background": true, "look": "Pop"}));
    assert!(v["content"][0]["text"].as_str().unwrap().contains("Still working"), "{v}");
    app.seek(1.0);
    app.add_words("Meanwhile", "Bold", 0.5);
    app.save();
    let v = loop {
        let v = ai.call("wait_for_work", json!({}));
        if !v["content"][0]["text"].as_str().unwrap().contains("Still working") { break v; }
    };
    assert_eq!(v["isError"], false, "{v}");
    let p = ai.saved();
    assert_eq!((p.words.len(), p.clips[0].look.as_str(), p.clips[0].cut.as_ref().is_some_and(|m| m.ready())), (1, "Pop", true));
}

#[test]
fn time_is_cut_where_it_was_asked_and_one_undo_brings_it_back() {
    let mut ai = Ai::trip("cut");
    let start = ai.saved();
    // Out of order and touching, all in the times of the video as it was.
    let v = ai.does("cut_out", json!({"video": "Trip", "parts": [{"from": 7, "to": 8}, {"from": 1, "to": 2}, {"from": 2, "to": 3}]}));
    assert_eq!(v["video_seconds"], 6.0);
    let p = ai.saved();
    let kept: Vec<(f64, f64)> = p.clips.iter().map(|c| ((c.from * 100.0).round() / 100.0, (c.to * 100.0).round() / 100.0)).collect();
    assert_eq!(kept, [(0.0, 1.0), (3.0, 6.0), (0.0, 1.0), (2.0, 3.0)]);
    ai.does("undo", json!({"video": "Trip"}));
    assert_eq!(ai.saved().clips, start.clips);
    ai.does("undo", json!({"video": "Trip", "redo": true}));
    assert_eq!(ai.saved().clips, p.clips);
    ai.does("undo", json!({"video": "Trip"}));

    let v = ai.does("remove_pauses", json!({"video": "Trip"}));
    let less = 9.0 - v["video_seconds"].as_f64().unwrap();
    assert!((1.3..2.1).contains(&less), "{v}");
    ai.does("undo", json!({"video": "Trip"}));

    let id = start.clips[0].id;
    ai.does("split", json!({"video": "Trip", "at": [2, 4]}));
    assert_eq!(ai.saved().clips.len(), 4);
    ai.does("move_clip", json!({"video": "Trip", "clip": id, "position": 4}));
    assert_eq!(ai.saved().clips[3].id, id);
    ai.does("remove", json!({"video": "Trip", "ids": [id]}));
    assert!((ai.saved().len() - 7.0).abs() < 0.05);
    let v = ai.does("freeze_frame", json!({"video": "Trip", "at": 1, "seconds": 2}));
    assert!((v["video_seconds"].as_f64().unwrap() - 9.0).abs() < 0.05, "{v}");
}

#[test]
fn mistakes_are_explained_and_change_nothing() {
    let mut ai = Ai::trip("wrong");
    let start = ai.saved();
    let (clip, photo) = (start.clips[0].id, start.clips[1].id);
    for (tool, args, why) in [
        ("get_video", json!({"video": "../../secrets"}), "no video called"),
        ("get_video", json!({}), "needs video"),
        ("add_words", json!({"video": "Trip", "text": "Hi", "at": 50}), "only 9 seconds"),
        ("add_words", json!({"video": "Trip", "text": "Hi", "at": 1, "font": "Arial"}), "doesn't take font"),
        ("add_words", json!({"video": "Trip", "text": "Hi", "at": 1, "colour": "red"}), "looks like #"),
        ("add_words", json!({"video": "Trip", "text": "Hi", "at": 1, "style": "Fancey"}), "Choose one of: Bold"),
        ("add_words", json!({"video": "Trip", "text": "Hi", "at": "1"}), "must be of type number"),
        ("add_media", json!({"video": "Trip", "files": ["Holiday.mp4"]}), "full path"),
        ("add_media", json!({"video": "Trip", "files": [at("Beach.png"), at("nowhere.mp4")]}), "no file at"),
        ("edit_clip", json!({"video": "Trip", "clips": [clip, 999], "speed": 2}), "no clip 999"),
        ("edit_clip", json!({"video": "Trip", "clips": [clip], "from": 5, "to": 5}), "too short"),
        ("edit_clip", json!({"video": "Trip", "clips": [clip, photo], "speed": 2}), "speed is for videos"),
        ("edit_clip", json!({"video": "Trip", "clips": [clip], "speed": 40}), "more than 4"),
        ("edit_clip", json!({"video": "Trip", "clips": [clip], "behind": "#ffffff"}), "remove_background"),
        ("edit_item", json!({"video": "Trip", "id": clip, "start": 1}), "edit_clip"),
        ("cut_out", json!({"video": "Trip", "parts": [{"from": 0, "to": 9}]}), "whole video"),
        ("remove", json!({"video": "Trip", "ids": [clip, 77]}), "id 77"),
        ("undo", json!({"video": "Trip", "redo": true}), "nothing to put back"),
        ("add_online_sound", json!({"video": "Trip", "url": "file:///etc/passwd"}), "isn't from search_sounds"),
        ("add_from_youtube", json!({"video": "Trip", "link": "https://example.com/watch?v=aqz-KE-bpKQ"}), "isn't a link"),
    ] {
        let said = ai.refused(tool, args.clone());
        assert!(said.contains(why), "{tool} {args}: {said}");
    }
    assert_eq!(ai.saved(), start);
}

#[test]
fn the_open_app_and_the_ai_see_each_others_changes() {
    let mut ai = Ai::trip("both");
    let mut app = Ed::new(false, ai.data.clone());
    app.tick(0.0);
    app.open(&ai.file());

    ai.does("add_words", json!({"video": "Trip", "text": "From the AI", "at": 1}));
    app.tick(2.0);
    assert!(app.project.words.iter().any(|w| w.text == "From the AI"));
    app.undo();
    assert!(app.project.words.is_empty(), "a person can undo what the AI did");
    app.redo();

    app.seek(4.0);
    app.add_words("From a person", "Bold", 0.5);
    app.tick(4.0);
    app.tick(6.0);
    let v = ai.does("get_video", json!({"video": "Trip"}));
    assert_eq!(v["words"].as_array().unwrap().len(), 2, "the AI sees what a person did");

    // Both at the same moment: both are kept, and Undo has the person's alone.
    ai.does("set_video", json!({"video": "Trip", "shape": "wide"}));
    app.seek(7.0);
    app.add_words("Lost?", "Bold", 0.5);
    app.save();
    assert_eq!((app.project.shape, app.project.words.len()), (Shape::Wide, 3));
    assert_eq!(ai.saved(), app.project);
    app.undo();
    assert!(app.project.shape == Shape::Tall && app.project.words.iter().any(|w| w.text == "Lost?"));
    app.save();

    // A last change on the way out, just after the AI made one.
    ai.does("set_video", json!({"video": "Trip", "name": "Goa"}));
    app.seek(8.0);
    app.add_words("Last", "Bold", 0.5);
    app.go_home();
    let p = ai.saved();
    assert!(p.name == "Goa" && p.words.iter().any(|w| w.text == "Last"));
    ai.does("create_video", json!({"name": "Second: one/two", "shape": "square"}));
    app.tick(20.0);
    assert_eq!(app.recents.len(), 2, "a new video shows up on the first screen");
    assert!(ai.data.join("projects/Second one two.json").is_file());
    let v = ai.does("create_video", json!({"name": "Trip", "shape": "tall"}));
    assert_eq!(v["video"], "Trip 2", "a name that is taken replaces nothing");
}

#[test]
fn slow_work_is_collected_later_and_can_be_stopped() {
    drop(Ai::trip("slow"));
    let mut ai = Ai::patient("slow", 30);
    let path = at("slow.mp4");
    let v = ai.call("export_video", json!({"video": "Trip", "path": path}));
    assert!(v["content"][0]["text"].as_str().unwrap().contains("Still working"), "{v}");
    let v = loop {
        let v = ai.call("wait_for_work", json!({}));
        if !v["content"][0]["text"].as_str().unwrap().contains("Still working") { break v; }
    };
    assert!(v["isError"] == false && v["content"][1]["text"].as_str().unwrap().contains("slow.mp4"), "{v}");
    assert!(ai.call("wait_for_work", json!({}))["content"][0]["text"].as_str().unwrap().contains("Nothing"));

    let path = at("stopped.mp4");
    ai.call("export_video", json!({"video": "Trip", "path": path}));
    let mut v = ai.call("wait_for_work", json!({"stop": true}));
    while v["content"][0]["text"].as_str().unwrap().contains("Still working") { v = ai.call("wait_for_work", json!({})); }
    assert_eq!((v["isError"].clone(), v["content"][1]["text"].as_str()), (json!(true), Some("Stopped.")));
    assert!(!DIR.join("stopped.mp4").exists());

    // Stopping covers what is still waiting its turn, too.
    for f in ["first.mp4", "second.mp4"] { let _ = std::fs::remove_file(at(f)); ai.call("export_video", json!({"video": "Trip", "path": at(f)})); }
    let mut v = ai.call("wait_for_work", json!({"stop": true}));
    while v["content"][0]["text"].as_str().unwrap().contains("Still working") { v = ai.call("wait_for_work", json!({})); }
    let said: Vec<&str> = v["content"].as_array().unwrap().iter().filter_map(|c| c["text"].as_str()).collect();
    assert_eq!(said, ["export_video:", "Stopped.", "export_video:", "Stopped."]);
    assert!(!DIR.join("first.mp4").exists() && !DIR.join("second.mp4").exists());

    // Cancelled: never answered, and what comes next still is.
    let mut ai = Ai::new("slow");
    ai.say(&json!({"jsonrpc": "2.0", "id": "x", "method": "tools/call", "params": {"name": "export_video", "arguments": {"video": "Trip", "path": path}}}));
    std::thread::sleep(Duration::from_millis(300));
    ai.say(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": "x"}}));
    ai.does("get_video", json!({"video": "Trip"}));
    assert!(!DIR.join("stopped.mp4").exists());
}

#[test]
fn taking_a_background_away_is_one_step() {
    let mut ai = Ai::trip("behind");
    let photo = ai.saved().clips[1].id;
    ai.does("edit_clip", json!({"video": "Trip", "clips": [photo], "remove_background": true, "behind": "#102030", "look": "Pop"}));
    let c = ai.saved().clips[1].clone();
    assert!(c.cut.as_ref().is_some_and(|m| m.ready() && m.path.is_file()));
    assert_eq!((c.behind, c.look.as_str()), (Behind::Colour([16, 32, 48]), "Pop"));
    ai.does("undo", json!({"video": "Trip"}));
    let c = ai.saved().clips[1].clone();
    assert!(c.cut.is_none() && c.look.is_empty());
}

#[test]
fn a_clip_is_made_smooth_in_one_step_and_words_take_a_colour() {
    let mut ai = Ai::trip("smooth");
    let (film, photo) = (ai.saved().clips[0].id, ai.saved().clips[1].id);
    ai.does("edit_clip", json!({"video": "Trip", "clips": [film], "to": 2.0, "speed": 0.5, "smooth": true}));
    let c = ai.saved().clips[0].clone();
    assert!(c.flowing().is_some_and(|s| s.path.is_file()), "{:?}", c.smooth);
    // Changing the speed makes another, without being asked.
    ai.does("edit_clip", json!({"video": "Trip", "clips": [film], "speed": 1.0}));
    let again = ai.saved().clips[0].clone();
    assert!(again.flowing().is_some_and(|s| Some(&s.path) != c.smooth.as_ref().map(|s| &s.path)));
    assert!(ai.call("edit_clip", json!({"video": "Trip", "clips": [photo], "smooth": true}))["isError"].as_bool().unwrap());
    assert!(ai.call("edit_clip", json!({"video": "Trip", "clips": [film], "smooth": true, "remove_background": true}))["isError"].as_bool().unwrap());
    ai.does("add_words", json!({"video": "Trip", "text": "Hi", "at": 0, "style": "Headline", "colour": "#ff9933"}));
    let w = ai.saved().words.last().unwrap().clone();
    assert_eq!(w.colour, Some([255, 153, 51]));
    ai.does("edit_item", json!({"video": "Trip", "id": w.id, "colour": "style"}));
    assert_eq!(ai.saved().words.last().unwrap().colour, None);
    assert!(ai.call("edit_item", json!({"video": "Trip", "id": w.id, "colour": "orange"}))["isError"].as_bool().unwrap());
}

#[test]
fn files_are_found_and_looked_at() {
    let mut ai = Ai::new("files");
    let v = ai.does("find_files", json!({"folder": DIR.to_string_lossy(), "name": "holi"}));
    assert_eq!((v["found"].as_u64(), v["files"][0]["kind"].as_str()), (Some(1), Some("video")));
    let v = ai.call("look_at_file", json!({"path": at("Holiday.mp4"), "times": [0, 5]}));
    let about: Value = serde_json::from_str(v["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((about["width"].as_u64(), about["talking"].as_array().unwrap().len()), (Some(360), 2));
    assert_eq!(v["content"].as_array().unwrap().iter().filter(|c| c["type"] == "image").count(), 2);
}
