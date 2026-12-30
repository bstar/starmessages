//! Standalone, fictional native fixture. No bridge, file chooser or send transport.
use super::{App, Draft, DraftKey};
use crate::{demo, model, worker};
use eframe::egui::*;
use starcore::{ratatui::layout::Rect as Viewport, vlist::VirtualList};
use std::{collections::HashMap, sync::mpsc::channel};

const BG: Color32 = Color32::from_rgb(22, 24, 26);
const PANEL: Color32 = Color32::from_rgb(30, 33, 36);
const RAISED: Color32 = Color32::from_rgb(39, 43, 47);
const RULE: Color32 = Color32::from_rgb(58, 64, 70);
const INK: Color32 = Color32::from_rgb(230, 232, 234);
const DIM: Color32 = Color32::from_rgb(170, 179, 188);
const BLUE: Color32 = Color32::from_rgb(132, 214, 255);
const MINT: Color32 = Color32::from_rgb(163, 235, 207);
const LILAC: Color32 = Color32::from_rgb(208, 188, 255);
const AMBER: Color32 = Color32::from_rgb(255, 193, 108);

pub fn run() -> anyhow::Result<()> {
    let reduced = std::env::args_os().any(|a| a == "--reduced-motion")
        || std::env::var_os("REDUCED_MOTION").is_some();
    crate::vulkan_drivers();
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("star.messages.demo")
            .with_inner_size([1150., 820.])
            .with_min_inner_size([360., 400.]),
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        "STAR/MESSAGES · Demo",
        options,
        Box::new(move |cc| {
            configure_fonts(&cc.egui_ctx);
            Ok(Box::new(Window::new(reduced)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

// The viewer's Latin face does not cover the mixed-script fixture. Read
// installed system fonts once per window, never from an account directory.
fn configure_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for name in [
        "NotoSansHebrew-Regular",
        "NotoSansSymbols2-Regular",
        "NotoSansSymbols-Regular",
    ] {
        if let Ok(bytes) = std::fs::read(format!("/usr/share/fonts/noto/{name}.ttf")) {
            fonts
                .font_data
                .insert(name.into(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .push(name.into());
        }
    }
    ctx.set_fonts(fonts);
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Photo,
    Quote,
    Voice,
    Link,
    Read,
}
struct Message {
    body: String,
    mine: bool,
    kind: Kind,
}
impl Message {
    fn new(body: impl Into<String>, mine: bool, kind: Kind) -> Self {
        Self {
            body: body.into(),
            mine,
            kind,
        }
    }
    fn layout(&self, p: &Painter, w: f32) -> std::sync::Arc<Galley> {
        p.layout(
            self.body.clone(),
            FontId::proportional(14.),
            if self.kind == Kind::Link { BLUE } else { INK },
            w - 28.,
        )
    }
    fn extra(&self, w: f32) -> f32 {
        match self.kind {
            Kind::Photo => photo_size(w).y + 8.,
            Kind::Quote => 28.,
            Kind::Voice => 36.,
            _ => 0.,
        }
    }
    fn height(&self, p: &Painter, w: f32, b: bool) -> u16 {
        (self.layout(p, w).size().y
            + self.extra(w)
            + if b { 48. } else { 34. }
            + match self.kind {
                Kind::Photo => 29.,
                Kind::Read => 20.,
                _ => 0.,
            })
        .ceil() as u16
    }
}
fn photo_size(w: f32) -> Vec2 {
    vec2(1., 0.75) * (w - 28.).min(240.)
}

#[derive(Default)]
struct Thread {
    messages: Vec<Message>,
    scroll: VirtualList,
    older: usize,
    uncertain: Option<Draft>,
    liked: bool,
    voice: f32,
    playing: bool,
}
impl Thread {
    fn prepend(&mut self) {
        if self.older >= 3000 {
            return;
        }
        let lines = [
            "I’ll bring the map.",
            "Does the east trail still go past the old ranger station? We can meet at the bridge before the climb.",
            "Yes, see you there!",
        ];
        let history = (0..50)
            .rev()
            .map(|n| {
                let i = self.older + n + 1;
                let body = format!("Earlier · {i}   {}", lines[i % lines.len()]);
                Message::new(body, i % 2 == 0, Kind::Text)
            })
            .collect::<Vec<_>>();
        self.scroll.prepended(history.len());
        self.older += history.len();
        self.messages.splice(..0, history);
    }
}

struct Window {
    app: App,
    threads: HashMap<String, Thread>,
    compact: bool,
    library: bool,
    reduced: bool,
    online: bool,
    search: String,
    focus_search: bool,
    focus_editor: bool,
    list_offset: f32,
    photo: Option<TextureHandle>,
    photo_due: Option<f64>,
    zoom: bool,
}
impl Window {
    fn new(reduced: bool) -> Self {
        // Construct the same draft controller without starting even the demo worker.
        let mut app = App::with_channels(
            None,
            worker::Channels {
                requests: channel().0,
                previews: channel().0,
                media: channel().0,
                updates: channel().1,
            },
        );
        app.connected = true;
        app.contacts = demo::contacts();
        app.convos = model::merge(demo::chats(), &app.contacts);
        let mut threads = HashMap::new();
        for (i, c) in app.convos.iter().enumerate() {
            let mut thread = Thread::default();
            thread.messages = if i == 0 {
                let route = concat!(
                    "East entrance this time. Here’s the route\n",
                    "https://trails.example.com/alpine/lake-loop/north-ridge?start=east&view=sunrise"
                );
                vec![
                    Message::new("Last light at the lake yesterday ⛰", false, Kind::Photo),
                    Message::new("That reflection! Same trail tomorrow?", true, Kind::Quote),
                    Message::new("Voice message", false, Kind::Voice),
                    Message::new(route, false, Kind::Link),
                    Message::new("7 AM · נתראה בבוקר ☀", true, Kind::Read),
                    Message::new("See you at the trailhead!", false, Kind::Text),
                ]
            } else {
                vec![Message::new(c.preview.clone(), false, Kind::Text)]
            };
            threads.insert(c.key.clone(), thread);
        }
        for (i, text) in [
            (1, "Let’s take the ridge"),
            (3, "Sunday works for me"),
            (0, ""),
        ] {
            app.open(&app.convos[i].key.clone());
            app.draft.editor.insert(text);
        }
        Self {
            app,
            threads,
            compact: false,
            library: false,
            reduced,
            online: false,
            search: String::new(),
            focus_search: false,
            focus_editor: false,
            list_offset: 0.,
            photo: None,
            photo_due: None,
            zoom: false,
        }
    }
    fn key(&self) -> String {
        self.app.thread_key.clone().unwrap()
    }
    fn split(&self, width: f32) -> bool {
        !self.compact && width >= 761.
    }
    fn toggle(&mut self) {
        self.compact = !self.compact;
        self.library = false;
        self.focus_editor = true;
    }
    fn open(&mut self, key: &str) {
        self.threads.get_mut(&self.key()).unwrap().playing = false;
        self.app.open(key);
        self.library = false;
        self.focus_editor = true;
    }
    fn reconcile_or_submit(&mut self) {
        if !self.online {
            return;
        }
        let thread = self.threads.get_mut(&self.key()).unwrap();
        if let Some(draft) = thread.uncertain.take() {
            if !draft.attachments.is_empty() {
                thread
                    .messages
                    .push(Message::new("Lake photo", true, Kind::Photo));
            }
            if !draft.editor.text.is_empty() {
                thread
                    .messages
                    .push(Message::new(draft.editor.text, true, Kind::Text));
            }
            thread.scroll.to_end();
        } else if !self.app.draft.editor.text.trim().is_empty()
            || !self.app.draft.attachments.is_empty()
        {
            // Simulate a missing acknowledgement. Only the explicit Check action
            // can resolve it. No worker request or speculative delivery receipt.
            thread.uncertain = Some(self.app.take_draft());
        }
        self.focus_editor = true;
    }
    fn screen(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();

        let p = ui.painter().clone();
        p.rect_filled(r, 0, BG);
        if self.zoom {
            if let Some(tex) = &self.photo {
                let size = vec2(4., 3.) * ((r.width() - 24.) / 4.).min((r.height() - 84.) / 3.);
                p.image(
                    tex.id(),
                    Rect::from_center_size(r.center(), size),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
            if button(ui, at(r, 12., 8., 96., 32.), "Close", BLUE, false)
                || key(ui, Modifiers::NONE, Key::Escape)
            {
                self.zoom = false
            }
            return;
        }
        if key(ui, Modifiers::CTRL, Key::L) {
            self.toggle()
        }
        let split = self.split(r.width());
        if split {
            self.library = false;
        }
        let search = key(ui, Modifiers::CTRL, Key::K);
        if search || key(ui, Modifiers::NONE, Key::Escape) {
            let searching = ui.memory(|m| m.has_focus(Id::unique("search")));
            self.library = search || !(self.library || searching);
            self.focus_search = self.library;
            self.focus_editor = !self.library;
            if self.focus_editor {
                self.search.clear();
            }
        }
        for (k, d) in [(Key::ArrowUp, -1), (Key::ArrowDown, 1)] {
            if key(ui, Modifiers::ALT, k) {
                let i = self
                    .app
                    .convos
                    .iter()
                    .position(|c| c.key == self.key())
                    .unwrap();
                let next = (i as isize + d).rem_euclid(self.app.convos.len() as isize) as usize;
                self.open(&self.app.convos[next].key.clone());
            }
        }
        let foot = at(r, 0., r.height() - 40., r.width(), 40.);
        let space = Rect::from_min_max(r.min, foot.right_top());
        let side = if split {
            (r.width() * 0.25).clamp(268., 360.)
        } else {
            0.
        };
        let list_only = !split && self.library;
        if split || list_only {
            self.list(
                ui,
                at(
                    space,
                    0.,
                    0.,
                    if split { side } else { space.width() },
                    space.height(),
                ),
            );
        }
        if !list_only {
            self.thread(
                ui,
                at(space, side, 0., space.width() - side, space.height()),
                split,
            )
        }
        p.rect_filled(foot, 0, PANEL);
        p.rect_filled(at(foot, 0., 0., foot.width(), 1.), 0, RULE);
        if button(
            ui,
            at(foot, 8., 4., 106., 32.),
            if self.online {
                "Connected"
            } else {
                "○ Offline"
            },
            if self.online { MINT } else { AMBER },
            false,
        ) {
            self.online = !self.online;
            self.focus_editor = true;
        }
        if foot.width() >= 395. {
            label(
                &p,
                foot.left_center() + vec2(122., 0.),
                if self.online {
                    "Demo only"
                } else {
                    "Sending paused"
                },
                12.,
                DIM,
            );
        }
        if foot.width() > 720. {
            label(
                &p,
                foot.center() - vec2(120., 0.),
                "Ctrl K   Conversations      Ctrl L   Layout",
                12.,
                DIM,
            );
        }
        for (i, name) in ["A  Split", "B  Thread"].iter().enumerate() {
            let active = self.compact == (i == 1);
            if button(
                ui,
                at(foot, foot.width() - 158. + i as f32 * 76., 4., 74., 32.),
                name,
                if active { BLUE } else { DIM },
                active,
            ) && !active
            {
                self.toggle()
            }
        }
    }
    fn list(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter_at(r);
        p.rect_filled(r, 0, PANEL);
        label(&p, r.min + vec2(18., 28.), "Messages", 19., INK);
        p.rect_filled(at(r, r.width() - 1., 0., 1., r.height()), 0, RULE);
        let search = ui.put(
            at(r, 12., 58., r.width() - 24., 32.),
            TextEdit::singleline(&mut self.search)
                .hint_text("Search conversations")
                .id(Id::unique("search")),
        );
        if self.focus_search {
            search.request_focus();
            self.focus_search = false
        }
        let area = at(r, 0., 100., r.width() - 1., r.height() - 100.);
        let q = self.search.to_lowercase();
        let rows: Vec<_> = self
            .app
            .convos
            .iter()
            .filter(|c| c.title.to_lowercase().contains(&q))
            .collect();
        let max = (rows.len() as f32 * 64. - area.height()).max(0.);
        self.list_offset = (self.list_offset + wheel(ui, area)).clamp(0., max);
        let mut next = None;
        if rows.is_empty() {
            label(
                &p,
                area.min + vec2(20., 24.),
                "No conversations found",
                13.,
                DIM,
            );
        }
        let p = p.with_clip_rect(area);
        for (i, c) in rows.iter().enumerate() {
            let row = at(
                area,
                8.,
                i as f32 * 64. - self.list_offset,
                area.width() - 16.,
                64.,
            );
            if !row.intersects(area) {
                continue;
            }
            let hit = ui.interact(
                row.intersect(area),
                Id::unique(("chat", &c.key)),
                Sense::click(),
            );
            let active = self.app.thread_key.as_ref() == Some(&c.key);
            let amount = if self.reduced {
                if active {
                    1.
                } else {
                    0.
                }
            } else {
                ui.ctx()
                    .animate_bool_with_time(hit.id.with("selected"), active, 0.14)
            };
            if amount > 0. {
                p.rect_filled(row, 0, PANEL.lerp_to_gamma(RAISED, amount));
            }
            if hit.hovered() || hit.has_focus() {
                p.rect_filled(row, 0, RAISED);
            }
            if active || hit.has_focus() {
                p.rect_filled(
                    at(row, 0., 0., 2., 64.),
                    0,
                    if hit.has_focus() { MINT } else { BLUE },
                );
            }
            avatar(&p, row.left_center() + vec2(28., 0.), &c.initials, i);
            label(
                &p.with_clip_rect(at(row, 0., 0., row.width() - 62., 64.).intersect(area)),
                row.min + vec2(56., 20.),
                &c.title,
                14.,
                INK,
            );
            let time = crate::draw::list_time(c.date);
            label(&p, row.right_top() + vec2(-58., 20.), &time, 11., DIM);
            let draft = if active {
                Some(&self.app.draft)
            } else {
                self.app.drafts.get(&DraftKey::Chat(c.key.clone()))
            };
            let draft = draft.filter(|d| !d.editor.text.is_empty() || !d.attachments.is_empty());
            let preview = match draft {
                Some(d) => format!(
                    "Draft · {}",
                    if d.editor.text.is_empty() {
                        "Photo"
                    } else {
                        &d.editor.text
                    }
                ),
                None if c.key == self.app.convos[0].key => "See you at the trailhead!".into(),
                None => c.preview.clone(),
            };
            label(
                &p.with_clip_rect(row.shrink(5.).intersect(area)),
                row.min + vec2(56., 42.),
                preview.lines().next().unwrap_or(""),
                12.,
                if draft.is_some() { AMBER } else { DIM },
            );
            if hit.clicked() {
                next = Some(c.key.clone())
            }
        }
        if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            next = rows.first().map(|c| c.key.clone())
        }
        if let Some(k) = next {
            self.open(&k);
            ui.ctx().request_repaint()
        }
    }
    fn thread(&mut self, ui: &mut Ui, r: Rect, split: bool) {
        let p = ui.painter_at(r);
        let k = self.key();
        let c = self.app.open_convo().unwrap();
        p.rect_filled(at(r, 0., 0., r.width(), 60.), 0, PANEL);
        p.rect_filled(at(r, 0., 59., r.width(), 1.), 0, RULE);
        let left = if split { 16. } else { 80. };
        if !split && button(ui, at(r, 6., 14., 66., 32.), "‹ Back", BLUE, false) {
            self.library = true;
            self.focus_search = true;
        }
        avatar(&p, r.min + vec2(left + 17., 30.), &c.initials, 0);
        label(&p, r.min + vec2(left + 44., 21.), &c.title, 15., INK);
        label(&p, r.min + vec2(left + 44., 41.), &c.service, 12., DIM);
        let t = self.threads.get_mut(&k).unwrap();
        if t.older < 3000
            && button(
                ui,
                at(r, r.width() - 104., 14., 94., 32.),
                "Load older",
                BLUE,
                false,
            )
        {
            t.prepend()
        }
        let col = if self.compact { 740. } else { 900. };
        let pad = ((r.width() - col) / 2.).max(12.);
        let composer = at(r, pad, r.height() - 80., r.width() - 2. * pad, 72.);
        let area = at(r, pad, 60., r.width() - 2. * pad, r.height() - 146.);
        // CORE offsets and heights here are logical pixels throughout.
        let view = Viewport::new(0, 0, area.width() as u16, area.height() as u16);
        let width = if self.compact {
            area.width() - 54.
        } else {
            (area.width() * 0.87).min(560.)
        };
        let count = t.messages.len();
        let height = |i: usize| t.messages[i].height(&p, width, self.compact);
        let mut dy = wheel(ui, area);
        if key(ui, Modifiers::NONE, Key::PageUp) {
            dy -= area.height() * 0.85
        }
        if key(ui, Modifiers::NONE, Key::PageDown) {
            dy += area.height() * 0.85
        }
        if dy.round() != 0. {
            t.scroll.scroll_rows(dy.round() as i32, view, height, count);
        }
        let rows = t.scroll.visible(view, height, count);
        let now = ui.input(|i| i.time);
        let mut log = ui.new_child(UiBuilder::new().max_rect(area).id_salt(("thread", &k)));
        log.set_clip_rect(area);
        let p = log.painter().clone();
        for row in rows {
            let m = &t.messages[row.index];
            // History insertion leaves the original ordinal unchanged.
            let ordinal = row.index as isize - t.older as isize;
            let galley = m.layout(&p, width);
            let top = area.top() + row.area.y as f32 - row.skip as f32 + 6.;
            let extra = m.extra(width);
            let w = (galley.size().x + 28.)
                .max(if extra > 0. { width.min(288.) } else { 0. })
                .min(width);
            let x = if self.compact {
                area.left() + 46.
            } else if m.mine {
                area.right() - w
            } else {
                area.left()
            };
            let y = if self.compact { top + 24. } else { top };
            let h = galley.size().y + extra + 20.;
            let bubble = Rect::from_min_size(pos2(x, y), vec2(w, h));
            if self.compact {
                avatar(
                    &p,
                    pos2(area.left() + 18., top + 18.),
                    if m.mine { "ME" } else { &c.initials },
                    usize::from(m.mine),
                );
                label(
                    &p,
                    pos2(x, top + 10.),
                    if m.mine { "You" } else { &c.title },
                    13.,
                    if m.mine { LILAC } else { MINT },
                );
                label(
                    &p,
                    pos2(x + 126., top + 10.),
                    match m.kind {
                        Kind::Read => "9:51  ·  Read",
                        Kind::Photo if !m.mine => "9:41",
                        Kind::Quote => "9:44",
                        Kind::Voice => "9:46",
                        Kind::Link => "9:47",
                        _ if ordinal < 0 => "Earlier",
                        _ => "Today",
                    },
                    12.,
                    DIM,
                );
            } else {
                p.rect_filled(
                    bubble,
                    12,
                    if m.mine {
                        Color32::from_rgb(37, 52, 61)
                    } else {
                        RAISED
                    },
                );
            }
            let content = bubble.min + vec2(14., 10.);
            match m.kind {
                Kind::Photo => {
                    let photo = Rect::from_min_size(content, photo_size(width));
                    if self.photo.is_none() {
                        let due = *self.photo_due.get_or_insert(now + 0.35);
                        if now >= due {
                            let img = demo::photo(4820);
                            self.photo = Some(ui.ctx().load_texture(
                                "demo lake",
                                ColorImage::from_rgba_unmultiplied([640, 480], img.as_raw()),
                                TextureOptions::LINEAR,
                            ));
                        } else {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(60));
                        }
                    }
                    if let Some(tex) = &self.photo {
                        p.image(
                            tex.id(),
                            photo,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                            Color32::WHITE,
                        );
                        if log
                            .interact(photo, Id::unique(("photo", &k, ordinal)), Sense::click())
                            .clicked()
                        {
                            self.zoom = true
                        }
                    } else {
                        p.rect_filled(photo, 0, RULE);
                    }
                    if button(
                        &log,
                        at(bubble, 8., h - 4., 58., 32.),
                        if t.liked { "♥ 3" } else { "♥ 2" },
                        Color32::from_rgb(255, 147, 172),
                        t.liked,
                    ) {
                        t.liked = !t.liked
                    }
                }
                Kind::Quote => {
                    p.rect_filled(Rect::from_min_size(content, vec2(2., 19.)), 0, LILAC);
                    label(
                        &p.with_clip_rect(bubble),
                        content + vec2(10., 9.),
                        "Maya · Last light at the lake yesterday",
                        12.,
                        LILAC,
                    );
                }
                Kind::Voice => {
                    if button(
                        &log,
                        at(bubble, 8., 6., 52., 32.),
                        if t.playing { "Pause" } else { "Play" },
                        MINT,
                        false,
                    ) {
                        t.playing = !t.playing
                    }
                    if t.playing {
                        t.voice += ui.input(|i| i.stable_dt).min(0.1);
                        if t.voice >= 18. {
                            t.voice = 0.;
                            t.playing = false
                        }
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(50));
                    }
                    let wave = at(bubble, 64., 6., w - 120., 32.);
                    for j in 0..36 {
                        let f = j as f32 / 36.;
                        let amp = 3. + 10. * (f * 74.).sin().abs() * (f * 11.).cos().abs();
                        p.vline(
                            wave.left() + wave.width() * f,
                            wave.center().y - amp..=wave.center().y + amp,
                            Stroke::new(2., if f < t.voice / 18. { MINT } else { DIM }),
                        );
                    }
                    let response = log.interact(wave, Id::unique("seek"), Sense::click_and_drag());
                    if let Some(pos) = response.interact_pointer_pos() {
                        t.voice = ((pos.x - wave.left()) / wave.width()).clamp(0., 1.) * 18.;
                    }
                    label(
                        &p,
                        wave.right_center() + vec2(4., 0.),
                        &format!("0:{:02}", (18. - t.voice).ceil() as i32),
                        12.,
                        DIM,
                    );
                }
                Kind::Read if !self.compact => {
                    label(
                        &p,
                        bubble.right_bottom() - vec2(100., -10.),
                        "✓✓ Read · 9:51",
                        12.,
                        DIM,
                    );
                }
                _ => {}
            }
            let text = Rect::from_min_size(content + vec2(0., extra), galley.size());
            let mut message = log.new_child(UiBuilder::new().max_rect(text).id_salt(ordinal));
            message.place(text, Label::new(galley).selectable(true));
        }
        let uncertain = t.uncertain.is_some();
        let attached = !self.app.draft.attachments.is_empty();
        let bar = at(composer, 0., 0., composer.width(), 20.);
        let status = if uncertain {
            "Result unknown · Check before retry"
        } else if attached {
            "Lake photo · attached"
        } else if !self.app.draft.editor.text.is_empty() {
            "Draft saved in this session"
        } else {
            "Today · Demo"
        };
        label(
            ui.painter(),
            bar.left_center(),
            status,
            12.,
            if uncertain { AMBER } else { DIM },
        );
        if button(
            ui,
            at(composer, 0., 30., 32., 32.),
            if attached { "×" } else { "+" },
            LILAC,
            false,
        ) {
            if attached {
                self.app.draft.attachments.clear()
            } else if let Ok(f) = crate::attach::stage(b"fictional placeholder", "Lake.png") {
                self.app.draft.attachments.push(f)
            }
        }
        let box_r = at(composer, 40., 23., composer.width() - 112., 46.);
        ui.painter().rect_filled(box_r, 0, RAISED);
        let id = Id::unique(("editor", self.app.draft.id));
        if self.focus_editor {
            ui.memory_mut(|m| m.request_focus(id));
            self.focus_editor = false
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(box_r.shrink(6.)));
        child.set_clip_rect(box_r);
        let edit = &mut self.app.draft.editor;
        let output = ScrollArea::vertical()
            .id_salt(id)
            .show(&mut child, |child| {
                TextEdit::multiline(&mut edit.text)
                    .id(id)
                    .frame(Frame::NONE)
                    .hint_text("Message")
                    .desired_width(box_r.width() - 12.)
                    .desired_rows(2)
                    .char_limit(1024)
                    .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                    .show(child)
            })
            .inner;
        if let Some(range) = output.cursor_range {
            edit.cursor = edit
                .text
                .char_indices()
                .nth(range.primary.index.into())
                .map_or(edit.text.len(), |(i, _)| i);
        }
        let focused = output.response.has_focus();
        if focused {
            ui.painter()
                .rect_filled(at(box_r, 0., 44., box_r.width(), 2.), 0, BLUE);
        }
        let enabled = self.online && (uncertain || attached || !edit.text.trim().is_empty());
        let send = at(composer, composer.width() - 66., 30., 66., 32.);
        if enabled {
            if button(
                ui,
                send,
                if uncertain { "Check" } else { "Send ↑" },
                MINT,
                false,
            ) || (!uncertain && focused && key(ui, Modifiers::NONE, Key::Enter))
            {
                self.reconcile_or_submit()
            }
        } else {
            label(
                ui.painter(),
                send.left_center() + vec2(10., 0.),
                if uncertain { "Check" } else { "Send ↑" },
                12.,
                DIM,
            );
        }
    }
}
impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.screen(ui)
    }
}
fn key(ui: &Ui, m: Modifiers, k: Key) -> bool {
    ui.input_mut(|i| i.consume_key(m, k))
}
fn wheel(ui: &Ui, r: Rect) -> f32 {
    ui.input(|i| {
        if i.pointer.hover_pos().is_some_and(|pos| r.contains(pos)) {
            -i.smooth_scroll_delta().y
        } else {
            0.
        }
    })
}
fn at(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(x, y), vec2(w, h))
}
fn label(p: &Painter, pos: Pos2, s: &str, size: f32, color: Color32) {
    p.text(
        pos,
        Align2::LEFT_CENTER,
        s,
        FontId::proportional(size),
        color,
    );
}
fn avatar(p: &Painter, pos: Pos2, s: &str, i: usize) {
    let c = [MINT, LILAC, AMBER, BLUE][i % 4];
    p.circle_filled(pos, 17., c.gamma_multiply(0.18));
    p.text(pos, Align2::CENTER_CENTER, s, FontId::proportional(12.), c);
}
fn button(ui: &Ui, r: Rect, name: &str, color: Color32, active: bool) -> bool {
    let hit = ui
        .interact(
            r,
            ui.scope_id().with((name, r.top().to_bits())),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter();
    if active || hit.hovered() || hit.has_focus() {
        p.rect_filled(r, 0, RAISED);
    }
    if active || hit.has_focus() {
        p.rect_filled(at(r, 0., 30., r.width(), 2.), 0, BLUE);
    }
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(13.),
        color,
    );
    hit.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(
        ctx: &Context,
        w: &mut Window,
        width: f32,
        time: f64,
        events: Vec<Event>,
    ) -> FullOutput {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| w.screen(ui),
        );
        // These headless tests inspect shapes without a renderer to upload textures.
        output.textures_delta.clear();
        output
    }
    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            physical_key: None,
            pressed: true,
            repeat: false,
        }
    }
    #[test]
    fn layout_switch_keeps_editor_selection_attachment_and_anchor() {
        let mut w = Window::new(true);
        let ctx = Context::default();
        let k = w.key();
        w.focus_editor = true;
        w.app
            .draft
            .attachments
            .push(crate::attach::stage(b"test", "lake.png").unwrap());
        let t = w.threads.get_mut(&k).unwrap();
        t.prepend();
        t.scroll.scroll_to(20);
        let id = w.app.draft.id;
        assert!(w.split(1500.));
        frame(&ctx, &mut w, 1500., 0., vec![]);
        frame(&ctx, &mut w, 1500., 0.1, vec![Event::Text("hello".into())]);
        frame(
            &ctx,
            &mut w,
            1500.,
            0.2,
            vec![press(Key::ArrowLeft, Modifiers::NONE)],
        );
        assert_eq!(w.app.draft.editor.cursor, 4);
        for (i, width) in [1500., 440., 440., 1500.].into_iter().enumerate() {
            let events = if i == 0 || i == 2 {
                vec![press(Key::L, Modifiers::CTRL)]
            } else {
                vec![]
            };
            let output = frame(&ctx, &mut w, width, 1. + i as f64, events);
            assert!(!output.shapes.is_empty());
            assert_eq!(w.split(width), i == 3);
            assert_eq!(w.compact, i < 2);
            assert_eq!(w.key(), k);
            assert_eq!(w.app.draft.id, id);
            assert_eq!(w.app.draft.editor.text, "hello");
            assert_eq!(w.app.draft.editor.cursor, 4);
            assert_eq!(w.app.draft.attachments.len(), 1);
            assert_eq!(w.threads[&k].scroll.anchor(), 20);
        }
    }
    #[test]
    fn compact_back_and_recipient_round_trip() {
        let mut w = Window::new(false);
        let ctx = Context::default();
        let first = w.key();
        w.app.draft.editor.insert("private");
        w.toggle();
        frame(
            &ctx,
            &mut w,
            1500.,
            0.,
            vec![press(Key::Escape, Modifiers::NONE)],
        );
        assert!(w.library);
        let second = w.app.convos[1].key.clone();
        w.open(&second);
        assert!(!w.library);
        assert_eq!(w.app.draft.editor.text, "Let’s take the ridge");
        w.open(&first);
        assert_eq!(w.app.draft.editor.text, "private");
        assert!(!w.split(1500.));
        w.toggle();
        assert!(!w.split(440.) && w.split(1500.));
    }
    #[test]
    fn committed_ime_survives_disconnect_and_uncertain_result_is_scoped() {
        let mut w = Window::new(true);
        let ctx = Context::default();
        w.focus_editor = true;
        frame(&ctx, &mut w, 440., 0., vec![]);
        frame(
            &ctx,
            &mut w,
            440.,
            0.1,
            vec![Event::Ime(ImeEvent::Preedit {
                text: "ka".into(),
                active_range_chars: None,
            })],
        );
        frame(
            &ctx,
            &mut w,
            440.,
            0.2,
            vec![Event::Ime(ImeEvent::Commit("か".into()))],
        );
        w.reconcile_or_submit();
        assert_eq!(w.app.draft.editor.text, "か");
        w.online = true;
        let k = w.key();
        let count = w.threads[&k].messages.len();
        w.reconcile_or_submit();
        assert!(w.threads[&k].uncertain.is_some());
        assert_eq!(w.threads[&k].messages.len(), count);
        w.app.draft.editor.insert("follow-up");
        w.online = false;
        w.reconcile_or_submit();
        w.open(&w.app.convos[1].key.clone());
        assert!(w.threads[&w.key()].uncertain.is_none());
        w.open(&k);
        w.online = true;
        w.reconcile_or_submit();
        assert_eq!(w.threads[&k].messages.len(), count + 1);
        assert_eq!(w.threads[&k].messages.last().unwrap().body, "か");
        assert_eq!(w.app.draft.editor.text, "follow-up");
    }
    #[test]
    fn delayed_photo_and_history_keep_the_same_clipped_row() {
        let mut w = Window::new(true);
        let ctx = Context::default();
        let k = w.key();
        let t = w.threads.get_mut(&k).unwrap();
        t.prepend();
        t.scroll.scroll_to(50);
        let vp = Viewport::new(0, 0, 400, 400);
        t.scroll.scroll_rows(13, vp, |_| 90, t.messages.len());
        let before = (t.scroll.anchor(), t.scroll.offset());
        frame(&ctx, &mut w, 440., 0., vec![]);
        assert!(w.photo.is_none());
        w.threads.get_mut(&k).unwrap().prepend();
        frame(&ctx, &mut w, 440., 1., vec![]);
        assert!(w.photo.is_some());
        let t = &w.threads[&k];
        assert_eq!(
            (t.scroll.anchor(), t.scroll.offset()),
            (before.0 + 50, before.1)
        );
        assert!(matches!(t.messages[t.scroll.anchor()].kind, Kind::Photo));
        let calls = std::cell::Cell::new(0);
        let rows = t.scroll.visible(
            vp,
            |i| {
                calls.set(calls.get() + 1);
                if i % 2 == 0 {
                    90
                } else {
                    45
                }
            },
            t.messages.len(),
        );
        assert_eq!(rows[0].skip, 13);
        assert!(calls.get() < 20);
        assert!(rows.iter().all(|r| r.area.bottom() <= vp.bottom()));
    }
    #[test]
    fn pointer_switch_back_and_restore_wide_split() {
        let mut w = Window::new(true);
        let ctx = Context::default();
        let mut now = 0.;
        let mut click = |w: &mut Window, pos: Pos2| {
            frame(&ctx, w, 1500., now, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                now += 0.05;
                frame(
                    &ctx,
                    w,
                    1500.,
                    now,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
        };
        click(&mut w, pos2(1452., 700.));
        assert!(w.compact);
        click(&mut w, pos2(35., 30.));
        assert!(w.library);
        click(&mut w, pos2(1375., 700.));
        assert!(!w.library && w.split(1500.));
    }
}
