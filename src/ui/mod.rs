//! Draws the app. Nothing here decides anything; it shows [`Ed`] and calls its methods.

mod drawer;
mod icons;
mod inspector;
mod picker;
pub mod theme;
mod timeline;

use crate::app::*;
pub use theme::kit;
use theme::*;
use crate::export::{self, Quality};
use crate::project::*;
use crate::record::{Step, Take};
use rune::{Color, Cursor, Cx, Drag, El, FileDialogOptions, Icon, Key, KeyEvent, Phase, Pixels, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Dialog, Kit, Progress, SegmentedControl, TextInput};
use std::path::PathBuf;

pub const MEDIA: &[&str] = &["mp4", "mov", "m4v", "mkv", "webm", "avi", "3gp", "mts", "jpg", "jpeg", "png", "heic", "heif", "webp", "gif", "bmp", "mp3", "m4a", "wav", "aac", "ogg", "flac", "opus", "aiff"];

/// A text style at another size and line height.
pub(crate) fn sized(t: TextStyle, size: f32, line: f32) -> TextStyle { TextStyle { size, line_height: line, ..t } }
pub(crate) fn big(k: &Kit, size: f32) -> TextStyle { sized(k.ty.ui_medium, size, (size * 1.3).round()) }

pub(crate) fn button(k: &Kit, i: &'static Icon, label: &str, v: ButtonVariant) -> Button {
    Button::new(label).variant(v).control_size(ControlSize::Large).leading(icon(i, 18.0).color(if matches!(v, ButtonVariant::Submit) { k.c.submit_fg } else { k.c.icon_base }))
}

/// A square button with only a picture; its name shows on hover and is read aloud.
pub(crate) fn tool(k: &Kit, i: &'static Icon, name: &'static str, on: bool, f: impl Fn(&mut Ed) + 'static) -> El {
    el().key(format!("tool-{name}")).size(36.0, 36.0).center().radius(9.0).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(name).help(name).focusable(true)
        .opacity(if on { 1.0 } else { 0.35 }).disabled(!on)
        .child(icon(i, 20.0).color(k.c.icon_base)).on_press(move |s: &mut Ed| f(s))
}

/// The same with its name written beside it.
pub(crate) fn named(k: &Kit, i: &'static Icon, name: &'static str, on: bool, f: impl Fn(&mut Ed) + 'static) -> El {
    row().key(format!("tool-{name}")).h(36.0).px(11.0).gap(7.0).items_center().radius(9.0).fill(k.c.layer_01).border(1.0, k.c.border_muted).hover(k.c.hover).cursor(Cursor::Pointer)
        .role("button").label(name).focusable(true).opacity(if on { 1.0 } else { 0.4 }).disabled(!on)
        .child(icon(i, 18.0).color(k.c.icon_base)).child(text(name).font(k.ty.ui_medium).color(k.c.text_base)).on_press(move |s: &mut Ed| f(s))
}

pub fn choose_files(tx: &mut Tx, overlay: bool) {
    let any = MEDIA.iter().map(|s| (*s).to_owned()).collect();
    tx.open_files(FileDialogOptions { title: "Choose videos, photos or sounds".into(), filters: vec![("Videos, photos and sounds".into(), any)], ..Default::default() },
        move |s: &mut Ed, r, _: &mut Tx| match r {
            Ok(Some(files)) => s.import(files, None, overlay),
            Ok(None) => {}
            Err(_) => s.warn("The file window couldn't open. You can also drag files into the app."),
        });
}

pub fn view(s: &Ed, cx: &mut Cx<Ed>) -> El {
    let k = kit();
    let mut layer = Vec::new();
    // The Mac draws its three window buttons over the top bar.
    let buttons = cx.titlebar_inset();
    let body = if s.home { home(&k, s) } else { editor(&k, s, buttons) };
    if s.tube.pick.is_some() { picker::picker(&k, s, cx.window_size(), &mut layer); }
    if let Some(v) = &s.saving { saving(&k, s, v, &mut layer); }
    if let Some(t) = &s.take { recording(&k, s, t, &mut layer); }
    if let Some((_, name)) = &s.deleting { deleting(&k, name, &mut layer); }
    if let Some((words, bad)) = &s.note {
        let (ink, back) = if *bad { (c(WHITE), c(BAD)) } else { (c(WHITE), c(NOTE)) };
        layer.push(row().key("note").absolute(0.0, 0.0).w_full().h_full().justify_center().items_end().pb(286.0).child(
            row().key("note-card").role("status").label(words.clone()).max_w(620.0).px(18.0).py(12.0).radius(12.0).fill(back).shadow(6.0, 24.0, Color::srgb(0).alpha(0.25))
                .child(text(words.clone()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(ink).wrap())));
    }
    rune_kit::root(body, layer)
}

// ---- home ----

fn home(k: &Kit, s: &Ed) -> El {
    let card = |shape: Shape, w: f32, h: f32, what: &'static str, where_: &'static str| {
        col().key(format!("new-{what}")).w(236.0).h(248.0).radius(18.0).fill(k.c.layer_01).border(1.0, k.c.border_muted).hover_fill(k.c.layer_02).items_center().justify_center().gap(6.0)
            .cursor(Cursor::Pointer).role("button").label(format!("New {what}")).focusable(true).press_scale(0.98)
            .on_press(move |s: &mut Ed| s.create(shape))
            .child(el().h(128.0).center().child(el().size(w, h).radius(9.0).fill(c(ACCENT).alpha(0.2)).border(2.0, c(ACCENT)).center().child(icon(&icons::PLUS, 26.0).color(c(ACCENT_INK)))))
            .child(text(what).font(big(k, 18.0)).color(k.c.text_base))
            .child(text(where_).font(k.ty.ui).color(k.c.text_muted))
    };
    let mut recent = row().key("recents").w_full().flex_wrap().gap(16.0);
    for (i, r) in s.recents.iter().enumerate() {
        let path = r.path.clone();
        let pic = r.cover.as_ref().and_then(|c| s.strips.get(c)).and_then(|v| v.first());
        let mut cover = el().w_full().h(112.0).radius(12.0).fill(k.c.layer_03).center();
        cover = match pic { Some(p) => cover.pixels_fit(p, rune::SurfaceFit::Fill).clip_rounded(12.0), None => cover.child(icon(&icons::ADD, 26.0).color(k.c.icon_faint)) };
        let (gone, name) = (r.path.clone(), r.name.clone());
        let bin = el().key(format!("delete-{i}")).absolute(138.0, 8.0).size(32.0, 32.0).center().radius(8.0).fill(c(0).alpha(0.62)).hover_fill(c(BAD)).cursor(Cursor::Pointer).role("button").label(format!("Delete {}", r.name)).help("Delete").focusable(true)
            .child(icon(&icons::TRASH, 18.0).color(c(WHITE))).on_press(move |s: &mut Ed| s.deleting = Some((gone.clone(), name.clone())));
        recent = recent.child(el().w(178.0).child(col().key(format!("recent-{i}")).w(178.0).gap(8.0).cursor(Cursor::Pointer).role("button").label(format!("Open {}", r.name)).focusable(true).press_scale(0.98)
            .on_press(move |s: &mut Ed| s.open(&path)).child(cover)
            .child(col().gap(1.0).child(text(r.name.clone()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).max_lines(1).w(178.0)).child(text(format!("{} · {}", clock(r.len), r.shape.label())).font(k.ty.small).color(k.c.text_muted)))).child(bin));
    }
    let mut page = col().w_full().h_full().min_h(0.0).fill(k.c.page).scroll(rune::ScrollSpec::default()).items_center()
        .child(col().w(780.0).pt(64.0).pb(48.0).gap(28.0)
            .child(row().w(748.0).items_center().child(col().grow(1.0).gap(6.0)
                .child(text("What are you making?").font(big(k, 32.0)).color(k.c.text_base))
                .child(text("Pick a shape. You can change it later.").font(sized(k.ty.ui, 16.0, 24.0)).color(k.c.text_muted))).children(newer(k, s)))
            .child(row().gap(20.0)
                .child(card(Shape::Tall, 64.0, 114.0, "Reel or Short", "Instagram, TikTok, YouTube Shorts"))
                .child(card(Shape::Wide, 150.0, 84.0, "YouTube video", "Wide, for YouTube and Facebook"))
                .child(card(Shape::Square, 104.0, 104.0, "Square post", "Instagram and Facebook posts"))));
    if !s.recents.is_empty() {
        let mut list = col().w(780.0).pb(48.0).gap(16.0).child(text("Carry on with").font(big(k, 20.0)).color(k.c.text_base)).child(recent);
        if s.saved > s.recents.len() { list = list.child(row().w_full().justify_center().child(Button::new("Show older videos").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(Ed::list_more).build(k).key("older"))); }
        page = page.child(list);
    }
    if !crate::media::have_ffmpeg() {
        let how = if cfg!(windows) { "winget install ffmpeg" } else { "brew install ffmpeg" };
        page = page.child(el().w(780.0).padding(16.0).radius(12.0).fill(k.c.warning.bg).child(text(format!("The video tools (FFmpeg) aren't on this computer yet, so videos can't be opened. Install them with: {how}")).font(k.ty.ui).color(k.c.text_base).wrap()));
    }
    page
}

/// One button, only when a newer version is ready.
fn newer(k: &Kit, s: &Ed) -> Option<El> {
    s.newer.as_ref().map(|_| Button::new("Restart to update").control_size(ControlSize::Large).variant(ButtonVariant::Submit).on_press(Ed::restart).build(k).key("update").help("A new version is ready. Your work is saved first."))
}

fn deleting(k: &Kit, name: &str, layer: &mut Vec<El>) {
    Dialog::alert("deleting", format!("Delete \"{name}\"?")).open(true).width(460.0).fit().body_padded(true).on_close(|s: &mut Ed| s.deleting = None)
        .child(text(format!("It goes to the {BIN}. The videos and photos you used stay on your computer.")).font(sized(k.ty.ui, 14.0, 21.0)).color(k.c.text_muted).wrap())
        .footer(row().w_full().justify_end().gap(10.0)
            .child(Button::new("Keep it").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(|s: &mut Ed| s.deleting = None).build(k).key("delete-no"))
            .child(Button::new("Delete").control_size(ControlSize::Large).variant(ButtonVariant::Danger).on_press(|s: &mut Ed, tx: &mut Tx| s.delete_project(tx)).build(k).key("delete-yes")))
        .build(k, layer);
}

// ---- editor ----

fn editor(k: &Kit, s: &Ed, buttons: f32) -> El {
    col().w_full().h_full().fill(k.c.page)
        .child(top(k, s, buttons))
        .child(row().w_full().grow(1.0).min_h(0.0)
            .child(rail(k, s))
            .child(drawer::drawer(k, s))
            .child(stage(k, s))
            .child(inspector::inspector(k, s)))
        .child(timeline::controls(k, s))
        .child(timeline::timeline(k, s))
        .on_drop_files(|s: &mut Ed, f: &[PathBuf], _: &mut Tx| { s.drop_over = false; s.import(f.to_vec(), None, false) })
        .on_drop_hover(|s: &mut Ed, over, _: &mut Tx| s.drop_over = over)
}

fn top(k: &Kit, s: &Ed, buttons: f32) -> El {
    let shapes = [Shape::Tall, Shape::Wide, Shape::Square];
    let at = shapes.iter().position(|x| *x == s.project.shape);
    row().key("top").w_full().h(58.0).pr(14.0).pl(if buttons > 0.0 { buttons + 12.0 } else { 14.0 }).gap(10.0).items_center().fill(k.c.layer_01).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_muted)
        .child(tool(k, &icons::HOME, "All my videos", true, Ed::go_home))
        .child(TextInput::new(&s.name).label("Name of this video").width(Some(210.0)).on_edit(|s: &mut Ed| &mut s.name).build(k).key("name"))
        .child(tool(k, &icons::UNDO, "Undo", s.history.can_undo(), Ed::undo))
        .child(tool(k, &icons::REDO, "Redo", s.history.can_redo(), Ed::redo))
        .child(el().grow(1.0))
        .child(SegmentedControl::new(&["Tall", "Wide", "Square"], at).label("Shape").on_pick(move |s: &mut Ed, i, _: &mut Tx| { s.edit(None, |p| p.shape = shapes[i]); }).build(k).key("shape"))
        .child(el().grow(1.0))
        .children(newer(k, s))
        .child(button(k, &icons::SAVE, "Save video", ButtonVariant::Submit).on_press(Ed::start_save).build(k).key("save"))
}

fn rail(k: &Kit, s: &Ed) -> El {
    let tabs: [(Tab, &'static Icon, &'static str); 6] = [
        (Tab::Add, &icons::ADD, "Add"), (Tab::Sounds, &icons::SOUND, "Sounds"), (Tab::Words, &icons::WORDS, "Words"),
        (Tab::Stickers, &icons::SMILE, "Stickers"), (Tab::Moments, &icons::BOLT, "Moments"), (Tab::Effects, &icons::WAND, "Effects"),
    ];
    let mut list = col().key("rail").w(82.0).h_full().py(6.0).gap(4.0).items_center().fill(k.c.layer_01).border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted).role("tablist");
    for (t, i, name) in tabs {
        let on = s.tab == t;
        let ink = if on { c(ACCENT_INK) } else { k.c.text_muted };
        list = list.child(col().key(format!("tab-{name}")).size(70.0, 50.0).center().gap(3.0).radius(12.0).cursor(Cursor::Pointer).role("tab").label(name).a11y_selected(on).focusable(true)
            .fill(if on { c(ACCENT).alpha(0.28) } else { c(0).alpha(0.0) }).hover(k.c.hover)
            .child(icon(i, 23.0).color(ink)).child(text(name).font(sized(k.ty.small_medium, 12.0, 17.0)).color(ink))
            .on_press(move |s: &mut Ed| { s.tab = t; s.want_samples(); }));
    }
    list
}

/// The video itself, with handles for whatever can be moved on it.
fn stage(k: &Kit, s: &Ed) -> El {
    let [aw, ah] = s.stage;
    let (w, h) = s.project.shape.size();
    let f = ((aw - 32.0) / w as f32).min((ah - 24.0) / h as f32).max(0.05);
    let (vw, vh) = ((w as f32 * f).round(), (h as f32 * f).round());
    let area = el().key("stage").grow(1.0).h_full().min_w(0.0).center().fill(c(VIEWER)).on_layout(|s: &mut Ed, r| s.stage = [r[2], r[3]]);
    if s.project.is_empty() {
        let over = s.drop_over;
        return area.child(col().key("empty").w((aw - 64.0).min(420.0)).h((ah - 48.0).min(300.0)).center().gap(12.0).radius(20.0).border(2.0, c(WHITE).alpha(if over { 0.9 } else { 0.3 }))
            .fill(c(WHITE).alpha(if over { 0.14 } else { 0.05 })).cursor(Cursor::Pointer).role("button").label("Add videos or photos").focusable(true)
            .on_press(|_: &mut Ed, tx: &mut Tx| choose_files(tx, false))
            .child(icon(&icons::ADD, 44.0).color(c(WHITE)))
            .child(text("Drop your videos and photos here").font(big(k, 18.0)).color(c(WHITE)))
            .child(text("or click to choose them").font(sized(k.ty.ui, 14.0, 20.0)).color(c(WHITE).alpha(0.75))));
    }
    let mut v = el().key("video").size(vw, vh).radius(8.0).pixels(&s.player.pixels).clip_rounded(8.0).role("img").label("Your video").on_press(|s: &mut Ed| s.select(None));
    if !s.player.playing() {
        for (id, b) in s.player.boxes() {
            let words = s.project.words.iter().any(|w| w.id == id);
            let kind = if words { Kind::Words } else { Kind::Overlay };
            let on = s.sel == Some((kind, id));
            v = v.child(el().key(format!("box-{id}")).absolute(b[0] * vw, b[1] * vh).size(b[2] * vw, b[3] * vh).radius(6.0).cursor(Cursor::Move).label("Drag to move")
                .border(2.0, if on { c(WHITE) } else { c(WHITE).alpha(0.0) }).hover(c(WHITE).alpha(0.12))
                .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| {
                    match d.phase {
                        Phase::Down => {
                            s.select(Some((kind, id)));
                            s.grab = s.project.words.iter().find(|w| w.id == id).map(|w| (w.x, w.y)).or_else(|| s.project.overlays.iter().find(|o| o.id == id).map(|o| (o.x, o.y))).unwrap_or((0.5, 0.5));
                        }
                        Phase::Move => {
                            // Stick to the middle, where things usually want to be.
                            let mid = |v: f32| if (v - 0.5).abs() < 0.018 { 0.5 } else { v.clamp(0.0, 1.0) };
                            let (x, y) = (mid(s.grab.0 + d.dx / vw), mid(s.grab.1 + d.dy / vh));
                            let tag = format!("place-{id}");
                            if words { s.word(Some(&tag), |w| { w.x = x; w.y = y; }) } else { s.overlay(Some(&tag), |o| { o.x = x; o.y = y; }) }
                        }
                        Phase::Up => s.history.seal(),
                    }
                }));
        }
    }
    area.child(v)
}

// ---- recording ----

/// Covers everything but the video, so nothing else can be pressed by accident.
fn recording(k: &Kit, s: &Ed, t: &Take, layer: &mut Vec<El>) {
    let talking = t.step == Step::Talking;
    let (words, small) = match t.step {
        Step::Opening => ("Opening the microphone…".to_owned(), "If your computer asks, press Allow."),
        Step::Ready { .. } => ("Get ready".to_owned(), "The video plays silently while you talk."),
        Step::Talking => (format!("Recording {}", clock(s.player.time() - t.start)), "It stops by itself when the video ends."),
    };
    let mut card = row().key("recording").role("status").label(words.clone()).w(620.0).padding(16.0).gap(16.0).items_center().radius(16.0).fill(k.c.layer_02).border(1.0, k.c.border_base).shadow(8.0, 30.0, c(0).alpha(0.5))
        .child(el().size(16.0, 16.0).radius(8.0).fill(if talking { c(REC) } else { k.c.layer_03 }))
        .child(col().grow(1.0).min_w(0.0).gap(2.0).child(text(words).font(big(k, 16.0)).color(k.c.text_base)).child(text(small).font(k.ty.ui).color(k.c.text_muted)));
    if t.step != Step::Opening {
        let level = t.mic.level().meter().clamp(0.0, 1.0);
        card = card.child(el().w(90.0).h(8.0).radius(4.0).fill(k.c.layer_03).label("How loud you are").child(el().w(90.0 * level).h(8.0).radius(4.0).fill(c(VOICE))));
    }
    card = card.child(Button::new("Cancel").control_size(ControlSize::Large).variant(ButtonVariant::Ghost).on_press(Ed::drop_take).build(k).key("record-cancel"));
    if talking { card = card.child(Button::new("Stop").control_size(ControlSize::Large).variant(ButtonVariant::Submit).on_press(Ed::end_take).build(k).key("record-stop")); }
    let mut cover = col().key("record-cover").absolute(0.0, 0.0).w_full().h_full().items_center().justify_end().pb(150.0).on_press(|_: &mut Ed| {}).child(card);
    if let Some(n) = t.count(s.now()) {
        let [w, h] = s.stage;
        // Over the middle of the video: the rail and drawer are to its left.
        cover = cover.child(row().absolute(394.0, 58.0).size(w, h).center().inert().child(el().size(150.0, 150.0).center().radius(75.0).fill(c(0).alpha(0.6)).child(text(n.to_string()).font(big(k, 84.0)).color(c(WHITE)).key("count"))));
    }
    layer.push(cover);
}

// ---- saving ----

fn saving(k: &Kit, s: &Ed, v: &Saving, layer: &mut Vec<El>) {
    let choice = |q: Quality, name: &'static str, what: &'static str| {
        let on = s.quality == q;
        col().key(format!("quality-{name}")).grow(1.0).padding(16.0).gap(4.0).radius(14.0).cursor(Cursor::Pointer).role("radio").label(name).checked(on).focusable(true)
            .fill(if on { c(ACCENT).alpha(0.22) } else { k.c.layer_01 }).border(if on { 2.0 } else { 1.0 }, if on { c(ACCENT) } else { k.c.border_base })
            .child(text(name).font(big(k, 16.0)).color(k.c.text_base)).child(text(what).font(k.ty.ui).color(k.c.text_muted).wrap())
            .on_press(move |s: &mut Ed| s.quality = q)
    };
    let note = |t: String| text(t).font(sized(k.ty.ui, 14.0, 21.0)).color(k.c.text_muted).wrap();
    let (title, body, foot): (&str, El, Option<El>) = match v {
        Saving::Choosing => {
            let mut b = col().gap(14.0).child(row().gap(12.0).child(choice(Quality::Best, "Best quality", "For Instagram, TikTok, YouTube and Facebook")).child(choice(Quality::Small, "Small file", "For WhatsApp and slow internet")));
            for a in export::advice(&s.project) { b = b.child(note(a)); }
            ("Save your video", b, Some(row().w_full().justify_end().gap(10.0)
                .child(Button::new("Not yet").control_size(ControlSize::Large).variant(ButtonVariant::Ghost).on_press(|s: &mut Ed| s.saving = None).build(k).key("save-no"))
                .child(button(k, &icons::SAVE, "Choose where to save", ButtonVariant::Submit).on_press(|s: &mut Ed, tx: &mut Tx| {
                    let name = format!("{}.mp4", s.project.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-"));
                    tx.save_file(FileDialogOptions { title: "Save your video".into(), directory: videos_dir(), file_name: Some(name), filters: vec![("Video".into(), vec!["mp4".into()])], ..Default::default() },
                        |s: &mut Ed, r, _: &mut Tx| match r { Ok(Some(p)) => s.export_to(p), Ok(None) => {}, Err(_) => { s.saving = None; s.warn("The save window couldn't open.") } });
                }).build(k).key("save-go"))))
        }
        Saving::Working => {
            let p = s.progress();
            ("Making your video", col().gap(14.0).child(Progress::new(Some(p)).build(k)).child(note(format!("{}% done. You can leave this open and do something else.", (p * 100.0) as u32))),
                Some(row().w_full().justify_end().child(Button::new("Stop").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(Ed::stop_save).build(k).key("save-stop"))))
        }
        Saving::Done(path) => {
            let (p1, p2) = (path.clone(), path.clone());
            let mut b = col().gap(14.0).child(note(format!("Saved as {}. Now post it:", path.file_name().unwrap_or_default().to_string_lossy())));
            let mut sites = row().gap(10.0);
            for (name, url) in [("YouTube", "https://www.youtube.com/upload"), ("Instagram", "https://www.instagram.com/"), ("TikTok", "https://www.tiktok.com/upload"), ("Facebook", "https://www.facebook.com/")] {
                sites = sites.child(Button::new(name).control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(move |_: &mut Ed, tx: &mut Tx| { let _ = tx.open_url(url); }).build(k).key(format!("post-{name}")));
            }
            b = b.child(sites);
            let credits = export::credits(&s.project);
            if !credits.is_empty() {
                let c = credits.clone();
                b = b.child(col().gap(8.0).padding(14.0).radius(12.0).fill(k.c.layer_02).child(note("Some sounds or clips ask for a thank-you. Paste this in the description:".into())).child(text(credits).font(k.ty.ui).color(k.c.text_base).wrap())
                    .child(row().child(Button::new("Copy the credits").variant(ButtonVariant::Outline).on_press(move |s: &mut Ed, tx: &mut Tx| { tx.copy(c.clone()); s.say("Copied."); }).build(k).key("copy-credits"))));
            }
            ("Your video is ready", b, Some(row().w_full().justify_end().gap(10.0)
                .child(Button::new("Watch it").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(move |s: &mut Ed, tx: &mut Tx| if tx.open_path(&p1).is_err() { s.warn("The video couldn't be opened.") }).build(k).key("save-watch"))
                .child(Button::new("Show the file").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(move |s: &mut Ed, tx: &mut Tx| if tx.reveal_path(&p2).is_err() { s.warn("The folder couldn't be opened.") }).build(k).key("save-show"))
                .child(Button::new("Done").control_size(ControlSize::Large).variant(ButtonVariant::Submit).on_press(|s: &mut Ed| s.saving = None).build(k).key("save-done"))))
        }
        Saving::Failed(why) => ("The video wasn't saved", note(why.clone()), Some(row().w_full().justify_end().gap(10.0)
            .child(Button::new("Close").control_size(ControlSize::Large).variant(ButtonVariant::Ghost).on_press(|s: &mut Ed| s.saving = None).build(k).key("save-close"))
            .child(Button::new("Try again").control_size(ControlSize::Large).variant(ButtonVariant::Submit).on_press(|s: &mut Ed| s.saving = Some(Saving::Choosing)).build(k).key("save-again")))),
    };
    let working = *v == Saving::Working;
    let mut d = Dialog::new("saving", title).open(true).width(560.0).fit().body_padded(true).click_outside(false).close_button(!working).on_close(|s: &mut Ed| if s.saving != Some(Saving::Working) { s.saving = None }).child(body);
    if let Some(f) = foot { d = d.footer(f); }
    d.build(k, layer);
}

/// Keyboard shortcuts, the same ones other editors use.
pub fn on_key(s: &mut Ed, e: &KeyEvent, _: &mut Tx) -> bool {
    if s.home || s.saving.is_some() { return false; }
    if s.take.is_some() {
        match &e.key {
            Key::Escape => s.drop_take(),
            Key::Text(t) if t == " " => s.end_take(),
            _ => {}
        }
        return true;
    }
    if s.tube.pick.is_some() { return picker::key(s, e); }
    let cmd = |c| e.is_command(c);
    if cmd('z') { if e.mods.shift { s.redo() } else { s.undo() } }
    else if cmd('y') { s.redo() }
    else if cmd('c') { s.copy() }
    else if cmd('v') { s.paste() }
    else if cmd('d') { s.duplicate() }
    else if cmd('b') { s.split() }
    else if cmd('s') { s.save(); s.say("Saved. The app also does this by itself.") }
    else if cmd('e') { s.start_save() }
    else {
        match &e.key {
            Key::Text(t) if t == " " => s.toggle_play(),
            Key::Text(t) if t.eq_ignore_ascii_case("s") => s.split(),
            Key::Delete | Key::Backspace => s.delete(),
            Key::Left => s.step(if e.mods.shift { -1.0 } else { -FRAME }),
            Key::Right => s.step(if e.mods.shift { 1.0 } else { FRAME }),
            Key::Home => s.seek(0.0),
            Key::End => { let t = s.project.len(); s.seek(t) }
            Key::Escape => s.select(None),
            _ => return false,
        }
    }
    true
}

pub(crate) fn thumb(p: Option<&Pixels>, w: f32, h: f32, k: &Kit) -> El {
    let e = el().size(w, h).radius(10.0).fill(k.c.layer_03);
    match p { Some(p) => e.pixels_fit(p, rune::SurfaceFit::Fill).clip_rounded(10.0), None => e }
}
