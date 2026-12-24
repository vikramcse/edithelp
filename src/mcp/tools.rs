//! What an AI app can do. Each tool calls the same code as the buttons in the app, so both make the
//! same videos and follow the same rules.

use crate::app::{Ed, Kind, MOMENTS, cut_jobs, smooth_jobs, videos_dir};
use crate::audio::{self, Shelf};
use crate::cutout;
use crate::smooth;
use crate::export::{self, Quality};
use crate::favourites;
use crate::media::{self, Frame, Readers, Source, ffmpeg};
use crate::online::{self, Found};
use crate::project::*;
use crate::render::{MOTIONS, Renderer, color, fx, text, transition};
use crate::sfx;
use crate::youtube;
use base64::Engine;
use rune::TextEdit;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::SystemTime;

/// The answer to one call.
pub struct Reply { pub content: Vec<Value>, pub error: bool }

impl Reply {
    pub fn text(t: impl Into<String>) -> Reply { Reply { content: vec![json!({"type": "text", "text": t.into()})], error: false } }
    pub fn error(t: impl Into<String>) -> Reply { Reply { error: true, ..Reply::text(t) } }
    pub fn json(self) -> Value { json!({"content": self.content, "isError": self.error}) }
}

type Answer = Result<Reply, String>;
type Args = Map<String, Value>;

// ---- the list ----

/// Names from one of the effect lists, with "None" to take it off again.
fn names<T>(list: &[(&'static str, T)]) -> Vec<&'static str> { list.iter().map(|(n, _)| if n.is_empty() { "None" } else { n }).collect() }
fn unnamed(n: &str) -> String { if n == "None" { String::new() } else { n.to_owned() } }

fn num(about: &str, lo: f64, hi: f64) -> Value { json!({"type": "number", "minimum": lo, "maximum": hi, "description": about}) }
fn secs(about: &str) -> Value { json!({"type": "number", "minimum": 0, "description": about}) }
fn word(about: &str) -> Value { json!({"type": "string", "description": about}) }
fn yes(about: &str) -> Value { json!({"type": "boolean", "description": about}) }
fn one_of(about: &str, list: &[&str]) -> Value { json!({"type": "string", "enum": list, "description": about}) }
fn id(about: &str) -> Value { json!({"type": "integer", "description": about}) }
fn ids(about: &str) -> Value { json!({"type": "array", "items": {"type": "integer"}, "minItems": 1, "description": about}) }

/// Whether a tool only looks, changes something that undo brings back, reaches the internet, or
/// may replace a file for good. AI apps ask the person first about the last kind.
enum Does { Look, Change, LookOnline, ChangeOnline, Replace }

fn tool(name: &str, title: &str, about: &str, does: Does, must: &[&str], takes: Value) -> Value {
    let look = matches!(does, Does::Look | Does::LookOnline);
    json!({
        "name": name, "title": title, "description": about,
        "inputSchema": {"type": "object", "properties": takes, "required": must, "additionalProperties": false},
        "annotations": {"title": title, "readOnlyHint": look, "destructiveHint": matches!(does, Does::Replace), "openWorldHint": matches!(does, Does::LookOnline | Does::ChangeOnline)},
    })
}

pub fn list() -> &'static [Value] {
    static LIST: std::sync::LazyLock<Vec<Value>> = std::sync::LazyLock::new(make_list);
    &LIST
}

fn make_list() -> Vec<Value> {
    use Does::*;
    let video = || word("The video, as named by list_videos or create_video.");
    let styles: Vec<&str> = text::STYLES.iter().map(|s| s.name).collect();
    let style = || one_of("Lettering. Sticker is for a single emoji, shown large.", &styles);
    let animation = || one_of("How the words move.", &names(text::ANIMS));
    let moments: Vec<&str> = MOMENTS.iter().map(|m| m.0).collect();
    let moments_about: Vec<String> = MOMENTS.iter().map(|m| format!("{}: {}", m.0, m.2)).collect();
    let sounds: Vec<&str> = sfx::BUILTINS.iter().map(|b| b.name).collect();
    let music: Vec<&str> = sfx::BUILTINS.iter().filter(|b| b.group == "Music").map(|b| b.name).collect();
    let across = || num("Middle of it, from 0 (left) to 1 (right).", 0.0, 1.0);
    let down = || num("Middle of it, from 0 (top) to 1 (bottom). Phone apps cover the top 0.1 and bottom 0.2 of tall videos with buttons.", 0.0, 1.0);

    vec![
        tool("list_videos", "List videos", "The videos saved in Edithelp, newest first.", Look, &[], json!({})),
        tool("find_files", "Find media files", "Videos, photos and sounds on this computer, newest first. Looks in the usual folders (Movies or Videos, Downloads, Desktop, Pictures) unless given one.", Look, &[], json!({
            "folder": word("A full path."), "name": word("Only files with this in the name."),
        })),
        tool("look_at_file", "Look at a file", "What a video, photo or sound file is, with pictures from it and, when it has sound, the parts where somebody talks. Use it to pick parts before adding them.", Look, &["path"], json!({
            "path": word("A full path."),
            "times": {"type": "array", "items": {"type": "number", "minimum": 0}, "minItems": 1, "maxItems": 12, "description": "Seconds in the file to show. Left out: spread evenly."},
        })),
        tool("create_video", "Create a video", "Start a new, empty video.", Change, &["name", "shape"], json!({
            "name": word("What to call it."),
            "shape": one_of("tall (1080x1920) for Reels, TikTok and Shorts, wide (1920x1080) for YouTube, square (1080x1080) for posts.", &["tall", "wide", "square"]),
        })),
        tool("get_video", "Get a video", "Everything in a video: clips in order, words, sounds, moments and overlays, with their ids, times and settings. Settings at their usual value are left out.", Look, &["video"], json!({"video": video()})),
        tool("set_video", "Rename or reshape", "Change a video's name or shape.", Change, &["video"], json!({
            "video": video(), "name": word("A new name."), "shape": one_of("A new shape.", &["tall", "wide", "square"]),
        })),
        tool("look", "Look at the video", "Pictures of the finished video at chosen moments, exactly as it will be saved. Check your work with this.", Look, &["video"], json!({
            "video": video(),
            "times": {"type": "array", "items": {"type": "number", "minimum": 0}, "minItems": 1, "maxItems": 12, "description": "Seconds to show. Left out: 6 spread evenly."},
        })),
        tool("find_talking", "Find talking", "The parts of the video where somebody talks, in seconds. It hears that there is speech, not the words.", Look, &["video"], json!({"video": video()})),

        tool("add_media", "Add files", "Add videos, photos or sounds from this computer. Videos and photos become clips, one after another; a photo lasts 3 seconds and slowly zooms in, which edit_clip can change. Sideways footage in a tall video gets blurred edges instead of being cropped.", Change, &["video", "files"], json!({
            "video": video(),
            "files": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 100, "description": "Full paths, in the order wanted."},
            "position": {"type": "integer", "minimum": 1, "description": "Where the first new clip goes; 1 is the start. Left out: at the end."},
            "on_top": yes("Show it on top of the clips, as a smaller picture, instead of making it a clip."),
            "at": secs("When something on top, or a sound, starts. Left out: 0."),
            "sound_kind": one_of("What a sound file is. Music gets quieter by itself when somebody talks. Left out: music if it is longer than 20 seconds.", &["effect", "music", "voice"]),
        })),
        tool("add_from_youtube", "Add from YouTube", "Bring in part of a YouTube video, up to 10 minutes, or only its sound. Only for videos the person made or has permission to use; the answer says who owns it. The first time takes a few minutes to get ready.", ChangeOnline, &["video", "link"], json!({
            "video": video(), "link": word("A link to one YouTube video."),
            "from": secs("Start, in seconds of the YouTube video."), "to": secs("End, in seconds of the YouTube video."),
            "sound_only": yes("Bring in the sound without the picture."),
            "position": {"type": "integer", "minimum": 1, "description": "Where the clip goes; 1 is the start. Left out: at the end."},
            "at": secs("When the sound starts, for sound_only."),
        })),
        tool("edit_clip", "Change clips", "Change one or more clips. Only what is given changes.", Change, &["video", "clips"], json!({
            "video": video(), "clips": ids("Clip ids."),
            "from": secs("Trim: where the clip starts, in seconds of its source file. One clip at a time."),
            "to": secs("Trim: where the clip ends, in seconds of its source file. One clip at a time."),
            "seconds": num("How long a photo is shown.", 0.1, 600.0),
            "speed": num("1 is normal, 2 is twice as fast. Voices keep their pitch.", 0.25, 4.0),
            "volume": num("Loudness of the clip's own sound; 1 is as recorded.", 0.0, 2.0),
            "mute": yes("Silence the clip's own sound."),
            "fit": one_of("fill crops to fill the frame, blur shows all of it over a blurred copy, black over black.", &["fill", "blur", "black"]),
            "turn": {"type": "integer", "enum": [0, 90, 180, 270], "description": "Degrees clockwise."},
            "flip": yes("Mirror it left to right."),
            "look": one_of("Colours.", &names(color::LOOKS)),
            "effect": one_of("An effect over the whole clip.", &names(fx::FX)),
            "movement": one_of("Movement over the whole clip.", &names(MOTIONS)),
            "transition": one_of("How this clip arrives from the one before. Does nothing on the first clip.", &names(transition::TRANSITIONS)),
            "transition_seconds": num("How long arriving takes; 0.5 is usual.", 0.15, 2.0),
            "brightness": num("0 is unchanged.", -1.0, 1.0), "contrast": num("0 is unchanged.", -1.0, 1.0),
            "colour": num("How strong colours are; 0 is unchanged, -1 is grey.", -1.0, 1.0), "warmth": num("0 is unchanged, above is warmer.", -1.0, 1.0),
            "smooth": yes("Steady shaky, hand-held footage, and make slow motion flow by drawing the pictures in between. Use it for hand-held clips and whenever speed isn't 1. Slow: several times as long as the clip. Can't be used together with remove_background."),
            "remove_background": yes("Keep only the people, without needing a green screen. Slow: roughly as long as the clip or more."),
            "behind": word("What shows behind the people once the background is removed: blur, a colour like #f5e8d0, or the full path of a photo."),
        })),
        tool("split", "Cut clips in two", "Cut the clip showing at each time in two, without removing anything.", Change, &["video", "at"], json!({
            "video": video(), "at": {"type": "array", "items": {"type": "number", "minimum": 0}, "minItems": 1, "description": "Seconds in the video."},
        })),
        tool("cut_out", "Cut out parts", "Remove stretches of time from the video and close the gaps. All times are as the video is now, before any of them are removed.", Change, &["video", "parts"], json!({
            "video": video(),
            "parts": {"type": "array", "minItems": 1, "items": {"type": "object", "properties": {"from": secs("Start."), "to": secs("End.")}, "required": ["from", "to"], "additionalProperties": false}},
        })),
        tool("remove_pauses", "Remove pauses", "Cut out the parts of clips where nobody talks. Good for somebody speaking to the camera; it also removes quiet shots, so leave out clips that are meant to be quiet.", Change, &["video"], json!({
            "video": video(), "clips": ids("Clip ids. Left out: every clip with sound."),
        })),
        tool("move_clip", "Move a clip", "Change the order of the clips.", Change, &["video", "clip", "position"], json!({
            "video": video(), "clip": id("Clip id."), "position": {"type": "integer", "minimum": 1, "description": "1 is the start."},
        })),
        tool("freeze_frame", "Freeze a moment", "Hold the picture still at a moment, then carry on. Makes the video longer.", Change, &["video", "at"], json!({
            "video": video(), "at": secs("Seconds in the video."), "seconds": num("How long to hold it; 1.5 is usual.", 0.1, 60.0),
        })),
        tool("duplicate", "Copy", "Copy a clip or item, placing the copy right after it.", Change, &["video", "id"], json!({"video": video(), "id": id("Any id from get_video.")})),
        tool("remove", "Remove", "Take clips, words, sounds, moments or overlays out of the video. Removing a clip closes the gap.", Change, &["video", "ids"], json!({"video": video(), "ids": ids("Any ids from get_video.")})),

        tool("add_words", "Add words", "Put words or an emoji on the video.", Change, &["video", "text", "at"], json!({
            "video": video(), "text": word("What it says. Short lines read best; start a new line where one should break."), "at": secs("When it appears."),
            "seconds": num("How long it stays; 3 is usual.", 0.2, 600.0), "style": style(), "animation": animation(),
            "x": across(), "y": down(), "size": num("1 is usual.", 0.4, 3.0), "colour": word("Colour of the letters, like #ff9933. Left out: the style's own."),
        })),
        tool("add_captions", "Add captions", "Show what is said as captions, replacing any there already. Give lines when you know the timing. Give text when you only know the words: they are spread over the parts where somebody talks. Never guess what is said.", Change, &["video"], json!({
            "video": video(), "text": word("Everything that is said, in order."),
            "lines": {"type": "array", "minItems": 1, "items": {"type": "object", "properties": {"text": word("About five words at most."), "from": secs("Start."), "to": secs("End.")}, "required": ["text", "from", "to"], "additionalProperties": false}},
            "style": style(), "animation": animation(), "y": down(), "size": num("1 is usual.", 0.4, 3.0),
        })),
        tool("add_moment", "Add a moment", &format!("Add a ready-made moment: movement, effect, sound and words together, as separate items that can each be changed or removed; the sound may last longer than the rest. {}.", moments_about.join(". ")), Change, &["video", "moment", "at"], json!({
            "video": video(), "moment": one_of("Which one.", &moments), "at": secs("When it happens."),
        })),
        tool("add_sound", "Add a built-in sound", &format!("Add a sound that comes with the app. {} are music: they start at 0, repeat to cover the video and get quieter when somebody talks.", music.join(", ")), Change, &["video", "sound"], json!({
            "video": video(), "sound": one_of("Which one.", &sounds), "at": secs("When it starts. Left out: 0."), "volume": num("1 is usual, 0.5 for music.", 0.0, 2.0),
        })),
        tool("search_sounds", "Search for sounds", "Search free sound libraries online. Everything found may be used; a credit is kept with those whose maker asks for one.", LookOnline, &["words"], json!({"words": word("What it sounds like, such as baby laughing.")})),
        tool("add_online_sound", "Add a found sound", "Download a sound from search_sounds and add it.", ChangeOnline, &["video", "url"], json!({
            "video": video(), "url": word("The url search_sounds gave."), "at": secs("When it starts. Left out: 0. Sounds over 20 seconds are music and start at 0."), "volume": num("1 is usual, 0.5 for music.", 0.0, 2.0),
        })),
        tool("add_end_card", "Add an end card", "Add a black card with words and a dramatic sound at the end, such as The end or To be continued.", Change, &["video", "text"], json!({"video": video(), "text": word("What it says.")})),
        tool("edit_item", "Change an item", "Change words, a sound, a moment or an overlay. Only what is given changes. Every kind takes start and seconds. Words also take text, style, animation, colour, x, y and size (all but text change every caption when it is one). Sounds take volume, from, sound_kind and only_while_editing. Moments take look, effect and movement. Overlays take x, y, size, round, green_screen and remove_background.", Change, &["video", "id"], json!({
            "video": video(), "id": id("The item's id."), "start": secs("When it starts."), "seconds": num("How long it lasts.", 0.1, 3600.0),
            "text": word("What it says."), "style": style(), "animation": animation(), "colour": word("Colour of the letters, like #ff9933, or style for the style's own."), "x": across(), "y": down(),
            "size": num("Words: 1 is usual, up to 3. Overlays: width as a share of the frame.", 0.1, 3.0),
            "volume": num("Loudness; 1 is as recorded.", 0.0, 2.0), "from": secs("Skip this much of the start of the sound file."),
            "sound_kind": one_of("Music gets quieter when somebody talks.", &["effect", "music", "voice"]),
            "only_while_editing": yes("Leave this song out of the finished file, to add it in Instagram or TikTok instead."),
            "look": one_of("Colours.", &names(color::LOOKS)), "effect": one_of("An effect.", &names(fx::FX)), "movement": one_of("Movement.", &names(MOTIONS)),
            "round": yes("Make it a circle."), "green_screen": yes("Remove a green background."), "remove_background": yes("Keep only the people. Slow."),
        })),
        tool("undo", "Undo", "Take back the last change to a video, whoever made it, or put it back again. Goes back as far as this connection has seen.", Change, &["video"], json!({"video": video(), "redo": yes("Put back what was undone.")})),
        tool("export_video", "Save the finished video", "Make the finished MP4. Answers with the file, any credits to paste in the post, and advice.", Replace, &["video"], json!({
            "video": video(), "path": word("Full path for the file. Left out: the Movies or Videos folder, named after the video."),
            "quality": one_of("best is 1080p; small is 720p, for WhatsApp and slow internet.", &["best", "small"]),
            "replace": yes("Replace a file that this tool saved before. No other file is ever replaced."),
        })),
        tool(super::WAIT, "Wait for slow work", "Get the result of something that was still working when it answered.", Look, &[], json!({"stop": yes("Stop the work instead of waiting for it.")})),
    ]
}

// ---- checking what was asked ----

/// See that a value is what the list says. The error tells the AI how to put it right.
fn check(rule: &Value, v: &Value, name: &str) -> Result<(), String> {
    let right = match rule["type"].as_str().unwrap_or_default() {
        "string" => v.is_string(),
        "number" => v.is_number(),
        "integer" => v.as_f64().is_some_and(|n| n.fract() == 0.0 && n >= 0.0),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        _ => v.is_object(),
    };
    if !right { return Err(format!("{name} must be of type {}.", rule["type"].as_str().unwrap_or("object"))); }
    if let Some(list) = rule["enum"].as_array() && !list.iter().any(|x| x == v || (x.is_number() && x.as_f64() == v.as_f64())) {
        let all: Vec<String> = list.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned)).collect();
        return Err(format!("{name} can't be {v}. Choose one of: {}.", all.join(", ")));
    }
    if let Some(n) = v.as_f64() {
        if rule["minimum"].as_f64().is_some_and(|m| n < m) { return Err(format!("{name} can't be less than {}.", rule["minimum"])); }
        if rule["maximum"].as_f64().is_some_and(|m| n > m) { return Err(format!("{name} can't be more than {}.", rule["maximum"])); }
    }
    if let Some(items) = v.as_array() {
        if rule["minItems"].as_u64().is_some_and(|m| (items.len() as u64) < m) { return Err(format!("{name} is empty.")); }
        if rule["maxItems"].as_u64().is_some_and(|m| items.len() as u64 > m) { return Err(format!("{name} takes at most {}.", rule["maxItems"])); }
        for (i, x) in items.iter().enumerate() { check(&rule["items"], x, &format!("{name}[{i}]"))?; }
    }
    if let Some(o) = v.as_object() {
        for k in rule["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !o.contains_key(k) { return Err(format!("{name} needs {k}.")); }
        }
        for (k, x) in o {
            let Some(r) = rule["properties"].get(k) else { return Err(format!("{name} doesn't take {k}.")) };
            check(r, x, k)?;
        }
    }
    Ok(())
}

fn str_of<'a>(a: &'a Args, k: &str) -> Option<&'a str> { a.get(k)?.as_str() }
fn f(a: &Args, k: &str) -> Option<f64> { a.get(k)?.as_f64() }
fn f32_of(a: &Args, k: &str) -> Option<f32> { f(a, k).map(|v| v as f32) }
fn on(a: &Args, k: &str) -> Option<bool> { a.get(k)?.as_bool() }
fn whole(v: &Value) -> u64 { v.as_f64().unwrap_or(0.0) as u64 }
fn many(a: &Args, k: &str) -> Option<Vec<u64>> { Some(a.get(k)?.as_array()?.iter().map(whole).collect()) }
fn times(a: &Args, k: &str) -> Option<Vec<f64>> { Some(a.get(k)?.as_array()?.iter().filter_map(Value::as_f64).collect()) }

fn shape_of(a: &Args) -> Option<Shape> { Some(match str_of(a, "shape")? { "wide" => Shape::Wide, "square" => Shape::Square, _ => Shape::Tall }) }
fn shape_name(s: Shape) -> &'static str { match s { Shape::Tall => "tall", Shape::Wide => "wide", Shape::Square => "square" } }
fn kind_of(a: &Args) -> Option<SoundKind> { Some(match str_of(a, "sound_kind")? { "music" => SoundKind::Music, "voice" => SoundKind::Voice, _ => SoundKind::Effect }) }
fn kind_name(k: SoundKind) -> &'static str { match k { SoundKind::Effect => "effect", SoundKind::Music => "music", SoundKind::Voice => "voice" } }

/// A path must be whole: this program's own folder means nothing to anybody.
fn full(path: &str) -> Result<PathBuf, String> {
    let p = match path.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(path),
    };
    if p.is_absolute() { Ok(p) } else { Err(format!("\"{path}\" isn't a full path.")) }
}
fn home() -> PathBuf { std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default() }
fn file(path: &str) -> Result<PathBuf, String> {
    let p = full(path)?;
    if p.is_file() { Ok(p) } else { Err(format!("There is no file at \"{path}\", or it can't be read.")) }
}

fn need_clips(p: &Project) -> Result<(), String> { if p.is_empty() { Err("This video has no clips yet. Add some with add_media first.".into()) } else { Ok(()) } }
/// A moment that is really in the video.
fn moment(p: &Project, t: f64) -> Result<f64, String> {
    need_clips(p)?;
    if t > p.len() + 0.05 { Err(format!("The video is only {} seconds long.", r(p.len()))) } else { Ok(t.min(p.len())) }
}
fn need_clip(p: &Project, id: u64) -> Result<(), String> { p.clip_index(id).map(|_| ()).ok_or_else(|| format!("There is no clip {id}. See get_video for the ids.")) }

// ---- describing a video ----

/// To a thousandth, so answers stay short.
fn r(v: f64) -> f64 { (v * 1000.0).round() / 1000.0 + 0.0 }

/// Everything in the video as the AI sees it, by id.
fn views(p: &Project) -> Vec<(u64, Value)> {
    let mut all = Vec::new();
    let mut start = 0.0;
    for (i, c) in p.clips.iter().enumerate() {
        let mut v = json!({"id": c.id, "type": "clip", "position": i + 1, "start": r(start), "end": r(start + c.len()), "file": c.path, "media": if c.media == Media::Photo { "photo" } else { "video" }});
        if c.media == Media::Video { v["from"] = r(c.from).into(); v["to"] = r(c.to).into(); v["source_seconds"] = r(c.source_len).into(); v["has_sound"] = c.has_audio.into(); }
        if !c.path.is_file() { v["missing"] = true.into(); }
        let usual = Clip::default();
        let mut set = |k: &str, on: bool, x: Value| if on { v[k] = x; };
        set("speed", c.speed != 1.0, r(c.speed).into());
        set("volume", c.volume != 1.0, r(c.volume.into()).into());
        set("mute", c.mute, true.into());
        set("fit", c.fit != Fit::Fill, match c.fit { Fit::Blur => "blur", _ => "black" }.into());
        set("turn", c.turn % 4 != 0, (u32::from(c.turn % 4) * 90).into());
        set("flip", c.flip, true.into());
        for (k, x) in [("look", &c.look), ("effect", &c.fx), ("movement", &c.motion), ("transition", &c.transition)] { set(k, !x.is_empty(), x.as_str().into()); }
        set("transition_seconds", !c.transition.is_empty(), r(c.transition_len).into());
        for (k, x, u) in [("brightness", c.bright, usual.bright), ("contrast", c.contrast, usual.contrast), ("colour", c.colour, usual.colour), ("warmth", c.warmth, usual.warmth)] { set(k, x != u, r(x.into()).into()); }
        set("remove_background", c.cut.is_some(), true.into());
        set("smooth", c.smooth.is_some(), true.into());
        set("behind", c.cut.is_some(), match &c.behind { Behind::Blur => "blur".into(), Behind::Colour([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}").into(), Behind::Photo { path, .. } => json!(path) });
        all.push((c.id, v));
        start += c.len();
    }
    for w in &p.words {
        let mut v = json!({"id": w.id, "type": if w.caption { "caption" } else { "words" }, "text": w.text, "start": r(w.start), "seconds": r(w.len), "style": w.style, "x": r(w.x.into()), "y": r(w.y.into()), "size": r(w.size.into())});
        if !w.anim.is_empty() { v["animation"] = w.anim.as_str().into(); }
        if let Some([r, g, b]) = w.colour { v["colour"] = format!("#{r:02x}{g:02x}{b:02x}").into(); }
        all.push((w.id, v));
    }
    for s in &p.sounds {
        let mut v = json!({"id": s.id, "type": "sound", "name": s.name, "sound_kind": kind_name(s.kind), "start": r(s.start), "seconds": r(s.len), "volume": r(s.volume.into())});
        if s.from > 0.0 { v["from"] = r(s.from).into(); }
        if !s.source.starts_with("builtin:") { v["file"] = s.source.as_str().into(); }
        if s.guide_only { v["only_while_editing"] = true.into(); }
        all.push((s.id, v));
    }
    for m in &p.moments {
        let mut v = json!({"id": m.id, "type": "moment", "name": m.name, "start": r(m.start), "seconds": r(m.len)});
        for (k, x) in [("look", &m.look), ("effect", &m.fx), ("movement", &m.motion)] { if !x.is_empty() { v[k] = x.as_str().into(); } }
        all.push((m.id, v));
    }
    for o in &p.overlays {
        let mut v = json!({"id": o.id, "type": "overlay", "file": o.path, "start": r(o.start), "seconds": r(o.len), "x": r(o.x.into()), "y": r(o.y.into()), "size": r(o.scale.into())});
        for (k, x) in [("round", o.round), ("green_screen", o.green), ("remove_background", o.cut.is_some())] { if x { v[k] = true.into(); } }
        all.push((o.id, v));
    }
    all
}

/// What an edit did, so the video needn't be read again after each one.
fn changes(before: &[(u64, Value)], p: &Project, said: Option<String>, warning: Option<String>) -> Reply {
    const MOST: usize = 40;
    let after = views(p);
    let old: HashMap<u64, &Value> = before.iter().map(|(id, v)| (*id, v)).collect();
    let mut changed: Vec<&Value> = after.iter().filter(|(id, v)| old.get(id) != Some(&v)).map(|(_, v)| v).collect();
    let removed: Vec<u64> = before.iter().map(|b| b.0).filter(|id| !after.iter().any(|a| a.0 == *id)).collect();
    let more = changed.len().saturating_sub(MOST);
    changed.truncate(MOST);
    let mut v = json!({"video_seconds": r(p.len()), "changed": changed});
    if !removed.is_empty() { v["removed"] = json!(removed); }
    if more > 0 { v["more"] = format!("{more} other items changed too. See get_video.").into(); }
    if let Some(s) = said { v["note"] = s.into(); }
    if let Some(w) = warning { v["warning"] = w.into(); }
    Reply::text(v.to_string())
}

// ---- pictures ----

fn jpeg(f: &Frame) -> Option<Value> {
    let mut child = ffmpeg().args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", f.w, f.h), "-i", "-", "-frames:v", "1", "-c:v", "mjpeg", "-q:v", "4", "-f", "image2pipe", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let mut pipe = child.stdin.take()?;
    // One picture is read whole before any of the JPEG is written, so this can't get stuck.
    pipe.write_all(&f.data).ok()?;
    drop(pipe);
    let mut out = Vec::new();
    child.stdout.take()?.read_to_end(&mut out).ok()?;
    let _ = child.wait();
    (!out.is_empty()).then(|| json!({"type": "image", "mimeType": "image/jpeg", "data": base64::engine::general_purpose::STANDARD.encode(out)}))
}

/// Smaller when there are many, so a look doesn't fill the AI's memory.
fn long_side(n: usize) -> f64 { if n <= 4 { 640.0 } else { 448.0 } }
fn spread(len: f64, n: usize) -> Vec<f64> { (0..n).map(|i| (i as f64 + 0.5) * len / n as f64).collect() }

fn pictures(times: &[f64], mut draw: impl FnMut(f64) -> Frame) -> Result<Vec<Value>, String> {
    let mut all = Vec::new();
    for t in times {
        all.push(json!({"type": "text", "text": format!("At {} s:", r(*t))}));
        all.push(jpeg(&draw(*t)).ok_or("The picture couldn't be made. The video tools (FFmpeg) may be missing.")?);
    }
    Ok(all)
}

const VIDEOS: &[&str] = &["mp4", "mov", "m4v", "mkv", "webm", "avi", "mts", "3gp"];
const PHOTOS: &[&str] = &["jpg", "jpeg", "png", "heic", "heif", "webp", "gif", "bmp", "tif", "tiff"];
const SOUNDS: &[&str] = &["mp3", "wav", "m4a", "aac", "ogg", "opus", "flac", "aif", "aiff"];

fn gather(dir: &Path, deep: u8, name: &str, all: &mut Vec<(SystemTime, PathBuf, &'static str, u64)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, n) = (e.path(), e.file_name().to_string_lossy().to_lowercase());
        if n.starts_with('.') { continue; }
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            // A folder with an ending is really an app or a library.
            if deep > 0 && ext.is_empty() { gather(&p, deep - 1, name, all); }
            continue;
        }
        let what = if VIDEOS.contains(&&*ext) { "video" } else if PHOTOS.contains(&&*ext) { "photo" } else if SOUNDS.contains(&&*ext) { "sound" } else { continue };
        if !n.contains(name) { continue; }
        if let Ok(m) = p.metadata() { all.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), p, what, m.len())); }
    }
}

// ---- doing it ----

pub struct Tools {
    data: PathBuf,
    /// Videos worked on so far, each with its own undo.
    open: HashMap<PathBuf, Ed>,
    /// What searches found, by address. Nothing else can be downloaded.
    found: HashMap<String, Found>,
    with: With,
}

/// How slow work says how far it is, and is stopped.
struct With { data: PathBuf, progress: Arc<AtomicU32>, stop: Arc<AtomicBool> }

impl With {
    fn show(&self, v: f32) { self.progress.store((v * 1000.0) as u32, Ordering::SeqCst); }

    /// Find the people for everything in `p` whose background is still to be removed.
    fn masks(&self, p: &Project) -> Result<Vec<(u64, Mask)>, String> {
        let jobs: Vec<_> = cut_jobs(p).collect();
        let n = jobs.len() as f32;
        jobs.iter().enumerate().map(|(i, (id, j))| {
            cutout::prepare(j, &self.data.join("cutouts"), &self.stop, |v| self.show((i as f32 + v) / n)).map(|m| (*id, m))
        }).collect()
    }

    /// Steadied copies for every clip in `p` that is to be smooth.
    fn flows(&self, p: &Project) -> Result<Vec<(u64, Smooth)>, String> {
        let jobs: Vec<_> = smooth_jobs(p).collect();
        let n = jobs.len() as f32;
        jobs.iter().enumerate().map(|(i, (id, j))| {
            smooth::prepare(j, &self.data.join("smooth"), &self.stop, |v| self.show((i as f32 + v) / n)).map(|s| (*id, s))
        }).collect()
    }

    /// Make a change in one step, with any slow work it needs done first.
    fn apply(&self, e: &mut Ed, plan: impl Fn(&mut Project)) -> Result<(), String> {
        let mut next = e.project.clone();
        plan(&mut next);
        let made = self.masks(&next)?;
        let flows = self.flows(&next)?;
        e.edit(None, |p| {
            plan(p);
            for (id, m) in &made {
                for c in p.clips.iter_mut().filter(|c| c.id == *id) { c.cut = Some(m.clone()); }
                for o in p.overlays.iter_mut().filter(|o| o.id == *id) { o.cut = Some(m.clone()); }
            }
            for (id, s) in &flows { for c in p.clips.iter_mut().filter(|c| c.id == *id) { c.smooth = Some(s.clone()); } }
        });
        Ok(())
    }
}

impl Tools {
    pub fn new(data: PathBuf, progress: Arc<AtomicU32>, stop: Arc<AtomicBool>) -> Tools {
        Tools { data: data.clone(), open: HashMap::new(), found: HashMap::new(), with: With { data, progress, stop } }
    }

    pub fn call(&mut self, name: &str, args: &Value) -> Reply {
        let Some(t) = list().iter().find(|t| t["name"] == *name) else { return Reply::error("Unknown tool.") };
        if let Err(e) = check(&t["inputSchema"], args, name) { return Reply::error(e); }
        let empty = Map::new();
        self.go(name, args.as_object().unwrap_or(&empty)).unwrap_or_else(Reply::error)
    }

    fn go(&mut self, name: &str, a: &Args) -> Answer {
        match name {
            "list_videos" => self.list_videos(),
            "find_files" => find_files(a),
            "look_at_file" => look_at_file(a),
            "create_video" => self.create(a),
            "search_sounds" => self.search(a),
            "get_video" => {
                let e = self.video(a)?;
                let p = &e.project;
                let pick = |kind: &[&str]| -> Vec<Value> { views(p).into_iter().map(|v| v.1).filter(|v| kind.contains(&v["type"].as_str().unwrap_or_default())).collect() };
                let (w, h) = p.shape.size();
                Ok(Reply::text(json!({
                    "video": a["video"], "name": p.name, "shape": shape_name(p.shape), "size": format!("{w}x{h}"), "video_seconds": r(p.len()),
                    "clips": pick(&["clip"]), "words": pick(&["words", "caption"]), "sounds": pick(&["sound"]), "moments": pick(&["moment"]), "overlays": pick(&["overlay"]),
                    "advice": export::advice(p),
                }).to_string()))
            }
            "look" => {
                let p = self.video(a)?.project.clone();
                need_clips(&p)?;
                let at = times(a, "times").unwrap_or_else(|| spread(p.len(), 6));
                for t in &at { moment(&p, *t)?; }
                let (w, h) = Renderer::preview_size(p.shape, long_side(at.len()));
                let mut draw = Renderer::new(w, h);
                Ok(Reply { content: pictures(&at, |t| draw.frame(&p, t.min(p.len() - FRAME)))?, error: false })
            }
            "find_talking" => {
                let mut p = self.video(a)?.project.clone();
                need_clips(&p)?;
                p.sounds.retain(|s| s.kind == SoundKind::Voice);
                let parts: Vec<[f64; 2]> = audio::talking(&Shelf::default().mix(&p, true), 0.0).iter().map(|x| [r(x.0), r(x.1)]).collect();
                Ok(Reply::text(json!({"video_seconds": r(p.len()), "talking": parts}).to_string()))
            }
            "export_video" => self.export(a),
            "add_online_sound" => {
                let url = str_of(a, "url").unwrap_or_default();
                let found = self.found.get(url).cloned().ok_or("That address isn't from search_sounds. Search first, then use a url it gives.")?;
                self.change(a, |e, a, _| {
                    let t = moment(&e.project, f(a, "at").unwrap_or(0.0))?;
                    let new = new_items(e, |e| { e.seek(t); e.fetch(&found, true); })?;
                    set_volume(e, a, &new);
                    Ok(())
                })
            }
            "undo" => self.undo(a),
            _ => self.change(a, |e, a, with| edit(name, e, a, with)),
        }
    }

    fn saved(&self) -> Vec<(SystemTime, PathBuf)> {
        let mut v: Vec<_> = std::fs::read_dir(self.data.join("projects")).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
        v.sort_by_key(|f| std::cmp::Reverse(f.0));
        v
    }

    fn list_videos(&self) -> Answer {
        let v: Vec<Value> = self.saved().into_iter().take(100).filter_map(|(_, f)| {
            let p = Project::load(&f).ok()?;
            Some(json!({"video": stem(&f), "name": p.name, "shape": shape_name(p.shape), "seconds": r(p.len()), "clips": p.clips.len()}))
        }).collect();
        Ok(Reply::text(json!({"videos": v}).to_string()))
    }

    fn create(&mut self, a: &Args) -> Answer {
        let name = str_of(a, "name").unwrap_or_default().trim();
        if name.is_empty() { return Err("The video needs a name.".into()); }
        let mut e = Ed::unseen(self.data.clone());
        e.create_named(name, shape_of(a).unwrap_or_default());
        e.save();
        if let Some((why, _)) = e.note { return Err(why); }
        let mut v = json!({"video": stem(&e.file), "name": e.project.name, "shape": shape_name(e.project.shape)});
        if stem(&e.file) != name { v["note"] = format!("Use \"{}\" for it here. There may be another video with that name already.", stem(&e.file)).into(); }
        self.open.insert(e.file.clone(), e);
        Ok(Reply::text(v.to_string()))
    }

    /// The video asked for, as it is on disk now.
    fn video(&mut self, a: &Args) -> Result<&mut Ed, String> {
        // One the person has deleted is gone here too.
        self.open.retain(|f, _| f.is_file());
        let want = str_of(a, "video").unwrap_or_default();
        let files: Vec<PathBuf> = self.saved().into_iter().map(|f| f.1).collect();
        // People say what the app shows, which is not always what the file is called.
        let path = files.iter().find(|f| stem(f) == want).cloned().or_else(|| {
            let mut same = files.iter().filter(|f| Project::load(f).is_ok_and(|p| p.name.trim().eq_ignore_ascii_case(want.trim())));
            let one = same.next()?;
            same.next().is_none().then(|| one.clone())
        }).ok_or_else(|| format!("There is no video called \"{want}\". See list_videos."))?;
        let e = match self.open.entry(path.clone()) {
            std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::hash_map::Entry::Vacant(v) => {
                let mut e = Ed::unseen(self.data.clone());
                e.open(&path);
                if e.file != path { return Err("That video couldn't be opened.".into()); }
                v.insert(e)
            }
        };
        e.follow_file();
        Ok(e)
    }

    /// Change a video: one step to undo however much happens, saved at once, and answered with
    /// what is different. All of it happens or none of it. When the person changed the video
    /// meanwhile, it is done again on what they made; slow work is kept, so that is quick.
    fn change(&mut self, a: &Args, f: impl Fn(&mut Ed, &Args, &With) -> Result<(), String>) -> Answer {
        for _ in 0..4 {
            let path = self.video(a)?.file.clone();
            // Taken out while in use, so that if the work crashes the next call opens it afresh.
            let mut e = self.open.remove(&path).ok_or("That video couldn't be opened.")?;
            e.note = None;
            let (start, history) = (e.project.clone(), std::mem::take(&mut e.history));
            let mut done = f(&mut e, a, &self.with);
            // A freeze or a copy of a clip without its background needs its own.
            if done.is_ok() && slow(&e.project) { done = self.with.apply(&mut e, |_| {}); }
            e.history = history;
            let note = e.note.take();
            let saved = done.and_then(|()| if e.project == start { Ok(true) } else { e.save_if_same().map_err(unsaved) });
            let answer = match &saved {
                Ok(true) => {
                    if e.project != start { e.history.seal(); e.history.record(&start, None); }
                    let (said, warning) = match note { Some((why, true)) => (None, Some(why)), n => (n.map(|n| n.0), None) };
                    Some(changes(&views(&start), &e.project, said, warning))
                }
                _ => { e.put(start); None }
            };
            self.open.insert(path, e);
            saved?;
            if let Some(r) = answer { return Ok(r); }
        }
        Err(BUSY.into())
    }

    /// Going back is not a step of its own, so it doesn't go through `change`.
    fn undo(&mut self, a: &Args) -> Answer {
        let redo = on(a, "redo") == Some(true);
        let e = self.video(a)?;
        if !(if redo { e.history.can_redo() } else { e.history.can_undo() }) { return Err(format!("There is nothing to {}.", if redo { "put back" } else { "undo" })); }
        let before = views(&e.project);
        if redo { e.redo() } else { e.undo() }
        let saved = e.save_if_same();
        if !matches!(saved, Ok(true)) { if redo { e.undo() } else { e.redo() } }
        if saved.map_err(unsaved)? { Ok(changes(&before, &e.project, None, None)) } else { Err(BUSY.into()) }
    }

    fn search(&mut self, a: &Args) -> Answer {
        let words = str_of(a, "words").unwrap_or_default();
        let own: Vec<&str> = sfx::search(words).iter().map(|b| b.name).collect();
        let key = std::fs::read_to_string(self.data.join("freesound-key.txt")).unwrap_or_default();
        let mut v = json!({"built_in": own});
        match online::search(words, key.trim()) {
            Ok(list) => {
                v["online"] = list.iter().take(25).map(|f| json!({"title": f.title, "by": f.by, "seconds": r(f.secs), "url": f.url, "needs_credit": !f.credit.is_empty()})).collect();
                self.found.extend(list.into_iter().map(|f| (f.url.clone(), f)));
            }
            Err(e) => v["warning"] = e.into(),
        }
        Ok(Reply::text(v.to_string()))
    }

    fn export(&mut self, a: &Args) -> Answer {
        need_clips(&self.video(a)?.project)?;
        // Somebody may have asked for a background to go in the app, and closed it before it was done.
        if slow(&self.video(a)?.project) { self.change(a, |_, _, _| Ok(()))?; }
        let p = self.video(a)?.project.clone();
        let mut to = match str_of(a, "path") {
            Some(t) => full(t)?,
            None => {
                let name: String = p.name.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
                let dir = videos_dir().ok_or("There is no Movies or Videos folder. Give a path.")?;
                (1..).map(|n| dir.join(if n == 1 { format!("{}.mp4", name.trim()) } else { format!("{} {n}.mp4", name.trim()) })).find(|f| !f.exists()).expect("some number is free")
            }
        };
        if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("mp4")) { to.as_mut_os_string().push(".mp4"); }
        if !to.parent().is_some_and(Path::is_dir) { return Err("The folder for the finished video doesn't exist.".into()); }
        if to.exists() {
            if on(a, "replace") != Some(true) { return Err(format!("\"{}\" already exists. Choose another path, or ask the person before using replace.", to.display())); }
            let it = made(&to).filter(|m| saved_before(&self.data).contains(m)).ok_or("That file wasn't saved by this tool, or has changed since, so it can't be replaced. Choose another path.")?;
            let same = |f: &Path| f.canonicalize().is_ok_and(|f| f == it.path);
            let uses = |p: &Project| p.clips.iter().any(|c| same(&c.path) || matches!(&c.behind, Behind::Photo { path, .. } if same(path))) || p.overlays.iter().any(|o| same(&o.path)) || p.sounds.iter().any(|s| same(Path::new(&s.source)));
            if self.saved().iter().any(|(_, f)| Project::load(f).is_ok_and(|p| uses(&p))) || favourites::load(&self.data).iter().any(|f| same(f.path())) {
                return Err("That file is used in a video or kept as a favourite, so it can't be replaced. Choose another path.".into());
            }
        }
        let small = str_of(a, "quality") == Some("small");
        export::export(&p, &to, if small { Quality::Small } else { Quality::Best }, &self.with.stop, |v| self.with.show(v))?;
        if let Some(m) = made(&to) {
            let mut all = saved_before(&self.data);
            all.retain(|x| x.path != m.path);
            all.push(m);
            // If this can't be kept, the file just can't be replaced later.
            let _ = serde_json::to_vec(&all).map(|b| std::fs::write(self.data.join("exports.json"), b));
        }
        let mut v = json!({"file": to, "seconds": r(p.len()), "megabytes": r(to.metadata().map_or(0, |m| m.len()) as f64 / 1e6)});
        let (credits, advice) = (export::credits(&p), export::advice(&p));
        if !credits.is_empty() { v["credits_to_paste_in_the_post"] = credits.into(); }
        if !advice.is_empty() { v["advice"] = json!(advice); }
        Ok(Reply::text(v.to_string()))
    }
}

const BUSY: &str = "The person changed or removed this video at the same moment, so nothing was done. Look at it with get_video, then try again.";
fn unsaved(_: std::io::Error) -> String { "The change couldn't be saved, so nothing was done. Is the disk full?".into() }

/// The files `export_video` has made, as they were then. Only these may be replaced.
fn saved_before(data: &Path) -> Vec<Made> { std::fs::read(data.join("exports.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
#[derive(serde::Serialize, serde::Deserialize, PartialEq)]
struct Made { path: PathBuf, size: u64, at: u128 }
fn made(path: &Path) -> Option<Made> {
    let (path, m) = (path.canonicalize().ok()?, path.metadata().ok()?);
    Some(Made { path, size: m.len(), at: m.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_nanos() })
}

fn stem(p: &Path) -> String { p.file_stem().unwrap_or_default().to_string_lossy().into_owned() }

fn find_files(a: &Args) -> Answer {
    let folders = match str_of(a, "folder") {
        Some(f) => { let f = full(f)?; if !f.is_dir() { return Err("There is no folder there, or it can't be read.".into()); } vec![f] }
        None => [if cfg!(target_os = "macos") { "Movies" } else { "Videos" }, "Downloads", "Desktop", "Pictures"].iter().map(|d| home().join(d)).collect(),
    };
    let mut all = Vec::new();
    for f in &folders { gather(f, 2, &str_of(a, "name").unwrap_or_default().to_lowercase(), &mut all); }
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    let n = all.len();
    let files: Vec<Value> = all.into_iter().take(60).map(|(_, p, what, size)| json!({"path": p, "kind": what, "megabytes": r(size as f64 / 1e6)})).collect();
    Ok(Reply::text(json!({"looked_in": folders, "found": n, "files": files}).to_string()))
}

fn look_at_file(a: &Args) -> Answer {
    let path = file(str_of(a, "path").unwrap_or_default())?;
    let i = media::probe(&path)?;
    let mut v = json!({"kind": match i.media { Some(Media::Video) => "video", Some(Media::Photo) => "photo", None => "sound" }});
    if i.media.is_some() { v["width"] = i.width.into(); v["height"] = i.height.into(); }
    if i.len > 0.0 { v["seconds"] = r(i.len).into(); }
    if i.media == Some(Media::Video) { v["has_sound"] = i.has_audio.into(); }
    if i.has_audio && i.len <= 600.0 {
        let parts = audio::talking(&media::decode_audio(&path, 0.0, i.len, 1.0), 0.0);
        v["talking"] = parts.iter().map(|x| json!([r(x.0), r(x.1)])).collect();
    }
    let mut content = vec![json!({"type": "text", "text": v.to_string()})];
    if let Some(m) = i.media {
        let at = if m == Media::Photo { vec![0.0] } else { times(a, "times").unwrap_or_else(|| spread(i.len, 4)) };
        if at.iter().any(|t| *t > i.len) && m == Media::Video { return Err(format!("The file is only {} seconds long.", r(i.len))); }
        let k = long_side(at.len()) / f64::from(i.width.max(i.height));
        let even = |v: u32| ((f64::from(v) * k / 2.0).round() as usize * 2).max(2);
        let s = Source { path, media: m, turn: 0, flip: false, hdr: i.hdr, speed: 1.0, w: even(i.width), h: even(i.height) };
        let mut open = Readers::default();
        content.extend(pictures(&at, |t| open.get(1, &s, t))?);
    }
    Ok(Reply { content, error: false })
}

/// Do something that should add to the video. When nothing arrives, what the app said is why.
fn new_items(e: &mut Ed, f: impl FnOnce(&mut Ed)) -> Result<Vec<u64>, String> {
    let had: Vec<u64> = views(&e.project).iter().map(|v| v.0).collect();
    f(e);
    let new: Vec<u64> = views(&e.project).iter().map(|v| v.0).filter(|id| !had.contains(id)).collect();
    if new.is_empty() { Err(e.note.take().map_or("Nothing was added.".into(), |n| n.0)) } else { Ok(new) }
}

fn set_volume(e: &mut Ed, a: &Args, new: &[u64]) {
    let Some(v) = f32_of(a, "volume") else { return };
    e.edit(None, |p| for s in p.sounds.iter_mut().filter(|s| new.contains(&s.id)) { s.volume = v; });
}

fn move_new_clips(e: &mut Ed, new: &[u64], position: u64) {
    e.edit(None, |p| {
        let clips: Vec<u64> = new.iter().copied().filter(|id| p.clip_index(*id).is_some()).collect();
        for (n, id) in clips.iter().enumerate() { p.move_clip(*id, position.saturating_sub(1) as usize + n); }
    });
}

fn edit(name: &str, e: &mut Ed, a: &Args, with: &With) -> Result<(), String> {
    let text_of = |k: &str| str_of(a, k).unwrap_or_default().to_owned();
    match name {
        "set_video" => {
            if let Some(n) = str_of(a, "name") {
                if n.trim().is_empty() { return Err("The video needs a name.".into()); }
                e.edit(None, |p| p.name = n.trim().to_owned());
                e.note = Some((format!("It is now called \"{}\". Keep using \"{}\" for it here.", e.project.name, stem(&e.file)), false));
            }
            if let Some(s) = shape_of(a) { e.edit(None, |p| p.shape = s); }
        }
        "add_media" => {
            let files = a["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(file).collect::<Result<Vec<_>, _>>()?;
            let top = on(a, "on_top") == Some(true);
            let at = f(a, "at");
            if top { need_clips(&e.project)?; }
            if let Some(t) = at { moment(&e.project, t)?; }
            let new = new_items(e, |e| e.import(files, Some(at.unwrap_or(0.0)), top))?;
            let kind = kind_of(a);
            e.edit(None, |p| for s in p.sounds.iter_mut().filter(|s| new.contains(&s.id)) {
                // It came in as what its length suggests, and music is quieter and ends with the video.
                if let Some(k) = kind && k != s.kind { s.kind = k; s.volume = if k == SoundKind::Music { 0.5 } else { 1.0 }; s.len = s.source_len - s.from; }
                if let Some(t) = at { s.start = snap(t); }
            });
            e.trim_music();
            if let Some(n) = a.get("position") { move_new_clips(e, &new, whole(n)); }
        }
        "add_from_youtube" => {
            let sound = on(a, "sound_only") == Some(true);
            let at = if sound { moment(&e.project, f(a, "at").unwrap_or(0.0))? } else { 0.0 };
            let (id, begin) = youtube::link(str_of(a, "link").unwrap_or_default()).ok_or("That isn't a link to a YouTube video.")?;
            let tools = with.data.join("tools");
            let v = youtube::look(&tools, &id, &with.stop)?;
            let from = f(a, "from").unwrap_or(begin);
            let to = f(a, "to").unwrap_or(v.secs).min(v.secs);
            if to - from < 0.2 { return Err(format!("The end has to come after the start. The video is {} seconds long.", r(v.secs))); }
            if to - from > youtube::LONGEST { return Err(format!("Pick 10 minutes or less with from and to. The video is {} seconds long.", r(v.secs))); }
            let path = youtube::fetch(&tools, &with.data.join("youtube"), &v, from, to, sound, &with.stop)?;
            let new = new_items(e, |e| e.import(vec![path], Some(at), false))?;
            e.edit(None, |p| {
                for c in p.clips.iter_mut().filter(|c| new.contains(&c.id)) { c.credit = v.credit(); }
                for s in p.sounds.iter_mut().filter(|s| new.contains(&s.id)) { s.name = v.title.clone(); s.credit = v.credit(); s.start = snap(at); }
            });
            e.trim_music();
            if let Some(n) = a.get("position") { move_new_clips(e, &new, whole(n)); }
            let may = if v.free { "It is Creative Commons, so it may be used with credit" } else { "It isn't marked as free to use, so the person needs permission" };
            e.note = Some((format!("\"{}\" by {}. {may}.", v.title, v.by), false));
        }
        "edit_clip" => edit_clip(e, a, with)?,
        "split" => {
            let at = times(a, "at").unwrap_or_default();
            for t in &at { moment(&e.project, *t)?; }
            let missed: Vec<f64> = e.edit(None, |p| at.iter().copied().filter(|t| !p.split(*t)).collect());
            if missed.len() == at.len() { return Err("There is already a cut there, or it is too close to the edge of a clip.".into()); }
            if !missed.is_empty() { e.say(format!("Not cut at {missed:?}: too close to the edge of a clip.")); }
        }
        "cut_out" => {
            need_clips(&e.project)?;
            let mut parts = Vec::new();
            for x in a["parts"].as_array().into_iter().flatten() {
                let (from, to) = (x["from"].as_f64().unwrap_or(0.0), x["to"].as_f64().unwrap_or(0.0));
                if to - from < FRAME { return Err(format!("A part has to end after it starts: {x}.")); }
                parts.push((snap(moment(&e.project, from)?), snap(to.min(e.project.len()))));
            }
            // From the back, so earlier times stay true. Parts that touch become one.
            parts.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut joined: Vec<(f64, f64)> = Vec::new();
            for (from, to) in parts {
                match joined.last_mut() { Some(l) if to >= l.0 => *l = (from, l.1.max(to)), _ => joined.push((from, to)) }
            }
            if e.project.len() - joined.iter().map(|p| p.1 - p.0).sum::<f64>() < MIN_CLIP { return Err("That would remove the whole video.".into()); }
            e.edit(None, |p| for (from, to) in joined {
                p.split(to);
                p.split(from);
                let mut start = 0.0;
                let gone: Vec<u64> = p.clips.iter().filter_map(|c| { let mid = start + c.len() / 2.0; start += c.len(); (mid > from && mid < to).then_some(c.id) }).collect();
                p.edit_clips(|p| p.clips.retain(|c| !gone.contains(&c.id)));
            });
        }
        "remove_pauses" => {
            need_clips(&e.project)?;
            let clips = many(a, "clips").unwrap_or_else(|| e.project.clips.iter().filter(|c| c.has_audio).map(|c| c.id).collect());
            for id in &clips { need_clip(&e.project, *id)?; }
            let (before, n) = (e.project.len(), clips.len());
            for (i, id) in clips.into_iter().enumerate() {
                if with.stop.load(Ordering::SeqCst) { return Err("Stopped.".into()); }
                e.select(Some((Kind::Clip, id)));
                e.remove_pauses();
                with.show((i + 1) as f32 / n as f32);
            }
            let less = before - e.project.len();
            e.note = Some((if less < 0.05 { "No long pauses were found.".into() } else { format!("{} seconds shorter.", r(less)) }, false));
        }
        "move_clip" => {
            let id = whole(&a["clip"]);
            need_clip(&e.project, id)?;
            e.edit(None, |p| p.move_clip(id, whole(&a["position"]) as usize - 1));
        }
        "freeze_frame" => {
            let t = moment(&e.project, f(a, "at").unwrap_or(0.0))?;
            let new = new_items(e, |e| { e.seek(t); e.freeze(); })?;
            if let (Some(s), Some((Kind::Clip, id))) = (f(a, "seconds"), e.sel) && new.contains(&id) {
                e.edit(None, |p| p.edit_clips(|p| for c in p.clips.iter_mut().filter(|c| c.id == id) { c.to = snap(s); c.source_len = c.to; }));
            }
        }
        "duplicate" => { if e.edit(None, |p| p.duplicate(whole(&a["id"]))).is_none() { return Err("There is nothing with that id. See get_video.".into()); } }
        "remove" => {
            let ids = many(a, "ids").unwrap_or_default();
            let all = views(&e.project);
            if let Some(id) = ids.iter().find(|id| !all.iter().any(|v| v.0 == **id)) { return Err(format!("There is nothing with the id {id}. See get_video.")); }
            e.edit(None, |p| for id in ids { p.remove(id); });
        }
        "add_words" => {
            let t = moment(&e.project, f(a, "at").unwrap_or(0.0))?;
            let words = text_of("text");
            if words.trim().is_empty() { return Err("The words are empty.".into()); }
            ink(a)?;
            e.seek(t);
            let style = str_of(a, "style").unwrap_or("Bold");
            new_items(e, |e| e.add_words(&words, style, 0.3))?;
            e.word(None, |w| { dress(w, a); if let Some(s) = f(a, "seconds") { w.len = snap(s); } });
        }
        "add_captions" => {
            need_clips(&e.project)?;
            match (a.get("lines").and_then(Value::as_array), str_of(a, "text")) {
                (Some(_), Some(_)) | (None, None) => return Err("Give either lines or text.".into()),
                (Some(lines), None) => {
                    let len = e.project.len();
                    let mut made = Vec::new();
                    for l in lines {
                        let (from, to) = (moment(&e.project, l["from"].as_f64().unwrap_or(0.0))?, l["to"].as_f64().unwrap_or(0.0).min(len));
                        if to - from < 0.05 { return Err(format!("A line has to end after it starts: {l}.")); }
                        made.push((l["text"].as_str().unwrap_or_default().trim().to_owned(), snap(from), (snap(to) - snap(from)).max(FRAME)));
                    }
                    e.edit(None, |p| {
                        let old = p.words.iter().find(|w| w.caption).cloned();
                        p.words.retain(|w| !w.caption);
                        for (text, start, len) in made {
                            let id = p.fresh_id();
                            let base = old.clone().unwrap_or(Words { style: "Bold".into(), anim: "Highlight words".into(), y: 0.7, size: 0.95, ..Default::default() });
                            p.words.push(Words { id, text, start, len, caption: true, ..base });
                        }
                    });
                }
                (None, Some(t)) => {
                    if t.trim().is_empty() { return Err("The text is empty.".into()); }
                    e.captions = TextEdit::new(t);
                    e.add_captions();
                    e.note = Some(("Placed where somebody talks. The timing is a guess: check it against find_talking.".into(), false));
                }
            }
            e.edit(None, |p| for w in p.words.iter_mut().filter(|w| w.caption) { dress(w, a); });
        }
        "add_moment" => {
            let t = moment(&e.project, f(a, "at").unwrap_or(0.0))?;
            e.seek(t);
            new_items(e, |e| e.add_moment(&text_of("moment")))?;
        }
        "add_sound" => {
            let t = moment(&e.project, f(a, "at").unwrap_or(0.0))?;
            e.seek(t);
            let new = new_items(e, |e| e.add_builtin(&text_of("sound")))?;
            set_volume(e, a, &new);
        }
        "add_end_card" => {
            need_clips(&e.project)?;
            new_items(e, |e| e.add_card(&text_of("text")))?;
        }
        "edit_item" => edit_item(e, a, with)?,
        _ => return Err("Unknown tool.".into()),
    }
    Ok(())
}

/// How words look and where they are.
/// Whether anything still has to be worked out before the video looks as asked.
fn slow(p: &Project) -> bool { cut_jobs(p).next().is_some() || smooth_jobs(p).next().is_some() }

fn hex(s: &str) -> Result<[u8; 3], String> {
    let v = s.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("A colour looks like #f5e8d0.")?;
    let [_, r, g, b] = v.to_be_bytes();
    Ok([r, g, b])
}

/// A colour for words. "style" goes back to the style's own.
fn ink(a: &Args) -> Result<Option<Option<[u8; 3]>>, String> {
    str_of(a, "colour").map(|s| if s.eq_ignore_ascii_case("style") { Ok(None) } else { hex(s).map(Some) }).transpose()
}

fn dress(w: &mut Words, a: &Args) {
    if let Ok(Some(c)) = ink(a) { w.colour = c; }
    if let Some(s) = str_of(a, "style") { w.style = s.into(); }
    if let Some(s) = str_of(a, "animation") { w.anim = unnamed(s); }
    if let Some(v) = f32_of(a, "x") { w.x = v; }
    if let Some(v) = f32_of(a, "y") { w.y = v; }
    if let Some(v) = f32_of(a, "size") { w.size = v.max(0.4); }
}

fn behind(s: &str) -> Result<Behind, String> {
    if s.eq_ignore_ascii_case("blur") { return Ok(Behind::Blur); }
    if s.starts_with('#') { return hex(s).map(Behind::Colour); }
    let path = file(s)?;
    let i = media::probe(&path)?;
    if i.media == Some(Media::Photo) { Ok(Behind::Photo { path, width: i.width, height: i.height }) } else { Err("Choose a photo to go behind.".into()) }
}

fn edit_clip(e: &mut Ed, a: &Args, with: &With) -> Result<(), String> {
    let ids = many(a, "clips").unwrap_or_default();
    for id in &ids { need_clip(&e.project, *id)?; }
    let chosen: Vec<&Clip> = e.project.clips.iter().filter(|c| ids.contains(&c.id)).collect();
    let (from, to) = (f(a, "from"), f(a, "to"));
    if from.is_some() || to.is_some() {
        let [c] = chosen[..] else { return Err("Trim one clip at a time.".into()) };
        if c.media == Media::Photo { return Err("A photo has no from and to. Use seconds.".into()); }
        let (x, y) = (from.unwrap_or(c.from), to.unwrap_or(c.to));
        if y > c.source_len + 0.05 { return Err(format!("That file is only {} seconds long.", r(c.source_len))); }
        if y - x < MIN_CLIP * c.speed { return Err(format!("The clip would run from {} to {}, which is too short.", r(x), r(y))); }
    }
    if a.contains_key("seconds") && chosen.iter().any(|c| c.media == Media::Video) { return Err("seconds is for photos. Trim a video with from and to, or change its speed.".into()); }
    if a.contains_key("speed") && chosen.iter().any(|c| c.media == Media::Photo) { return Err("speed is for videos. Use seconds for a photo.".into()); }
    let back = str_of(a, "behind").map(behind).transpose()?;
    if back.is_some() && on(a, "remove_background") != Some(true) && chosen.iter().any(|c| c.cut.is_none()) { return Err("behind only shows once the background is removed. Set remove_background too.".into()); }

    if on(a, "smooth") == Some(true) {
        if chosen.iter().any(|c| c.media == Media::Photo) { return Err("smooth is for videos. A photo is already still.".into()); }
        if on(a, "remove_background") == Some(true) || (on(a, "remove_background").is_none() && chosen.iter().any(|c| c.cut.is_some())) { return Err("A clip can't be smooth while its background is removed. Choose one.".into()); }
    }

    let change = |c: &mut Clip| {
        if let Some(v) = from { c.from = v; }
        if let Some(v) = to { c.to = v.min(c.source_len); }
        if let Some(v) = f(a, "seconds") { c.from = 0.0; c.to = snap(v); c.source_len = c.to; }
        if let Some(v) = f(a, "speed") { c.speed = v; }
        // Asking for a loudness means wanting to hear it.
        if let Some(v) = f32_of(a, "volume") { c.volume = v; c.mute = false; }
        if let Some(v) = on(a, "mute") { c.mute = v; }
        if let Some(v) = str_of(a, "fit") { c.fit = match v { "blur" => Fit::Blur, "black" => Fit::Black, _ => Fit::Fill }; }
        if let Some(v) = a.get("turn") { c.turn = (whole(v) / 90) as u8; }
        if let Some(v) = on(a, "flip") { c.flip = v; }
        for (k, x) in [("look", &mut c.look), ("effect", &mut c.fx), ("movement", &mut c.motion), ("transition", &mut c.transition)] { if let Some(v) = str_of(a, k) { *x = unnamed(v); } }
        if let Some(v) = f(a, "transition_seconds") { c.transition_len = v; }
        for (k, x) in [("brightness", &mut c.bright), ("contrast", &mut c.contrast), ("colour", &mut c.colour), ("warmth", &mut c.warmth)] { if let Some(v) = f32_of(a, k) { *x = v; } }
        match on(a, "remove_background") { Some(true) if c.cut.is_none() => c.cut = Some(Mask::default()), Some(false) => c.cut = None, _ => {} }
        match on(a, "smooth") { Some(true) if c.smooth.is_none() => c.smooth = Some(Smooth::default()), Some(false) => c.smooth = None, _ => {} }
        if let Some(b) = &back { c.behind = b.clone(); }
    };
    let timing = ["from", "to", "seconds", "speed"].iter().any(|k| a.contains_key(*k));
    with.apply(e, |p| {
        let go = |p: &mut Project| for c in p.clips.iter_mut().filter(|c| ids.contains(&c.id)) { change(c); };
        if timing { p.edit_clips(go) } else { go(p) }
    })
}

fn edit_item(e: &mut Ed, a: &Args, with: &With) -> Result<(), String> {
    let id = whole(&a["id"]);
    let p = &e.project;
    let (what, takes): (&str, &[&str]) = if p.words.iter().any(|w| w.id == id) { ("Words", &["text", "style", "animation", "colour", "x", "y", "size"]) }
        else if p.sounds.iter().any(|s| s.id == id) { ("A sound", &["volume", "from", "sound_kind", "only_while_editing"]) }
        else if p.moments.iter().any(|m| m.id == id) { ("A moment", &["look", "effect", "movement"]) }
        else if p.overlays.iter().any(|o| o.id == id) { ("An overlay", &["x", "y", "size", "round", "green_screen", "remove_background"]) }
        else if p.clip_index(id).is_some() { return Err("That is a clip. Use edit_clip.".into()) }
        else { return Err("There is nothing with that id. See get_video.".into()) };
    if let Some(k) = a.keys().find(|k| !["video", "id", "start", "seconds"].contains(&k.as_str()) && !takes.contains(&k.as_str())) { return Err(format!("{what} can't have {k}. It takes start, seconds, {}.", takes.join(", "))); }
    if str_of(a, "text").is_some_and(|t| t.trim().is_empty()) { return Err("The words are empty. Use remove to take them away.".into()); }
    if let (Some(v), Some(s)) = (f(a, "from"), p.sounds.iter().find(|s| s.id == id)) && v > s.source_len - 0.1 { return Err(format!("That sound is only {} seconds long.", r(s.source_len))); }
    let start = f(a, "start").map(|t| moment(p, t).map(|t| snap(t.min((p.len() - 0.1).max(0.0))))).transpose()?;
    let len = f(a, "seconds").map(snap);
    ink(a)?;
    with.apply(e, |p| {
        let caption = p.words.iter().any(|w| w.id == id && w.caption);
        for w in &mut p.words {
            if w.id == id {
                if let Some(t) = str_of(a, "text") { w.text = t.into(); }
                if let Some(v) = start { w.start = v; }
                if let Some(v) = len { w.len = v; }
            }
            if w.id == id || (caption && w.caption) { dress(w, a); }
        }
        for s in p.sounds.iter_mut().filter(|s| s.id == id) {
            if let Some(v) = start { s.start = v; }
            if let Some(v) = f(a, "from") { s.from = v; }
            s.len = len.unwrap_or(s.len).min(s.source_len - s.from);
            if let Some(v) = f32_of(a, "volume") { s.volume = v; }
            if let Some(k) = kind_of(a) { s.kind = k; }
            if let Some(v) = on(a, "only_while_editing") { s.guide_only = v; }
        }
        for m in p.moments.iter_mut().filter(|m| m.id == id) {
            if let Some(v) = start { m.start = v; }
            if let Some(v) = len { m.len = v; }
            for (k, x) in [("look", &mut m.look), ("effect", &mut m.fx), ("movement", &mut m.motion)] { if let Some(v) = str_of(a, k) { *x = unnamed(v); } }
        }
        for o in p.overlays.iter_mut().filter(|o| o.id == id) {
            if let Some(v) = start { o.start = v; }
            if let Some(v) = len { o.len = v; }
            if let Some(v) = f32_of(a, "x") { o.x = v; }
            if let Some(v) = f32_of(a, "y") { o.y = v; }
            if let Some(v) = f32_of(a, "size") { o.scale = v.min(1.5); }
            if let Some(v) = on(a, "round") { o.round = v; }
            if let Some(v) = on(a, "green_screen") { o.green = v; }
            match on(a, "remove_background") { Some(true) if o.cut.is_none() => { o.cut = Some(Mask::default()); o.green = false; } Some(false) => o.cut = None, _ => {} }
        }
    })
}
