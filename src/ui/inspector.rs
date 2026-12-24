//! The right side: settings for whatever was clicked.

use super::*;
use crate::render::text::{ANIMS, STYLES};
use rune_kit::{Slider, Switch, TextArea};

const W: f32 = 272.0;
const IN: f32 = W - 32.0;

fn section(k: &Kit, t: &str) -> El { text(t.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted) }

#[allow(clippy::too_many_arguments)]
fn slide(k: &Kit, key: &'static str, name: &'static str, v: f32, lo: f32, hi: f32, shown: String, f: impl Fn(&mut Ed, f32) + 'static) -> El {
    col().w_full().gap(5.0)
        .child(row().w_full().child(text(name).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0)).child(text(shown.clone()).font(k.ty.ui).color(k.c.text_muted)))
        .child(Slider::new(key, v).range(lo..=hi).label(name).hide_label().value_text(shown).width(IN).fill().on_change(move |s: &mut Ed, v, done| { f(s, v); if done { s.history.seal(); } }).build(k))
}
pub(super) fn switch(k: &Kit, key: &'static str, name: &'static str, more: &'static str, on: bool, f: impl Fn(&mut Ed) + 'static) -> El {
    let c = col().w_full().gap(4.0).child(row().w_full().items_center().child(text(name).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
        .child(Switch::new(on).key(key).label(name).hide_label().on_toggle(move |s: &mut Ed| f(s)).build(k)));
    if more.is_empty() { c } else { c.child(text(more).font(k.ty.ui).color(k.c.text_muted).wrap().w(IN)) }
}
fn percent(v: f32) -> String { format!("{:.0}%", v * 100.0) }
fn signed(v: f32) -> String { let n = (v * 100.0).round(); if n == 0.0 { "0".into() } else { format!("{n:+.0}") } }

fn chip(k: &Kit, what: &'static str, name: &str, clear: impl Fn(&mut Ed) + 'static) -> El {
    row().key(format!("chip-{what}")).w_full().h(38.0).pl(12.0).pr(4.0).items_center().radius(10.0).fill(k.c.layer_02)
        .child(text(what).font(k.ty.ui).color(k.c.text_muted).w(76.0)).child(text(name.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).max_lines(1).grow(1.0))
        .child(el().key(format!("chip-{what}-off")).size(30.0, 30.0).center().radius(15.0).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(format!("Remove {name}")).focusable(true).child(icon(&icons::CLOSE, 14.0).color(k.c.icon_muted)).on_press(move |s: &mut Ed| clear(s)))
}

pub fn inspector(k: &Kit, s: &Ed) -> El {
    let (title, body) = if let Some(c) = s.selected_clip() { (if c.media == Media::Photo { "Photo" } else { "Video clip" }, clip(k, s, c)) }
        else if let Some(w) = s.selected_words() { (if w.style == "Sticker" { "Sticker" } else if w.caption { "Captions" } else { "Words" }, words(k, s, w)) }
        else if let Some(x) = s.selected_sound() { (match x.kind { SoundKind::Music => "Music", SoundKind::Voice => "Voice", SoundKind::Effect => "Sound" }, sound(k, x).children(star(k, s))) }
        else if let Some(m) = s.selected_moment() { ("Moment", moment(k, m)) }
        else if let Some(o) = s.selected_overlay() { ("On top", overlay(k, s, o)) }
        else {
            let tip = |a: &str, b: &str| col().gap(2.0).child(text(a.to_owned()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base)).child(text(b.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap().w(IN));
            ("Click something to change it", col().gap(16.0).child(tip("Clips, words and sounds", "Click one in the strip below and its settings show here."))
                .child(tip("Cut out a part", "Move the line to where it starts and press Cut. Do the same where it ends. Click the middle piece and press Delete."))
                .child(tip("Made a mistake?", "Press Undo at the top, as many times as you like. Everything saves by itself.")))
        };
    col().key("inspector").w(W).h_full().min_h(0.0).fill(k.c.layer_01).border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_muted)
        .child(col().key(format!("inspector-{:?}", s.sel)).w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).px(16.0).py(16.0).gap(14.0)
            .child(text(title).font(big(k, 18.0)).color(k.c.text_base).wrap().w(IN)).child(body))
}

/// Keeps this piece for other videos.
fn star(k: &Kit, s: &Ed) -> Option<El> {
    let on = s.is_favourite()?;
    let (i, name) = if on { (&icons::STARRED, "In your favourites") } else { (&icons::STAR, "Save as a favourite") };
    Some(Button::new(name).variant(ButtonVariant::Outline).control_size(ControlSize::Large).leading(icon(i, 18.0).color(if on { Color::srgb(PICKED) } else { k.c.icon_base }))
        .on_press(Ed::toggle_favourite).build(k).w_full().key("star").help(if on { "Press to take it out" } else { "Use this piece again in another video" }))
}

fn clip(k: &Kit, s: &Ed, c: &Clip) -> El {
    let video = c.media == Media::Video;
    let mut b = col().w_full().gap(16.0).children(star(k, s));
    if video && c.has_audio {
        b = b.child(slide(k, "volume", "Loudness", c.loudness(), 0.0, 2.0, if c.loudness() < 0.005 { "Silent".into() } else { percent(c.volume) }, |s, v| s.clip(Some("volume"), false, |c| { c.volume = v; c.mute = false; })))
            .child(switch(k, "mute", "Mute this clip", "", c.mute, |s| s.clip(None, false, |c| c.mute = !c.mute)));
        if s.project.clips.iter().filter(|c| c.has_audio).count() > 1 {
            b = b.child(Button::new(if s.all_muted() == Some(true) { "Unmute all clips" } else { "Mute all clips" }).variant(ButtonVariant::Outline).control_size(ControlSize::Large).on_press(Ed::mute_all).build(k).w_full().key("mute-every"));
        }
    }
    if video {
        let speeds = [0.5, 1.0, 1.5, 2.0, 4.0];
        let at = speeds.iter().position(|x| (*x - c.speed).abs() < 0.01);
        b = b.child(col().gap(6.0).child(section(k, "Speed, times normal")).child(SegmentedControl::new(&["½", "1", "1½", "2", "4"], at).label("Speed").width(Some(IN)).on_pick(move |s: &mut Ed, i, _: &mut Tx| s.clip(None, true, |c| c.speed = speeds[i])).build(k).key("speed")));
        if c.has_audio { b = b.child(button(k, &icons::PAUSES, "Remove the pauses", ButtonVariant::Outline).on_press(Ed::remove_pauses).build(k).w_full().key("pauses")); }
    } else {
        b = b.child(slide(k, "photo-len", "How long", c.len() as f32, 0.5, 15.0, format!("{:.1} s", c.len()), |s, v| s.clip(Some("photo-len"), true, |c| { c.from = 0.0; c.to = snap(f64::from(v)); c.source_len = c.to; c.speed = 1.0; })));
    }
    let fits = [Fit::Fill, Fit::Blur, Fit::Black];
    let at = fits.iter().position(|f| *f == c.fit);
    b = b.child(col().gap(6.0).child(section(k, "Fit to the screen")).child(SegmentedControl::new(&["Fill", "Blur", "Black"], at).label("Fit").width(Some(IN)).on_pick(move |s: &mut Ed, i, _: &mut Tx| s.clip(None, false, |c| c.fit = fits[i])).build(k).key("fit"))
        .child(row().gap(8.0).child(named(k, &icons::TURN, "Turn", true, |s| s.clip(None, false, |c| c.turn = (c.turn + 1) % 4))).child(named(k, &icons::FLIP, "Flip", true, |s| s.clip(None, false, |c| c.flip = !c.flip)))));
    if video && c.cut.is_none() {
        let mut flow = col().w_full().gap(10.0).child(switch(k, "smooth", "Make it smooth", "Takes out shaky hands, and makes slow motion flow.", c.smooth.is_some(), Ed::make_smooth));
        if let Some(p) = s.smooth_progress(c.id) { flow = flow.child(waiting(k, "Making it smooth", p)); }
        b = b.child(flow);
    }
    b = b.child(background(k, s, c));
    let mut on = col().w_full().gap(6.0);
    let mut any = false;
    if !c.look.is_empty() { any = true; on = on.child(chip(k, "Look", &c.look, |s| s.clip(None, false, |c| c.look.clear()))); }
    if !c.fx.is_empty() { any = true; on = on.child(chip(k, "Effect", &c.fx, |s| s.clip(None, false, |c| c.fx.clear()))); }
    if !c.motion.is_empty() { any = true; on = on.child(chip(k, "Move", &c.motion, |s| s.clip(None, false, |c| c.motion.clear()))); }
    if !c.transition.is_empty() {
        any = true;
        on = on.child(chip(k, "Arrives", &c.transition, |s| s.clip(None, false, |c| c.transition.clear())))
            .child(slide(k, "arrive", "Arriving takes", c.transition_len as f32, 0.15, 2.0, format!("{:.1} s", c.transition_len), |s, v| s.clip(Some("arrive"), false, |c| c.transition_len = f64::from(v))));
    }
    if any { b = b.child(on); }
    b.child(section(k, "Colours"))
        .child(slide(k, "bright", "Brightness", c.bright, -1.0, 1.0, signed(c.bright), |s, v| s.clip(Some("bright"), false, |c| c.bright = v)))
        .child(slide(k, "contrast", "Contrast", c.contrast, -1.0, 1.0, signed(c.contrast), |s, v| s.clip(Some("contrast"), false, |c| c.contrast = v)))
        .child(slide(k, "colour", "Colour", c.colour, -1.0, 1.0, signed(c.colour), |s, v| s.clip(Some("colour"), false, |c| c.colour = v)))
        .child(slide(k, "warmth", "Warmth", c.warmth, -1.0, 1.0, signed(c.warmth), |s, v| s.clip(Some("warmth"), false, |c| c.warmth = v)))
}

fn words(k: &Kit, s: &Ed, w: &Words) -> El {
    let mut b = col().w_full().gap(16.0)
        .child(TextArea::new(&s.words).label("What it says").auto_grow(2, 5).on_edit(|s: &mut Ed| &mut s.words).build(k).w(IN).key("words"))
        .child(slide(k, "size", "Size", w.size, 0.4, 3.0, percent(w.size), |s, v| s.word(Some("size"), |w| w.size = v)));
    let places = [0.16f32, 0.5, 0.76];
    let at = places.iter().position(|y| (*y - w.y).abs() < 0.02);
    b = b.child(col().gap(6.0).child(section(k, "Place")).child(SegmentedControl::new(&["Top", "Middle", "Bottom"], at).label("Place").width(Some(IN)).on_pick(move |s: &mut Ed, i, _: &mut Tx| s.word(None, |w| { w.y = places[i]; w.x = 0.5; })).build(k).key("place")));
    let mut moves = row().w_full().flex_wrap().gap(6.0);
    for (n, _) in ANIMS {
        moves = moves.child(pill(k, "anim", if n.is_empty() { "None" } else { n }, w.anim == *n, move |s| s.word(None, |w| w.anim = (*n).into())));
    }
    b = b.child(col().gap(8.0).child(section(k, "How it moves")).child(moves));
    if w.style != "Sticker" {
        let mut styles = row().w_full().flex_wrap().gap(6.0);
        for st in STYLES.iter().filter(|s| s.name != "Sticker") { styles = styles.child(pill(k, "look", st.name, w.style == st.name, |s| s.word(None, |w| w.style = st.name.into()))); }
        b = b.child(col().gap(8.0).child(section(k, "Style")).child(styles));
        let mut inks = row().w_full().flex_wrap().gap(8.0)
            .child(pill(k, "ink", "As the style", w.colour.is_none(), |s| s.word(None, |w| w.colour = None)));
        for (name, v) in INKS {
            inks = inks.child(dot(k, "ink", name, *v, w.colour == Some(*v), move |s| s.word(None, |w| w.colour = Some(*v))));
        }
        b = b.child(col().gap(8.0).child(section(k, "Colour")).child(inks));
    }
    b
}

fn pill(k: &Kit, group: &str, name: &'static str, on: bool, f: impl Fn(&mut Ed) + 'static) -> El {
    el().key(format!("{group}-{name}")).h(32.0).px(12.0).center().radius(16.0).cursor(Cursor::Pointer).role("button").label(name).a11y_selected(on).focusable(true)
        .fill(if on { Color::srgb(ACCENT) } else { k.c.layer_02 }).hover(k.c.hover).child(text(name).font(k.ty.ui_medium).color(if on { Color::srgb(0xFF_FFFF) } else { k.c.text_base })).on_press(move |s: &mut Ed| f(s))
}

fn sound(k: &Kit, x: &Sound) -> El {
    let mut b = col().w_full().gap(16.0).child(text(x.name.clone()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).wrap().w(IN))
        .child(slide(k, "sound-vol", "Loudness", x.volume, 0.0, 2.0, percent(x.volume), |s, v| s.sound(Some("sound-vol"), |x| x.volume = v)));
    if x.source_len > x.len + 0.3 || x.from > 0.0 {
        let most = (x.source_len - x.len).max(0.1) as f32;
        b = b.child(slide(k, "sound-from", "Start from", x.from as f32, 0.0, most, clock(x.from), |s, v| s.sound(Some("sound-from"), |x| x.from = f64::from(v))));
    }
    let kinds = [SoundKind::Effect, SoundKind::Music, SoundKind::Voice];
    let at = kinds.iter().position(|y| *y == x.kind);
    b = b.child(col().gap(6.0).child(section(k, "This is")).child(SegmentedControl::new(&["A sound", "Music", "A voice"], at).label("This is").width(Some(IN)).on_pick(move |s: &mut Ed, i, _: &mut Tx| s.sound(None, |x| x.kind = kinds[i])).build(k).key("sound-kind"))
        .child(text("Music gets quieter by itself when somebody talks.").font(k.ty.ui).color(k.c.text_muted).wrap().w(IN)));
    if x.kind == SoundKind::Music {
        b = b.child(switch(k, "guide", "Only to help me edit", "Leaves this song out of the file, so you can add it in Instagram or TikTok, where it is allowed.", x.guide_only, |s| s.sound(None, |x| x.guide_only = !x.guide_only)));
    }
    if !x.credit.is_empty() { b = b.child(text("This sound's maker asks for a thank-you. The words to paste are shown when you save the video.").font(k.ty.ui).color(k.c.text_muted).wrap().w(IN)); }
    b
}

fn moment(k: &Kit, m: &Moment) -> El {
    let mut b = col().w_full().gap(10.0).child(text(m.name.clone()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base))
        .child(slide(k, "moment-len", "How long", m.len as f32, 0.3, 12.0, format!("{:.1} s", m.len), |s, v| s.moment(Some("moment-len"), |m| m.len = snap(f64::from(v)))));
    if !m.motion.is_empty() { b = b.child(chip(k, "Move", &m.motion, |s| s.moment(None, |m| m.motion.clear()))); }
    if !m.fx.is_empty() { b = b.child(chip(k, "Effect", &m.fx, |s| s.moment(None, |m| m.fx.clear()))); }
    if !m.look.is_empty() { b = b.child(chip(k, "Look", &m.look, |s| s.moment(None, |m| m.look.clear()))); }
    b.child(text("Open Effects to swap these. The sound and words can be clicked and changed on their own.").font(k.ty.ui).color(k.c.text_muted).wrap().w(IN))
}

/// How far slow work has come.
fn waiting(k: &Kit, what: &str, p: f32) -> El {
    col().w_full().gap(8.0).child(Progress::new(Some(p)).build(k))
        .child(text(format!("{what}… {}%. You can carry on editing.", (p * 100.0) as u32)).font(k.ty.ui).color(k.c.text_muted).wrap().w(IN).key("cut-wait"))
}

/// Taking away what is behind the people, and what to put there.
fn background(k: &Kit, s: &Ed, x: &Clip) -> El {
    let mut b = col().w_full().gap(10.0).child(switch(k, "cut-out", "Remove background", if x.cut.is_some() { "" } else { "Keeps the person and changes what is behind them. No green screen needed." }, x.cut.is_some(), Ed::cut_out));
    if x.cut.is_none() { return b; }
    if let Some(p) = s.cut_progress(x.id) { b = b.child(waiting(k, "Finding the person", p)); }
    let photo = matches!(x.behind, Behind::Photo { .. });
    b = b.child(section(k, "Behind the person")).child(row().w_full().flex_wrap().gap(6.0)
        .child(pill(k, "behind", "Blur", x.behind == Behind::Blur, |s| s.behind(Behind::Blur)))
        .child(el().key("behind-photo").h(32.0).px(12.0).center().radius(16.0).cursor(Cursor::Pointer).role("button").label("Your photo").a11y_selected(photo).focusable(true)
            .fill(if photo { c(ACCENT) } else { k.c.layer_02 }).hover(k.c.hover).child(text("Your photo…").font(k.ty.ui_medium).color(if photo { c(WHITE) } else { k.c.text_base }))
            .on_press(|_: &mut Ed, tx: &mut Tx| {
                let kinds = ["jpg", "jpeg", "png", "heic", "heif", "webp", "bmp"].map(str::to_owned).to_vec();
                tx.open_files(FileDialogOptions { title: "Choose a photo to go behind".into(), filters: vec![("Photos".into(), kinds)], ..Default::default() }, |s: &mut Ed, r, _: &mut Tx| match r {
                    Ok(Some(mut f)) if !f.is_empty() => s.behind_photo(f.remove(0)),
                    Ok(_) => {}
                    Err(_) => s.warn("The file window couldn't open."),
                });
            })));
    let mut colours = row().w_full().gap(8.0);
    for (name, v) in COLOURS {
        colours = colours.child(dot(k, "behind", name, *v, x.behind == Behind::Colour(*v), move |s| s.behind(Behind::Colour(*v))));
    }
    b.child(colours)
}

/// A round colour to press.
fn dot(k: &Kit, group: &str, name: &'static str, v: [u8; 3], on: bool, f: impl Fn(&mut Ed) + 'static) -> El {
    el().key(format!("{group}-{name}")).size(28.0, 28.0).radius(14.0).fill(c(u32::from_be_bytes([0, v[0], v[1], v[2]]))).border(if on { 3.0 } else { 1.0 }, if on { c(PICKED) } else { k.c.border_base }).cursor(Cursor::Pointer).role("button").label(name).help(name).a11y_selected(on).focusable(true)
        .on_press(move |s: &mut Ed| f(s))
}

/// Colours for words that read well over video.
const INKS: &[(&str, [u8; 3])] = &[("White", [255, 255, 255]), ("Black", [20, 18, 24]), ("Saffron", [255, 153, 51]), ("Yellow", [255, 214, 10]), ("Red", [255, 69, 58]), ("Pink", [255, 105, 160]), ("Purple", [175, 110, 255]), ("Blue", [70, 150, 255]), ("Green", [52, 199, 89])];
const COLOURS: &[(&str, [u8; 3])] = &[("White", [255, 255, 255]), ("Black", [0, 0, 0]), ("Cream", [245, 232, 208]), ("Pink", [248, 187, 208]), ("Yellow", [255, 213, 79]), ("Green", [102, 187, 106]), ("Blue", [66, 133, 244])];

fn overlay(k: &Kit, s: &Ed, o: &Overlay) -> El {
    let mut cut = col().w_full().gap(10.0).child(switch(k, "cut-out", "Remove background", "Keeps only the person. No green screen needed.", o.cut.is_some(), Ed::cut_out));
    if let Some(p) = s.cut_progress(o.id) { cut = cut.child(waiting(k, "Finding the person", p)); }
    col().w_full().gap(16.0)
        .child(slide(k, "top-size", "Size", o.scale, 0.1, 1.5, percent(o.scale), |s, v| s.overlay(Some("top-size"), |o| o.scale = v)))
        .child(switch(k, "round", "Make it round", "", o.round, |s| s.overlay(None, |o| o.round = !o.round)))
        .child(cut)
        .child(switch(k, "green", "Remove green background", "For clips filmed in front of a green screen.", o.green, |s| s.overlay(None, |o| o.green = !o.green)))
        .child(text("Drag it on the video to move it.").font(k.ty.ui).color(k.c.text_muted))
}
