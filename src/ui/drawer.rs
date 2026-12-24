//! The panel beside the tabs: everything that can be added.

use super::*;
use crate::favourites::Favourite;
use crate::online::{Found, SITES};
use crate::render::{MOTIONS, color::LOOKS, fx::FX, text::STYLES, transition::TRANSITIONS};
use crate::sfx;
use rune_kit::TextArea;

const W: f32 = 312.0;
const IN: f32 = W - 32.0;

fn head(k: &Kit, t: &str) -> El { text(t.to_owned()).font(big(k, 18.0)).color(k.c.text_base) }
fn sub(k: &Kit, t: &str) -> El { text(t.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap().w(IN) }
fn group(k: &Kit, t: &str) -> El { text(t.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted).pt(6.0) }

pub fn drawer(k: &Kit, s: &Ed) -> El {
    let body = match s.tab {
        Tab::Add => add(k, s),
        Tab::Sounds => sounds(k, s),
        Tab::Words => words(k, s),
        Tab::Stickers => stickers(k),
        Tab::Moments => moments(k),
        Tab::Effects => effects(k, s),
    };
    col().key("drawer").w(W).h_full().min_h(0.0).fill(k.c.layer_01).border_sides([0.0, 1.0, 0.0, 0.0], k.c.border_muted)
        .child(col().key(format!("drawer-{:?}-{:?}", s.tab, s.fx_tab)).w_full().grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).px(16.0).py(16.0).gap(12.0).child(body))
}

/// Paste a link, choose the part, and take the clip or only its sound.
fn youtube(k: &Kit, s: &Ed, sound_first: bool) -> El {
    let t = &s.tube;
    if !t.open {
        return button(k, &icons::TUBE, if sound_first { "Sound from YouTube" } else { "Clip from YouTube" }, ButtonVariant::Outline).on_press(|s: &mut Ed| s.tube.open = true).build(k).w_full().key("tube-open");
    }
    const IN2: f32 = IN - 24.0;
    let small = |t: String| text(t).font(k.ty.ui).color(k.c.text_muted).wrap().w(IN2);
    let mut c = col().key("tube").w_full().padding(12.0).gap(10.0).radius(12.0).fill(k.c.layer_02)
        .child(row().w_full().items_center().child(text("From YouTube").font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).grow(1.0))
            .child(el().key("tube-close").size(28.0, 28.0).center().radius(14.0).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label("Close").focusable(true).child(icon(&icons::CLOSE, 14.0).color(k.c.icon_muted)).on_press(|s: &mut Ed| { s.tube_stop(); s.tube.open = false; })))
        .child(TextInput::new(&t.link).label("YouTube link").placeholder("Paste the link here").width(Some(IN2)).on_edit(|s: &mut Ed| &mut s.tube.link).on_submit(|s: &mut Ed, _: &mut Tx| s.tube_look()).build(k).key("tube-link"));
    if let Some(w) = t.working {
        return c.child(small(w.into())).child(Button::new("Stop").variant(ButtonVariant::Outline).on_press(Ed::tube_stop).build(k).key("tube-stop"));
    }
    if let Some(e) = &t.error { c = c.child(text(e.clone()).font(k.ty.ui).color(k.c.danger.fg).wrap().w(IN2).key("tube-error")); }
    let Some(v) = &t.video else {
        return c.child(Button::new("Find it").control_size(ControlSize::Large).variant(ButtonVariant::Submit).on_press(Ed::tube_look).build(k).w_full().key("tube-find"));
    };
    let time = |name: &'static str, key: &'static str, v: &rune::TextEdit, f: fn(&mut Ed) -> &mut rune::TextEdit| col().gap(4.0).child(text(name).font(k.ty.small).color(k.c.text_muted))
        .child(TextInput::new(v).label(name).placeholder("0:10").width(Some((IN2 - 10.0) / 2.0)).on_edit(f).build(k).key(key));
    let clip = button(k, &icons::PLUS, "Add the clip", if sound_first { ButtonVariant::Outline } else { ButtonVariant::Submit }).on_press(|s: &mut Ed| s.tube_get(false)).build(k).w_full().key("tube-clip");
    let sound = button(k, &icons::SOUND, "Add only the sound", if sound_first { ButtonVariant::Submit } else { ButtonVariant::Outline }).on_press(|s: &mut Ed| s.tube_get(true)).build(k).w_full().key("tube-sound");
    c = c.child(col().gap(2.0).child(text(v.title.clone()).font(k.ty.ui_medium).color(k.c.text_base).wrap().max_lines(2).w(IN2)).child(small(format!("{} · {} long", v.by, clock(v.secs).split('.').next().unwrap_or_default()))))
        .child(row().gap(10.0).child(time("Start", "tube-from", &t.from, |s| &mut s.tube.from)).child(time("End", "tube-to", &t.to, |s| &mut s.tube.to)));
    let (a, b) = if sound_first { (sound, clip) } else { (clip, sound) };
    c.child(a).child(b)
        .child(small(if v.free { format!("Free to use if you thank {}. The words to paste are shown when you save.", v.by) } else { format!("This belongs to {}. YouTube or Instagram may mute or block a video that uses it.", v.by) }))
        .child(Button::new("Use another link").variant(ButtonVariant::Ghost).on_press(|s: &mut Ed| { s.tube.video = None; s.tube.error = None; s.tube.link = rune::TextEdit::new(""); }).build(k).key("tube-again"))
}

fn add(k: &Kit, s: &Ed) -> El {
    let mut c = col().w_full().gap(12.0).child(head(k, "Add to your video"))
        .child(button(k, &icons::ADD, "Videos, photos or music", ButtonVariant::Submit).on_press(|_: &mut Ed, tx: &mut Tx| choose_files(tx, false)).build(k).w_full().key("add-files"))
        .child(sub(k, "You can also drag files in from a folder."))
        .child(Button::new("Put a photo or video on top").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(|s: &mut Ed, tx: &mut Tx| if s.project.is_empty() { s.say("Add your main video first.") } else { choose_files(tx, true) }).build(k).w_full().key("add-top"))
        .child(youtube(k, s, false));
    let kept: Vec<_> = s.favourites.iter().enumerate().filter(|(_, f)| !f.is_sound()).collect();
    if !kept.is_empty() { c = c.child(group(k, "Your favourites")); }
    for (i, f) in kept { c = c.child(favourite(k, s, i, f)); }
    c = c.child(group(k, "End cards"));
    for name in CARDS {
        c = c.child(row().key(format!("card-{name}")).w_full().h(44.0).px(14.0).items_center().radius(10.0).fill(k.c.layer_02).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(*name).focusable(true)
            .child(text(*name).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).grow(1.0)).child(icon(&icons::PLUS, 16.0).color(k.c.icon_muted)).on_press(move |s: &mut Ed| s.add_card(name)));
    }
    c.child(sub(k, "You can change what a card says afterwards."))
}

/// A piece kept from another video: press it to add it to this one.
fn favourite(k: &Kit, s: &Ed, i: usize, f: &Favourite) -> El {
    let name = f.name();
    let round = |key: &str, label: String, help: &'static str| el().key(format!("fav-{i}-{key}")).size(34.0, 34.0).center().radius(17.0).cursor(Cursor::Pointer).role("button").label(label).help(help).focusable(true);
    let face = match f {
        Favourite::Clip(c) => {
            let strip = s.strips.get(&c.path).filter(|v| !v.is_empty());
            let n = |v: &Vec<Pixels>| ((c.from / c.source_len.max(0.01)) * v.len() as f64) as usize;
            thumb(strip.map(|v| &v[n(v).min(v.len() - 1)]), 44.0, 44.0, k)
        }
        Favourite::Sound(_) => round("hear", format!("Listen to {name}"), "Listen").hover(k.c.hover).child(icon(&icons::PLAY, 15.0).color(k.c.icon_base)).on_press(move |s: &mut Ed| s.hear_favourite(i)),
    };
    row().key(format!("fav-{i}")).w_full().h(56.0).px(6.0).gap(8.0).items_center().radius(10.0).fill(k.c.layer_02).child(face)
        .child(col().grow(1.0).min_w(0.0).child(text(name.clone()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).max_lines(1).w(IN - 146.0))
            .child(text(format!("{:.1} s", f.len())).font(k.ty.small).color(k.c.text_muted)))
        .child(round("drop", format!("Take {name} out of your favourites"), "Take out of favourites").hover(k.c.hover).child(icon(&icons::STARRED, 17.0).color(Color::srgb(PICKED))).on_press(move |s: &mut Ed| s.drop_favourite(i)))
        .child(round("add", format!("Add {name}"), "Add to the video").fill(Color::srgb(ACCENT)).child(icon(&icons::PLUS, 17.0).color(Color::srgb(0xFF_FFFF))).on_press(move |s: &mut Ed| s.add_favourite(i)))
}

fn line(k: &Kit, key: String, face: &str, name: &str, small: Option<String>, listen: impl Fn(&mut Ed) + 'static, put: impl Fn(&mut Ed) + 'static) -> El {
    let mut names = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).max_lines(1).w(IN - 128.0));
    if let Some(t) = small { names = names.child(text(t).font(k.ty.small).color(k.c.text_muted).max_lines(1).w(IN - 128.0)); }
    row().key(key.clone()).w_full().h(48.0).pl(12.0).pr(6.0).gap(10.0).items_center().radius(10.0).fill(k.c.layer_02)
        .child(text(face.to_owned()).font(sized(k.ty.ui, 20.0, 26.0)).w(26.0)).child(names)
        .child(el().key(format!("{key}-hear")).size(34.0, 34.0).center().radius(17.0).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(format!("Listen to {name}")).help("Listen").focusable(true).child(icon(&icons::PLAY, 15.0).color(k.c.icon_base)).on_press(move |s: &mut Ed| listen(s)))
        .child(el().key(format!("{key}-add")).size(34.0, 34.0).center().radius(17.0).fill(Color::srgb(ACCENT)).cursor(Cursor::Pointer).role("button").label(format!("Add {name}")).help("Add to the video").focusable(true).child(icon(&icons::PLUS, 17.0).color(Color::srgb(0xFF_FFFF))).on_press(move |s: &mut Ed| put(s)))
}

fn sounds(k: &Kit, s: &Ed) -> El {
    let q = s.search.text.trim().to_owned();
    let mut c = col().w_full().gap(8.0).child(head(k, "Sounds and music"))
        .child(button(k, &icons::MIC, "Record your voice", ButtonVariant::Submit).on_press(Ed::record).build(k).w_full().key("record"))
        .child(TextInput::new(&s.search).label("Find a sound").placeholder("Try laugh, whoosh or fail").leading_icon(&icons::SEARCH).width(Some(IN)).on_edit(|s: &mut Ed| &mut s.search).on_submit(|s: &mut Ed, _: &mut Tx| s.search_online()).build(k).key("search"));
    c = c.child(youtube(k, s, true));
    if let Some(on) = s.all_muted() {
        c = c.child(inspector::switch(k, "mute-all", "Mute all clips", "Only the music, voice and sounds you add are heard.", on, Ed::mute_all).pt(6.0));
    }
    let kept: Vec<_> = s.favourites.iter().enumerate().filter(|(_, f)| f.is_sound() && f.name().to_lowercase().contains(&q.to_lowercase())).collect();
    if !kept.is_empty() { c = c.child(group(k, "Your favourites")); }
    for (i, f) in kept { c = c.child(favourite(k, s, i, f)); }
    if q.is_empty() {
        for g in sfx::GROUPS {
            c = c.child(group(k, g));
            for b in sfx::BUILTINS.iter().filter(|b| b.group == *g) { c = c.child(builtin(k, b)); }
        }
        return c;
    }
    let mine = sfx::search(&q);
    if !mine.is_empty() { c = c.child(group(k, "In the app")); }
    for b in mine { c = c.child(builtin(k, b)); }
    c = c.child(group(k, "On the internet"));
    c = match &s.online {
        _ if s.searching => c.child(sub(k, "Searching…")),
        None => c.child(Button::new(format!("Search for \"{q}\"")).control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(Ed::search_online).build(k).w_full().key("search-go")).child(sub(k, "Finds free sounds you may use in videos, even ones that earn money.")),
        Some(Err(e)) => c.child(sub(k, e)).child(Button::new("Try again").variant(ButtonVariant::Outline).on_press(Ed::search_online).build(k).key("search-again")),
        Some(Ok(v)) if v.is_empty() => c.child(sub(k, "Nothing found. Try a simpler word, in English.")),
        Some(Ok(v)) => {
            for (i, f) in v.iter().take(40).enumerate() { c = c.child(found(k, s, i, f)); }
            c.child(Button::new("Search again").variant(ButtonVariant::Ghost).on_press(Ed::search_online).build(k).key("search-again"))
        }
    };
    c = c.child(group(k, "More free sounds")).child(sub(k, "Download one from these sites, then drag it in here."));
    for (name, url) in SITES {
        let url = if url.ends_with('=') || url.ends_with("search/") { format!("{url}{}", q.split_whitespace().collect::<Vec<_>>().join("%20")) } else { (*url).to_owned() };
        c = c.child(Button::new(*name).variant(ButtonVariant::Outline).on_press(move |_: &mut Ed, tx: &mut Tx| { let _ = tx.open_url(&url); }).build(k).w_full().key(format!("site-{name}")));
    }
    c.child(group(k, "Freesound key (optional)")).child(sub(k, "A free key from freesound.org finds many more sounds. Its free keys are for personal use, not for earning."))
        .child(row().gap(8.0).child(TextInput::new(&s.key).label("Freesound key").placeholder("Paste the key").width(Some(IN - 74.0)).on_edit(|s: &mut Ed| &mut s.key).on_submit(|s: &mut Ed, _: &mut Tx| s.save_key()).build(k).key("freesound"))
            .child(Button::new("Save").variant(ButtonVariant::Outline).on_press(Ed::save_key).build(k).key("freesound-save")))
}

fn builtin(k: &Kit, b: &'static sfx::Builtin) -> El {
    line(k, format!("sound-{}", b.name), b.emoji, b.name, None, move |s| s.listen(b.name), move |s| s.add_builtin(b.name))
}

fn found(k: &Kit, s: &Ed, i: usize, f: &Found) -> El {
    let (a, b) = (f.clone(), f.clone());
    let small = if s.fetching.contains(&f.url) { "Getting it…".to_owned() } else { format!("{}{}", if f.secs > 0.0 { format!("{:.0} s · ", f.secs.max(1.0)) } else { String::new() }, if f.credit.is_empty() { "free to use".to_owned() } else { format!("thank {}", f.by) }) };
    line(k, format!("found-{i}"), "🎵", &f.title, Some(small), move |s| s.fetch(&a, false), move |s| s.fetch(&b, true))
}

fn words(k: &Kit, s: &Ed) -> El {
    let mut c = col().w_full().gap(12.0).child(head(k, "Words")).child(sub(k, "Click a style to add it, then type."));
    let mut grid = row().w_full().flex_wrap().gap(10.0);
    for st in STYLES.iter().filter(|s| s.name != "Sticker") {
        let name = st.name;
        grid = grid.child(col().key(format!("style-{name}")).w(135.0).gap(4.0).cursor(Cursor::Pointer).role("button").label(format!("Add {name} words")).focusable(true).press_scale(0.97)
            .child(thumb(s.samples.get(&format!("style:{name}")), 135.0, 62.0, k)).child(text(name).font(k.ty.small).color(k.c.text_muted))
            .on_press(move |s: &mut Ed| s.add_words("Your words", name, 0.3)));
    }
    c = c.child(group(k, "Captions"));
    if s.show_captions {
        c = c.child(sub(k, "Type what is said in the video. The words are spread over the parts where somebody talks."))
            .child(TextArea::new(&s.captions).label("What is said").placeholder("Hi everyone, today I'm making…").auto_grow(5, 12).on_edit(|s: &mut Ed| &mut s.captions).build(k).w(IN).key("captions"))
            .child(row().gap(8.0).child(Button::new("Add captions").control_size(ControlSize::Large).variant(ButtonVariant::Submit).on_press(Ed::add_captions).build(k).key("captions-go"))
                .child(Button::new("Cancel").control_size(ControlSize::Large).variant(ButtonVariant::Ghost).on_press(|s: &mut Ed| s.show_captions = false).build(k).key("captions-no")));
    } else {
        c = c.child(Button::new("Add captions").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(|s: &mut Ed| s.show_captions = true).build(k).w_full().key("captions-open"));
    }
    c.child(group(k, "Styles")).child(grid)
}

fn stickers(k: &Kit) -> El {
    let mut grid = row().w_full().flex_wrap().gap(6.0);
    for e in EMOJI {
        grid = grid.child(el().key(format!("emoji-{e}")).size(42.0, 42.0).center().radius(10.0).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(format!("Add {e}")).focusable(true).press_scale(0.9)
            .child(text(*e).font(sized(k.ty.ui, 26.0, 34.0))).on_press(move |s: &mut Ed| s.add_words(e, "Sticker", 0.3)));
    }
    col().w_full().gap(12.0).child(head(k, "Stickers")).child(sub(k, "Click one, then drag it where you want it.")).child(grid)
        .child(Button::new("Use my own picture").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(|s: &mut Ed, tx: &mut Tx| if s.project.is_empty() { s.say("Add your main video first.") } else { choose_files(tx, true) }).build(k).w_full().key("sticker-own"))
}

fn moments(k: &Kit) -> El {
    let mut c = col().w_full().gap(8.0).child(head(k, "Moments")).child(sub(k, "One click adds the sound, the movement and the words together, where the line is."));
    for (name, face, what) in MOMENTS {
        c = c.child(row().key(format!("moment-{name}")).w_full().h(60.0).px(12.0).gap(12.0).items_center().radius(12.0).fill(k.c.layer_02).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(*name).focusable(true).press_scale(0.98)
            .child(text(*face).font(sized(k.ty.ui, 26.0, 34.0)).w(34.0))
            .child(col().grow(1.0).child(text(*name).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base)).child(text(*what).font(k.ty.small).color(k.c.text_muted).max_lines(2).w(IN - 74.0)))
            .on_press(move |s: &mut Ed| s.add_moment(name)));
    }
    c
}

fn effects(k: &Kit, s: &Ed) -> El {
    let tabs = [FxTab::Effects, FxTab::Looks, FxTab::Movement, FxTab::Between];
    let at = tabs.iter().position(|t| *t == s.fx_tab);
    let moment = s.selected_moment();
    let clip = s.target().and_then(|id| s.project.clip_index(id));
    let c = clip.map(|i| &s.project.clips[i]);
    let what = match (moment, s.fx_tab) {
        (_, FxTab::Between) => "How this clip arrives from the one before it.",
        (Some(_), _) => "Changes the moment you picked.",
        _ => "Changes the whole clip under the line, or the one you picked.",
    };
    let out = col().w_full().gap(12.0).child(head(k, "Effects"))
        .child(SegmentedControl::new(&["Effects", "Looks", "Move", "Joins"], at).label("Kind of effect").width(Some(IN)).on_pick(move |s: &mut Ed, i, _: &mut Tx| { s.fx_tab = tabs[i]; s.want_samples(); }).build(k).key("fx-tabs"))
        .child(sub(k, what));
    if s.project.is_empty() { return out.child(sub(k, "Add a video or photo first to see these.")); }
    let mut grid = row().w_full().flex_wrap().gap(8.0);
    let tile = |key: String, name: &'static str, label: &'static str, help: &'static str, on: bool, f: fn(&mut Ed, &'static str)| {
        col().key(format!("pick-{key}")).w(88.0).gap(4.0).cursor(Cursor::Pointer).role("button").label(label).help(help).a11y_selected(on).focusable(true).press_scale(0.96)
            .child(el().size(88.0, 88.0).child(thumb(s.samples.get(&key), 88.0, 88.0, k)).child(el().absolute(0.0, 0.0).size(88.0, 88.0).radius(10.0).border(if on { 3.0 } else { 0.0 }, Color::srgb(PICKED)).inert()))
            .child(text(label).font(k.ty.small).color(if on { Color::srgb(ACCENT_INK) } else { k.c.text_base }).max_lines(2).w(88.0)).on_press(move |s: &mut Ed| f(s, name))
    };
    match s.fx_tab {
        FxTab::Effects => for (n, help) in FX {
            let on = moment.map_or_else(|| c.is_some_and(|c| c.fx == *n), |m| m.fx == *n);
            grid = grid.child(tile(format!("fx:{n}"), n, if n.is_empty() { "None" } else { n }, help, on, |s, n| if s.selected_moment().is_some() { s.moment(None, |m| m.fx = n.into()) } else { s.clip(None, false, |c| c.fx = n.into()) }));
        },
        FxTab::Looks => for (n, _) in LOOKS {
            let on = moment.map_or_else(|| c.is_some_and(|c| c.look == *n), |m| m.look == *n);
            grid = grid.child(tile(format!("look:{n}"), n, if n.is_empty() { "None" } else { n }, "", on, |s, n| if s.selected_moment().is_some() { s.moment(None, |m| m.look = n.into()) } else { s.clip(None, false, |c| c.look = n.into()) }));
        },
        FxTab::Between => {
            if clip == Some(0) { return out.child(sub(k, "The first clip has nothing before it. Click a later clip, or cut this one in two.")); }
            for (n, help) in TRANSITIONS {
                let on = c.is_some_and(|c| c.transition == *n);
                grid = grid.child(tile(format!("cut:{n}"), n, if n.is_empty() { "Straight cut" } else { n }, help, on, Ed::set_transition));
            }
            return out.child(grid).child(Button::new("Use this between all clips").control_size(ControlSize::Large).variant(ButtonVariant::Outline).on_press(Ed::transition_everywhere).build(k).w_full().key("cut-all"));
        }
        FxTab::Movement => {
            let mut list = col().w_full().gap(6.0);
            for (n, help) in MOTIONS {
                let on = moment.map_or_else(|| c.is_some_and(|c| c.motion == *n), |m| m.motion == *n);
                let label = if n.is_empty() { "Still" } else { n };
                list = list.child(col().key(format!("move-{label}")).w_full().px(14.0).py(9.0).radius(10.0).fill(if on { Color::srgb(ACCENT).alpha(0.28) } else { k.c.layer_02 }).border(if on { 2.0 } else { 0.0 }, Color::srgb(ACCENT)).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(label).a11y_selected(on).focusable(true)
                    .child(text(label).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base)).child(text(*help).font(k.ty.small).color(k.c.text_muted))
                    .on_press(move |s: &mut Ed| if s.selected_moment().is_some() { s.moment(None, |m| m.motion = (*n).into()) } else { s.clip(None, false, |c| c.motion = (*n).into()) }));
            }
            return out.child(list);
        }
    }
    out.child(grid)
}
