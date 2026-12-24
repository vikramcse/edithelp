//! The window for choosing a part of a YouTube video.

use super::*;

/// Yellow, like the ends of a clip on the timeline.
const EDGE: f32 = 14.0;

fn time(t: f64) -> String { clock(t).split('.').next().unwrap_or_default().to_owned() }

/// A row of pictures from `a` to `b`, with everything outside the chosen part darker.
fn strip(k: &Kit, s: &Ed, key: &str, w: f32, h: f32, (a, b): (f64, f64)) -> El {
    let t = &s.tube;
    let v = t.video.as_ref().map_or(1.6, |v| v.aspect);
    let tile = (h * v as f32).max(20.0);
    let x = |at: f64| (((at - a) / (b - a)) as f32 * w).clamp(0.0, w);
    let mut pictures = el().absolute(0.0, 0.0).size(w, h).radius(8.0).fill(k.c.layer_03).clip_rounded(8.0);
    for i in 0..(w / tile).ceil() as usize {
        let left = i as f32 * tile;
        if let Some(p) = t.picture(a + f64::from((left + tile / 2.0).min(w) / w) * (b - a)) { pictures = pictures.child(el().absolute(left, 0.0).size(tile, h).pixels_fit(p, rune::SurfaceFit::Fill)); }
    }
    let (from, to) = (x(t.from), x(t.to));
    let dark = c(0).alpha(0.62);
    pictures = pictures.child(el().absolute(0.0, 0.0).size(from, h).fill(dark)).child(el().absolute(to, 0.0).size(w - to, h).fill(dark));
    el().key(key.to_owned()).size(w, h).child(pictures)
}

/// Where the video is now.
fn needle(s: &Ed, w: f32, h: f32, (a, b): (f64, f64)) -> Option<El> {
    let at = s.tube.pick.as_ref()?.at;
    (at >= a - 0.01 && at <= b + 0.01).then(|| el().absolute((((at - a) / (b - a)) as f32 * w - 1.0).clamp(0.0, w - 2.0), -4.0).size(2.0, h + 8.0).radius(1.0).fill(c(WHITE)).inert())
}

pub fn picker(k: &Kit, s: &Ed, (vw, vh): (f32, f32), layer: &mut Vec<El>) {
    let (Some(v), Some(p)) = (&s.tube.video, &s.tube.pick) else { return };
    let w = (vw - 80.0).clamp(640.0, 960.0);
    let iw = w - 32.0;
    let quiet = |t: String| text(t).font(k.ty.ui).color(k.c.text_muted);
    let whole = p.view.1 - p.view.0 < v.secs - 0.5;

    // The picture, as big as the window allows.
    let ph = (vh - if whole { 500.0 } else { 416.0 }).clamp(190.0, 460.0);
    let pw = (ph * v.aspect as f32).min(iw);
    let mut screen = el().size(pw, (pw / v.aspect as f32).round()).radius(8.0);
    // The player pads to a shape of its own, so fill to cut that away again.
    if let Some(p) = p.picture().or_else(|| s.tube.picture(p.at)) { screen = screen.pixels_fit(p, rune::SurfaceFit::Fill).clip_rounded(8.0); }
    let can = p.player.is_some();
    let mut stage = el().key("tube-screen").w(iw).h(ph).radius(10.0).fill(c(VIEWER)).center().child(screen);
    if can {
        stage = stage.cursor(Cursor::Pointer).role("button").label(if p.playing() { "Pause" } else { "Play" }).on_press(Ed::tube_play);
        if !p.playing() { stage = stage.child(el().absolute(iw / 2.0 - 30.0, ph / 2.0 - 30.0).size(60.0, 60.0).radius(30.0).center().fill(c(0).alpha(0.55)).inert().child(icon(&icons::PLAY, 28.0).color(c(WHITE)))); }
        else if p.waiting { stage = stage.child(el().absolute(12.0, 12.0).px(10.0).py(5.0).radius(8.0).fill(c(0).alpha(0.6)).inert().child(text("Loading…").font(k.ty.ui).color(c(WHITE)))); }
    }

    let small = |label: &'static str, key: &'static str, f: fn(&mut Ed)| Button::new(label).control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(f).build(k).key(key);
    let mut controls = row().w(iw).gap(10.0).items_center();
    if can {
        controls = controls.child(el().key("tube-play").size(40.0, 40.0).radius(20.0).center().fill(k.c.layer_03).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(if p.playing() { "Pause" } else { "Play" }).focusable(true)
            .child(icon(if p.playing() { &icons::PAUSE } else { &icons::PLAY }, 18.0).color(k.c.icon_base)).on_press(Ed::tube_play));
    }
    controls = controls.child(text(time(p.at)).font(sized(k.ty.ui_medium, 16.0, 22.0)).color(k.c.text_base).w(58.0))
        .child(small("Start here", "tube-start", |s| s.tube_mark(true)).help("The part starts at the moment you see")).child(small("End here", "tube-end", |s| s.tube_mark(false)).help("The part ends at the moment you see"))
        .child(el().grow(1.0));
    let len = s.tube.to - s.tube.from;
    let long = if len < 9.95 { format!("{len:.1} seconds") } else if len < 90.0 { format!("{len:.0} seconds") } else { format!("{} minutes", time(len)) };
    controls = controls.child(text(format!("{} to {}", time(s.tube.from), time(s.tube.to))).font(sized(k.ty.ui_medium, 16.0, 22.0)).color(k.c.text_base).key("tube-times")).child(quiet(long));
    if can { controls = controls.child(small("Play this part", "tube-try", Ed::tube_try)); }

    let mut body = col().w(iw).gap(12.0).child(stage).child(controls);
    if whole {
        let (all, secs) = ((0.0, v.secs), v.secs);
        let to = move |d: &Drag| f64::from((d.x / iw).clamp(0.0, 1.0)) * secs;
        let (a, b) = ((s.tube.from / secs) as f32 * iw, (s.tube.to / secs) as f32 * iw);
        let strip = strip(k, s, "tube-all", iw, 46.0, all).cursor(Cursor::Pointer).label("The whole video")
            .child(el().absolute((a - 2.0).max(0.0), -2.0).size((b - a + 4.0).max(6.0), 50.0).radius(4.0).border(2.0, Color::srgb(PICKED)).inert())
            .children(needle(s, iw, 46.0, all))
            .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| if d.phase != Phase::Up { s.tube_move(to(d)); });
        body = body.child(col().gap(6.0).child(quiet(format!("The whole video, {} long. Click where your part begins.", time(v.secs)))).child(strip));
    }
    let (view, h) = (p.view, 64.0);
    let x = |at: f64| ((at - view.0) / (view.1 - view.0)) as f32 * iw;
    let (a, b) = (x(s.tube.from).clamp(0.0, iw), x(s.tube.to).clamp(0.0, iw));
    let secs = move |x: f32| f64::from(x / iw) * (view.1 - view.0);
    let mut close = strip(k, s, "tube-near", iw, h, view).cursor(Cursor::Pointer).label("Close-up of your part")
        .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| if d.phase != Phase::Up { s.tube_seek(view.0 + secs(d.x.clamp(0.0, iw))); });
    if s.tube.from < view.1 && s.tube.to > view.0 {
        close = close.child(el().absolute(a, 0.0).size((b - a).max(2.0), h).radius(8.0).border(3.0, Color::srgb(PICKED)).inert());
    }
    close = close.children(needle(s, iw, h, view));
    for start in [true, false] {
        let at = if start { s.tube.from } else { s.tube.to };
        if at < view.0 - 0.01 || at > view.1 + 0.01 { continue; }
        let left = if start { a } else { b - EDGE };
        close = close.child(el().key(if start { "tube-left" } else { "tube-right" }).absolute(left, 0.0).size(EDGE, h).radius(6.0).cursor(Cursor::ResizeEw).fill(Color::srgb(PICKED)).center().label(if start { "Drag to change where it starts" } else { "Drag to change where it ends" })
            .child(el().size(2.0, 22.0).radius(1.0).fill(Color::srgb(0x2A_2000)))
            .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| s.tube_drag(start, d.phase, secs(d.dx))));
    }
    let ends = row().w(iw).child(quiet(time(view.0))).child(el().grow(1.0)).child(quiet(time(view.1)));
    body = body.child(col().gap(6.0).child(quiet("Drag the yellow ends to make your part longer or shorter.".into())).child(close).child(ends));
    if let Some(e) = &s.tube.error { body = body.child(text(e.clone()).font(k.ty.ui).color(k.c.danger.fg).wrap().w(iw).key("tube-error")); }

    let foot = row().w_full().gap(10.0).items_center();
    let foot = if let Some(what) = s.tube.working {
        foot.child(quiet(what.into())).child(el().grow(1.0)).child(small("Stop", "tube-stop", Ed::tube_stop))
    } else {
        let sound_first = s.tab == Tab::Sounds;
        let look = |on: bool| if on { ButtonVariant::Submit } else { ButtonVariant::Outline };
        let clip = button(k, &icons::PLUS, "Add the clip", look(!sound_first)).on_press(|s: &mut Ed| s.tube_get(false)).build(k).key("tube-clip");
        let sound = button(k, &icons::SOUND, "Add only the sound", look(sound_first)).on_press(|s: &mut Ed| s.tube_get(true)).build(k).key("tube-sound");
        let (first, main) = if sound_first { (clip, sound) } else { (sound, clip) };
        foot.child(el().grow(1.0).min_w(0.0).child(quiet(if v.free { format!("Free to use if you thank {}. The words to paste are shown when you save.", v.by) } else { format!("This belongs to {}. YouTube or Instagram may mute or block a video that uses it.", v.by) }).wrap())).child(first).child(main)
    };
    Dialog::new("tube-pick", v.title.clone()).open(true).width(w).fit().body_padded(true).click_outside(false).close_button(true).on_close(Ed::tube_leave).child(body).footer(foot).build(k, layer);
}

/// Keys while the window is open.
pub fn key(s: &mut Ed, e: &KeyEvent) -> bool {
    let step = if e.mods.shift { 5.0 } else { 1.0 };
    let at = s.tube.pick.as_ref().map_or(0.0, |p| p.at);
    match &e.key {
        Key::Text(t) if t == " " => s.tube_play(),
        Key::Left => s.tube_seek(at - step),
        Key::Right => s.tube_seek(at + step),
        Key::Escape => s.tube_leave(),
        _ => {}
    }
    true
}
