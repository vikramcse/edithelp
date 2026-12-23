//! The strip along the bottom: clips end to end, with words and sounds above and below.

use super::*;

const PAD: f32 = 16.0;
const RULER: f32 = 24.0;
const ROW: f32 = 28.0;
const CLIPS: f32 = 60.0;
pub const H: f32 = 248.0;

struct Item { id: u64, kind: Kind, start: f64, len: f64, name: String, color: u32, bars: Option<(String, f64, f64)> }

/// Put things that overlap on different rows.
fn rows(items: &[Item]) -> (Vec<usize>, usize) {
    let mut ends: Vec<f64> = Vec::new();
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|a, b| items[*a].start.total_cmp(&items[*b].start));
    let mut at = vec![0; items.len()];
    for i in order {
        let x = &items[i];
        let r = ends.iter().position(|e| *e <= x.start + 1e-6).unwrap_or_else(|| { ends.push(0.0); ends.len() - 1 });
        ends[r] = x.start + x.len;
        at[i] = r;
    }
    (at, ends.len())
}

pub fn controls(k: &Kit, s: &Ed) -> El {
    let some = s.sel.is_some();
    let full = !s.project.is_empty();
    let playing = s.player.playing();
    row().key("controls").w_full().h(54.0).px(14.0).gap(8.0).items_center().fill(k.c.layer_01).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted)
        .child(row().grow(1.0).gap(8.0)
            .child(named(k, &icons::CUT, "Cut", full, Ed::split)).child(named(k, &icons::TRASH, "Delete", some, Ed::delete))
            .child(named(k, &icons::COPY, "Copy", some, Ed::duplicate)).child(named(k, &icons::SNOW, "Freeze", full, Ed::freeze)).child(named(k, &icons::MIC, "Record", full, Ed::record)))
        .child(text(clock(s.player.time())).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_base).w(56.0).align(rune::Align::End).key("now"))
        .child(el().key("play").size(44.0, 44.0).center().radius(22.0).fill(k.c.layer_03).hover(k.c.hover).cursor(Cursor::Pointer).role("button").label(if playing { "Pause" } else { "Play" }).focusable(true).press_scale(0.94)
            .child(icon(if playing { &icons::PAUSE } else { &icons::PLAY }, 20.0).color(k.c.text_base)).on_press(Ed::toggle_play))
        .child(text(clock(s.project.len())).font(sized(k.ty.ui_medium, 14.0, 20.0)).color(k.c.text_muted).w(56.0).key("total"))
        .child(row().grow(1.0).justify_end().gap(4.0).items_center()
            .child(tool(k, &icons::MINUS, "See more of the video", full, |s| s.zoom = (s.zoom / 1.4).max(3.0)))
            .child(tool(k, &icons::PLUS, "See more detail", full, |s| s.zoom = (s.zoom * 1.4).min(400.0)))
            .child(tool(k, &icons::FIT, "See the whole video", full, Ed::fit_zoom)))
}

pub fn timeline(k: &Kit, s: &Ed) -> El {
    let p = &s.project;
    let z = s.zoom;
    let len = p.len() as f32;
    let width = (len * z + PAD * 2.0 + 60.0).max(s.view_w);
    let x = |t: f64| PAD + t as f32 * z;

    let short = |t: &str| t.replace('\n', " ");
    let mut above: Vec<Item> = Vec::new();
    for w in &p.words { above.push(Item { id: w.id, kind: Kind::Words, start: w.start, len: w.len, name: short(&w.text), color: WORDS, bars: None }); }
    for m in &p.moments { above.push(Item { id: m.id, kind: Kind::Moment, start: m.start, len: m.len, name: m.name.clone(), color: MOMENT, bars: None }); }
    for o in &p.overlays { above.push(Item { id: o.id, kind: Kind::Overlay, start: o.start, len: o.len, name: o.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), color: OVERLAY, bars: None }); }
    let mut below: Vec<Item> = Vec::new();
    for x in &p.sounds { below.push(Item { id: x.id, kind: Kind::Sound, start: x.start, len: x.len, name: x.name.clone(), color: match x.kind { SoundKind::Music => MUSIC, SoundKind::Voice => VOICE, SoundKind::Effect => SOUND }, bars: Some((x.source.clone(), x.from / x.source_len.max(0.01), (x.from + x.len) / x.source_len.max(0.01))) }); }
    let (ra, na) = rows(&above);
    let (rb, nb) = rows(&below);
    let clips_y = RULER + na.max(1) as f32 * ROW + 6.0;
    let below_y = clips_y + CLIPS + 6.0;
    let height = (below_y + nb.max(1) as f32 * ROW + 10.0).max(H - 2.0);

    let mut t = el().key("tracks").size(width, height)
        .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| {
            if d.phase == Phase::Down { s.player.pause(); if d.y > RULER { s.select(None); } }
            if d.phase != Phase::Up { s.seek(f64::from((d.x - PAD) / s.zoom)); }
        });
    // Seconds along the top, as many as fit.
    let step = [0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 300.0].into_iter().find(|v| v * z > 64.0).unwrap_or(600.0);
    for n in 0..((width - PAD) / (step * z)) as usize + 1 {
        let at = n as f32 * step;
        let label = if step < 1.0 { format!("{}:{:04.1}", (at / 60.0) as u32, at % 60.0) } else { format!("{}:{:02}", (at / 60.0) as u32, (at % 60.0) as u32) };
        t = t.child(text(label).font(k.ty.small).color(k.c.text_muted).absolute(PAD + at * z + 4.0, 5.0)).child(el().absolute(PAD + at * z, 8.0).size(1.0, 10.0).fill(k.c.border_strong));
    }
    if p.is_empty() {
        return shell(k, s, t.child(text("Your clips will line up here.").font(sized(k.ty.ui, 14.0, 20.0)).color(k.c.text_muted).absolute(PAD + 6.0, clips_y + 20.0)));
    }

    // Clips, with the one being dragged drawn last so it floats on top.
    let mut start = 0.0;
    let mut float = None;
    for (i, c) in p.clips.iter().enumerate() {
        let w = (c.len() as f32 * z - 2.0).max(3.0);
        let held = s.drag.as_ref().is_some_and(|d| d.id == c.id);
        let e = clip(k, s, c, i, w).absolute(x(start) + s.drag.as_ref().filter(|_| held).map_or(0.0, |d| d.dx), clips_y);
        if held { float = Some(e.opacity(0.85)); } else { t = t.child(e); }
        start += c.len();
    }
    if let Some(d) = &s.drag {
        let at = p.clip_start(d.slot.min(p.clips.len()));
        t = t.child(el().key("slot").absolute(x(at) - 3.0, clips_y - 4.0).size(4.0, CLIPS + 8.0).radius(2.0).fill(Color::srgb(PICKED)));
    }
    for (n, i) in above.iter().enumerate() { t = t.child(item(k, s, i).absolute(x(i.start), RULER + 2.0 + ra[n] as f32 * ROW)); }
    for (n, i) in below.iter().enumerate() { t = t.child(item(k, s, i).absolute(x(i.start), below_y + rb[n] as f32 * ROW)); }
    if let Some(f) = float { t = t.child(f); }
    let now = x(s.player.time());
    t = t.child(el().key("playhead").absolute(now - 1.0, 2.0).size(2.0, height - 4.0).fill(k.c.text_base).inert())
        .child(el().key("playhead-knob").absolute(now - 6.0, 0.0).size(12.0, 12.0).radius(6.0).fill(k.c.text_base).inert());
    shell(k, s, t)
}

fn shell(k: &Kit, s: &Ed, t: El) -> El {
    let _ = s;
    el().key("timeline-box").w_full().h(H).fill(k.c.page).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_muted).on_layout(|s: &mut Ed, r| {
        let first = s.view_w != r[2];
        s.view_w = r[2];
        if first { s.fit_zoom(); }
    }).child(el().key("timeline").w_full().h_full().scroll_xy().on_scroll_offset_state(|s: &mut Ed, p: rune::ScrollPos, _: &mut Tx| s.view_x = p.offset[0]).child(t))
}

fn handle(id: u64, left: bool, w: f32) -> El {
    el().key(format!("edge-{id}-{}", if left { "left" } else { "right" })).absolute(if left { 0.0 } else { w - 10.0 }, 0.0).size(10.0, CLIPS).cursor(Cursor::ResizeEw).label(if left { "Drag to change where it starts" } else { "Drag to change where it ends" })
        .fill(Color::srgb(PICKED)).center().child(el().size(2.0, 18.0).radius(1.0).fill(Color::srgb(0x2A_2000)))
        .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| match d.phase {
            Phase::Down => if let Some(c) = s.project.clips.iter().find(|c| c.id == id) { s.trim_from = (c.from, c.to); s.player.pause(); },
            Phase::Move => {
                let (a, b) = s.trim_from;
                s.trim(id, left, a, b, f64::from(d.dx / s.zoom), &format!("trim-{id}-{left}"));
                // Show the exact frame being cut at.
                if let Some(i) = s.project.clip_index(id) {
                    let (start, len) = (s.project.clip_start(i), s.project.clips[i].len());
                    s.seek(if left { start } else { (start + len - FRAME).max(0.0) });
                }
            }
            Phase::Up => s.history.seal(),
        })
}

fn clip(k: &Kit, s: &Ed, c: &Clip, i: usize, w: f32) -> El {
    let id = c.id;
    let on = s.sel == Some((Kind::Clip, id));
    let mut e = el().key(format!("clip-{id}")).size(w, CLIPS).radius(6.0).fill(Color::srgb(CLIP)).clip_rounded(6.0).cursor(Cursor::Grab).role("button").label(format!("Clip {}: {}", i + 1, c.name())).a11y_selected(on)
        .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| match d.phase {
            Phase::Down => { s.player.pause(); s.select(Some((Kind::Clip, id))); }
            Phase::Move => if d.dx.abs() > 8.0 || s.drag.is_some() {
                let Some(from) = s.project.clip_index(id) else { return };
                let mid = s.project.clip_start(from) + s.project.clips[from].len() / 2.0 + f64::from(d.dx / s.zoom);
                let slot = (0..s.project.clips.len()).filter(|n| s.project.clip_start(*n) + s.project.clips[*n].len() / 2.0 < mid && *n != from).count();
                s.drag = Some(crate::app::Drag { id, dx: d.dx, slot: if slot > from { slot + 1 } else { slot } });
            },
            Phase::Up => match s.drag.take() {
                Some(g) if !d.cancelled() => { let from = s.project.clip_index(id).unwrap_or(0); s.edit(None, |p| p.move_clip(id, if g.slot > from { g.slot - 1 } else { g.slot })); }
                // A click also shows that spot.
                None => if let Some(n) = s.project.clip_index(id) { let t = s.project.clip_start(n) + f64::from(d.x / s.zoom); s.seek(t); },
                _ => {}
            },
        });
    if let Some(strip) = s.strips.get(&c.path).filter(|v| !v.is_empty()) {
        let (pw, ph) = strip[0].size();
        let tile = (CLIPS * pw as f32 / ph.max(1) as f32).clamp(24.0, 160.0);
        for n in 0..(w / tile).ceil() as usize {
            let at = c.from + f64::from(((n as f32 + 0.5) * tile).min(w) / s.zoom) * c.speed;
            let f = ((at / c.source_len.max(0.01)) * strip.len() as f64) as usize;
            e = e.child(el().absolute(n as f32 * tile, 0.0).size(tile, CLIPS).pixels_fit(&strip[f.min(strip.len() - 1)], rune::SurfaceFit::Fill).inert());
        }
    }
    if c.has_audio && c.volume > 0.0 {
        e = e.child(bars(s, &c.path.to_string_lossy(), c.from / c.source_len.max(0.01), c.to / c.source_len.max(0.01), w, 18.0, c.volume, Color::srgb(0xFF_FFFF).alpha(0.9)).absolute(0.0, CLIPS - 18.0).fill(Color::srgb(0).alpha(0.38)));
    }
    if w > 46.0 {
        let mut tag = String::new();
        if (c.speed - 1.0).abs() > 0.01 { tag = format!("{}×", c.speed); }
        if c.volume < 0.005 && c.has_audio { tag = format!("{tag} silent").trim().to_owned(); }
        if !tag.is_empty() { e = e.child(el().absolute(12.0, 5.0).px(6.0).h(18.0).center().radius(5.0).fill(Color::srgb(0).alpha(0.6)).child(text(tag).font(k.ty.small_medium).color(Color::srgb(0xFF_FFFF))).inert()); }
    }
    if !c.transition.is_empty() { e = e.child(el().absolute(0.0, 0.0).size((c.transition_len.min(c.len()) as f32 * s.zoom).min(w), CLIPS).fill(Color::srgb(0xFF_FFFF).alpha(0.45)).inert()); }
    if on { e = e.child(el().absolute(0.0, 0.0).size(w, CLIPS).radius(6.0).border(2.5, Color::srgb(PICKED)).inert()).child(handle(id, true, w)).child(handle(id, false, w)); }
    e
}

#[allow(clippy::too_many_arguments)]
fn bars(s: &Ed, source: &str, a: f64, b: f64, w: f32, h: f32, volume: f32, color: Color) -> El {
    let mut e = el().size(w, h).inert();
    let Some(all) = s.bars.get(source).filter(|v| !v.is_empty()) else { return e };
    // Never draw more bars than can be told apart.
    let n = ((w / 4.0) as usize).clamp(1, 260);
    let each = w / n as f32;
    for i in 0..n {
        let t = a + (b - a) * (i as f64 + 0.5) / n as f64;
        let v = all[((t * all.len() as f64) as usize).min(all.len() - 1)] * volume.sqrt();
        let bh = (v * (h - 4.0)).clamp(1.5, h - 4.0);
        e = e.child(el().absolute(i as f32 * each, (h - bh) / 2.0).size((each * 0.6).max(1.0), bh).fill(color));
    }
    e
}

fn item(k: &Kit, s: &Ed, i: &Item) -> El {
    let (id, kind) = (i.id, i.kind);
    let on = s.sel == Some((kind, id));
    let w = (i.len as f32 * s.zoom - 2.0).max(14.0);
    let h = ROW - 4.0;
    let mut e = el().key(format!("item-{id}")).size(w, h).radius(5.0).clip_rounded(5.0).fill(Color::srgb(i.color)).cursor(Cursor::Grab).role("button").label(i.name.clone()).a11y_selected(on)
        .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| match d.phase {
            Phase::Down => { s.player.pause(); s.select(Some((kind, id))); s.item_from = s.span(id); }
            Phase::Move => if d.dx.abs() > 3.0 || s.item_moved { s.item_moved = true; let to = s.item_from.0 + f64::from(d.dx / s.zoom); s.slide(id, to, &format!("slide-{id}")); },
            Phase::Up => {
                if !s.item_moved { let t = s.item_from.0; let len = s.item_from.1; if !(t..t + len).contains(&s.player.time()) { s.seek(t + (len * 0.5).min(0.6)); } }
                s.item_moved = false;
                s.history.seal();
            }
        });
    if let Some((source, a, b)) = &i.bars { e = e.child(bars(s, source, *a, *b, w, h, 0.8, Color::srgb(0xFF_FFFF).alpha(0.2)).absolute(0.0, 0.0)); }
    if w > 22.0 { e = e.child(row().absolute(0.0, 0.0).size(w, h).px(8.0).items_center().inert().child(text(i.name.clone()).font(sized(k.ty.small_medium, 12.0, 17.0)).color(Color::srgb(0xFF_FFFF)).max_lines(1).w(w - 14.0))); }
    if on {
        e = e.child(el().absolute(0.0, 0.0).size(w, h).radius(5.0).border(2.0, Color::srgb(PICKED)).inert())
            .child(el().key(format!("edge-{id}-right")).absolute(w - 9.0, 0.0).size(9.0, h).fill(Color::srgb(PICKED)).cursor(Cursor::ResizeEw).label("Drag to change how long it lasts")
                .on_drag(move |s: &mut Ed, d: &mut Drag, _: &mut Tx| match d.phase {
                    Phase::Down => s.item_from = s.span(id),
                    Phase::Move => { let to = s.item_from.1 + f64::from(d.dx / s.zoom); s.stretch(id, to, &format!("stretch-{id}")); }
                    Phase::Up => s.history.seal(),
                }));
    }
    e
}
