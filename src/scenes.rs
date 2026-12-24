//! Ready-made states for taking pictures of the interface: `--snap out.png --scene editing`.
//! They never touch a person's own projects.

use crate::app::*;
use crate::media::ffmpeg;
use crate::project::*;
use std::path::PathBuf;

type Scene = (&'static str, fn(&mut Ed));
pub const ALL: &[Scene] = &[
    ("home", |s| fresh(s)),
    ("recording", |s| { demo(s, Shape::Tall); s.seek(1.0); s.record(); }),
    ("cutout", |s| { demo(s, Shape::Tall); let id = s.project.clips[0].id; s.select(Some((Kind::Clip, id))); s.cut_out(); s.behind(Behind::Colour([245, 232, 208])); }),
    ("smooth", |s| { demo(s, Shape::Tall); let id = s.project.clips[0].id; s.select(Some((Kind::Clip, id))); s.make_smooth(); }),
    ("update", |s| { demo(s, Shape::Tall); s.newer = Some("0.2.0".into()); s.go_home(); }),
    ("recents", |s| { demo(s, Shape::Tall); s.go_home(); }),
    ("deleting", |s| { demo(s, Shape::Tall); s.go_home(); s.deleting = s.recents.first().map(|r| (r.path.clone(), r.name.clone())); }),
    ("empty", |s| { fresh(s); s.create(Shape::Tall); }),
    ("editing", |s| { demo(s, Shape::Tall); s.select(None); s.tab = Tab::Moments; }),
    ("sounds", |s| { demo(s, Shape::Tall); s.tab = Tab::Sounds; let id = s.project.sounds[0].id; s.select(Some((Kind::Sound, id))); }),
    ("muted", |s| { demo(s, Shape::Tall); s.mute_all(); s.tab = Tab::Sounds; let id = s.project.clips[0].id; s.select(Some((Kind::Clip, id))); }),
    ("favourites", |s| {
        demo(s, Shape::Tall);
        for n in [1, 0] { let id = s.project.clips[n].id; s.select(Some((Kind::Clip, id))); s.toggle_favourite(); }
        s.tab = Tab::Add;
    }),
    ("search", |s| { demo(s, Shape::Tall); s.tab = Tab::Sounds; s.search = rune::TextEdit::new("laugh"); s.online = Some(Ok(vec![crate::online::Found { title: "Audience laughing".into(), by: "Soundeffects4You".into(), secs: 12.0, url: "https://example.org/a.mp3".into(), credit: String::new(), site: "Openverse" }])); }),
    ("words", |s| { demo(s, Shape::Tall); s.tab = Tab::Words; let id = s.project.words[0].id; s.select(Some((Kind::Words, id))); s.seek(0.9); }),
    ("stickers", |s| { demo(s, Shape::Square); s.tab = Tab::Stickers; }),
    ("effects", |s| { demo(s, Shape::Wide); s.tab = Tab::Effects; s.want_samples(); let id = s.project.clips[1].id; s.select(Some((Kind::Clip, id))); s.seek(3.4); }),
    ("looks", |s| { demo(s, Shape::Tall); s.tab = Tab::Effects; s.fx_tab = FxTab::Looks; s.want_samples(); }),
    ("between", |s| { demo(s, Shape::Tall); s.tab = Tab::Effects; s.fx_tab = FxTab::Between; let id = s.project.clips[1].id; s.select(Some((Kind::Clip, id))); s.want_samples(); }),
    ("card", |s| { demo(s, Shape::Tall); s.add_card("The end"); }),
    ("youtube", |s| {
        demo(s, Shape::Tall);
        s.tube.open = true;
        s.tube.link = rune::TextEdit::new("https://youtu.be/aqz-KE-bpKQ");
        let film = s.project.clips[0].path.to_string_lossy().into_owned();
        (s.tube.from, s.tube.to) = (1.2, 3.4);
        s.tube_show(crate::youtube::Video { id: "aqz-KE-bpKQ".into(), title: "Easy mango cake at home".into(), by: "Blender".into(), secs: 5.0, free: true, aspect: 720.0 / 1280.0, stream: Some(film), sheets: None });
    }),
    ("saving", |s| { demo(s, Shape::Tall); s.start_save(); }),
    ("saved", |s| { demo(s, Shape::Tall); s.add_builtin("Sitcom laugh"); s.saving = Some(Saving::Done("/Movies/My first reel.mp4".into())); }),
];

fn folder() -> PathBuf {
    let d = std::env::temp_dir().join("edithelp-scenes");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn fresh(s: &mut Ed) {
    let live = s.live;
    // Each run gets its own, so several can run at once.
    let data = folder().join(format!("data-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    *s = Ed::new(live, data);
}

/// A small finished-looking edit made from generated clips.
pub fn demo(s: &mut Ed, shape: Shape) {
    fresh(s);
    let d = folder();
    let make = |name: &str, args: &[&str]| {
        let p = d.join(name);
        if !p.is_file() { let _ = ffmpeg().arg("-y").args(args).arg(&p).status(); }
        p
    };
    let talk = make("Cooking.mp4", &["-f", "lavfi", "-i", "gradients=s=720x1280:c0=0xffb36b:c1=0xd9466f:c2=0x4a2c7a:nb_colors=3:duration=5:speed=0.02:type=spiral", "-f", "lavfi", "-i", "aevalsrc='0.3*sin(2*PI*(180+40*sin(9*t))*t)*(0.4+0.6*abs(sin(5*t)))*(lt(t,2)+gt(t,3.1))':s=48000:d=5", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"]);
    let photo = make("Garden.jpg", &["-f", "lavfi", "-i", "mandelbrot=s=1280x960:start_scale=0.6", "-frames:v", "1"]);
    s.create(shape);
    s.name = rune::TextEdit::new("My first reel");
    s.rename();
    s.import(vec![talk, photo], None, false);
    s.edit(None, |p| { p.clips[0].to = 3.0; p.clips[1].to = 3.0; p.clips[1].transition = "Slide left".into(); });
    s.seek(0.5);
    s.add_words("Easy mango cake", "Comic", 0.2);
    s.seek(1.6);
    s.add_moment("Big laugh");
    s.add_builtin("Happy ukulele");
    s.seek(2.0);
    s.fit_zoom();
}
