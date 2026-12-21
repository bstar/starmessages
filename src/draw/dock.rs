//! Thread First chrome for the connected Kitty controller.
use super::*;

pub const DOCK_TOP: f32 = 76.0;
pub const DOCK_ROW: f32 = 36.0;

fn bar(p: &mut Paint, start: f32, end: f32) {
    p.fill(0.0, 0.0, p.w(), 32.0, "#25292d", 0.0);
    p.fill(0.0, 0.0, p.w(), 1.0, pal().line, 0.0);
    let mut x = start;
    while x < end && p.s.nodes.len() < 3400 {
        for y in [12.0, 16.0, 20.0] {
            p.fill(x, y, 1.0, 1.0, "#555c63", 0.0);
        }
        x += 4.0;
    }
}

fn avatar(p: &mut Paint, app: &mut App, c: &model::Convo, y: f32, d: f32) {
    if !c.group && c.members.first().is_some_and(|id| face(p, app, id, 12.0, y, d, 0.0)) {
        return;
    }
    let color = tone(c.tone);
    p.fill(12.0, y, d, d, &mix(pal().bg, color, 0.16), 0.0);
    p.centered(12.0, y + d / 2.0 - 8.0, d, 16.0, &c.initials, color, 11.0, true);
}

pub(super) fn header(p: &mut Paint, app: &mut App, contact: Option<&model::Convo>) {
    let w = p.w();
    let a = pal().accent;
    if let Some(c) = contact {
        p.fill(0.0, 32.0, w, 56.0, pal().sidebar, 0.0);
        avatar(p, app, c, 44.0, 32.0);
        let room = (w - 140.0).max(0.0);
        p.text(54.0, 49.0, room, 22.0, &p.fit(&c.title, room, 15.0), pal().ink, 15.0, true);
        for (x, arrow) in [(w - 80.0, "↑"), (w - 40.0, "↓")] {
            p.centered(x, 49.0, 40.0, 22.0, arrow, a, 16.0, true);
            p.cursor(x, 32.0, 40.0, 56.0, Cursor::Pointer);
        }
        p.fill(0.0, 87.0, w, 1.0, pal().line, 0.0);
    }
    bar(p, 146.0, w - 84.0);
    for (i, ch) in "STAR/MESSAGES".chars().enumerate() {
        p.mono(12.0 + i as f32 * 9.5, 7.0, 11.0, 18.0, &ch.to_string(), if i < 5 { pal().ink } else { a }, 12.0, true);
    }
    if let Some(c) = contact {
        p.right(w - 80.0, 7.0, 68.0, 18.0, model::service_label(&c.service), a, 11.0, true);
    }
}

pub(super) fn chats(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    app.sidebar_px = size;
    let mut p = Paint::new(size, app.scale, pal().sidebar);
    let (w, h) = (p.w(), p.h());
    let (a, dim) = (pal().accent, pal().dim);
    bar(&mut p, 126.0, w - 122.0);
    p.mono(12.0, 7.0, 114.0, 18.0, "CONVERSATIONS", pal().ink, 11.0, true);
    p.right(w - 123.0, 7.0, 84.0, 18.0, &format!("{} unread", app.total_unread()), a, 11.0, false);
    p.centered(w - 36.0, 5.0, 32.0, 22.0, if app.folded { "+" } else { "−" }, pal().ink, 16.0, false);
    p.cursor(0.0, 0.0, w, 32.0, Cursor::Pointer);
    if app.focused == "chats" && !app.searching {
        p.fill(0.0, 0.0, 2.0, 32.0, a, 0.0);
    }
    if app.folded { return p.finish(); }

    let sw = (w - 114.0).max(0.0);
    let focus = app.searching && app.focused == "chats";
    p.fill(10.0, 38.0, sw, 32.0, pal().field, 0.0);
    p.border(10.0, 38.0, sw, 32.0, if focus { a } else { pal().line }, 0.0);
    let empty = app.query.is_empty();
    let label = if empty { "Search conversations" } else { &app.query };
    let label = p.fit(label, sw - 20.0, 12.0);
    p.text(19.0, 45.0, sw - 16.0, 18.0, &label, if empty { dim } else { pal().ink }, 12.0, false);
    if focus {
        let x = if empty { 18.0 } else { 20.0 + p.tw(&label, 12.0) };
        p.fill(x, 46.0, 1.0, 16.0, a, 0.0);
    }
    p.cursor(10.0, 38.0, sw, 32.0, Cursor::Text);
    if app.unread_only { p.fill(w - 100.0, 38.0, 60.0, 32.0, pal().selected, 0.0); }
    p.centered(w - 104.0, 45.0, 68.0, 18.0, "Unread", if app.unread_only { a } else { dim }, 11.0, true);
    p.centered(w - 36.0, 42.0, 32.0, 24.0, "+", pal().green, 19.0, false);
    p.cursor(w - 104.0, 38.0, 104.0, 32.0, Cursor::Pointer);

    let rows = ((h - DOCK_TOP) / DOCK_ROW).floor().max(1.0) as usize;
    if rows != app.list_rows {
        app.list_rows = rows;
        app.keep_selection_visible();
    }
    if app.visible.is_empty() {
        p.centered(0.0, DOCK_TOP + 6.0, w, 20.0, "No matching conversations", dim, 12.0, false);
    }
    for row in 0..rows {
        let Some(&index) = app.visible.get(app.list_top + row) else { break };
        let c = app.convos[index].clone();
        let y = DOCK_TOP + row as f32 * DOCK_ROW;
        let sel = app.selected.as_ref() == Some(&c.key);
        p.fill(0.0, y, w, DOCK_ROW - 1.0, if sel { pal().selected } else { pal().bg }, 0.0);
        if sel { p.fill(0.0, y, 3.0, DOCK_ROW, a, 0.0); }
        avatar(&mut p, app, &c, y + 6.0, 24.0);
        let name = (w * 0.24).min(170.0);
        let preview = w - name - 154.0;
        p.text(46.0, y + 8.0, name, 20.0, &p.fit(&c.title, name, 13.0), if sel { a } else { pal().ink }, 13.0, true);
        if preview > 18.0 {
            p.text(54.0 + name, y + 8.0, preview, 20.0, &p.fit(&c.preview, preview, 12.0), dim, 12.0, false);
        }
        let n = app.unread(&c);
        let end = if n > 0 { w - 42.0 } else { w - 12.0 };
        p.right(end - 58.0, y + 9.0, 58.0, 18.0, &list_time(c.date), dim, 11.0, false);
        if n > 0 {
            p.fill(w - 35.0, y + 9.0, 26.0, 18.0, a, 0.0);
            p.centered(w - 35.0, y + 9.0, 26.0, 18.0, &n.to_string(), pal().on_accent, 10.0, true);
        }
        p.cursor(0.0, y, w, DOCK_ROW, Cursor::Pointer);
    }
    if app.visible.len() > rows {
        let unit = (h - DOCK_TOP) / app.visible.len() as f32;
        p.fill(w - 4.0, DOCK_TOP + app.list_top as f32 * unit, 3.0, unit * rows as f32, "#525960", 0.0);
    }
    draw_menu(&mut p, app, crate::menu::Pane::Chats, w, h);
    p.finish()
}

pub(super) fn footer(mut p: Paint, app: &App) -> Option<Surface> {
    let w = p.w();
    p.fill(0.0, 0.0, w, 1.0, pal().line, 0.0);
    let (color, mut label) = status(app);
    if app.demo { label = "Demo · offline".into(); }
    else if app.connected && app.problem.is_none() { label = format!("Connected   {}", app.host); }
    if !app.status.is_empty() { label = app.status.clone(); }
    let end = w - FOOTER_BADGE;
    let info = app.open_convo().map(|c| {
        let index = app.selected_index().map(|i| format!("{} / {}    ", i + 1, app.visible.len())).unwrap_or_default();
        format!("{index}{}", model::service_label(&c.service))
    }).unwrap_or_default();
    let right = if w > 350.0 && app.status.is_empty() { p.tw(&info, 11.0) + 8.0 } else { 0.0 };
    p.fill(12.0, 17.0, 6.0, 6.0, color, 0.0);
    let room = end - right - 34.0;
    p.text(25.0, 11.0, room, 18.0, &p.fit(&label, room, 11.0), pal().ink, 11.0, false);
    if right > 0.0 { p.right(end - right, 11.0, right, 18.0, &info, pal().dim, 11.0, false); }
    p.finish()
}
