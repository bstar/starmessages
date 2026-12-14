//! Both presentations of the design, in its three looks. Graphics draw with
//! CORE surface primitives in logical pixels scaled to the slot; cells draw
//! the same structure into the slot's buffer.
use starcore::terminal_graphics::text::ui_sans_width;
use crate::app::{App, FullImg, Img, Skin, SkinBudget};
use crate::edit;
use starcore::image::RgbaImage;
use crate::model::{self, Body, Convo, Message};
use crate::worker::STEPS;
use jiff::{tz::TimeZone, Timestamp, Zoned};
use starcore::native_surface::{Cursor, PixelRect, Primitive, Surface, TextCaret};
use starcore::ratatui::{
    buffer::Buffer,
    style::{Color, Modifier, Style},
};
use unicode_width::UnicodeWidthChar;

/// The three looks: Messages' light and dark, and the original Kanagawa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    #[default]
    Light,
    Dark,
    Kanagawa,
}

impl Look {
    pub const ALL: [Look; 3] = [Look::Light, Look::Dark, Look::Kanagawa];
    pub fn name(self) -> &'static str {
        match self {
            Look::Light => "light",
            Look::Dark => "dark",
            Look::Kanagawa => "kanagawa",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Look::Light => "Light",
            Look::Dark => "Dark",
            Look::Kanagawa => "Kanagawa",
        }
    }
    pub fn parse(s: &str) -> Option<Look> {
        Look::ALL.into_iter().find(|l| l.name() == s.trim())
    }
    pub fn next(self) -> Look {
        Look::ALL[(Look::ALL.iter().position(|l| *l == self).unwrap_or(0) + 1) % Look::ALL.len()]
    }
    pub fn palette(self) -> &'static Palette {
        match self {
            Look::Light => &LIGHT,
            Look::Dark => &DARK_LOOK,
            Look::Kanagawa => &KANAGAWA,
        }
    }
}

/// Colours by role.
pub struct Palette {
    /// The thread and composer panes.
    pub bg: &'static str,
    /// The conversation list pane.
    pub sidebar: &'static str,
    /// Incoming bubbles, cards and the frame between the panes.
    pub surface: &'static str,
    /// The selected conversation, and the ink on it.
    pub selected: &'static str,
    pub sel_ink: &'static str,
    pub line: &'static str,
    pub ink: &'static str,
    pub high: &'static str,
    pub muted: &'static str,
    pub dim: &'static str,
    /// iMessage blue (my bubbles, badges) and SMS green.
    pub accent: &'static str,
    pub green: &'static str,
    pub pink: &'static str,
    pub yellow: &'static str,
    pub red: &'static str,
    /// Ink on accent and green fills.
    pub on_accent: &'static str,
    /// A focused field, the tapback bar and menus; the emoji picker.
    pub raised: &'static str,
    pub popover: &'static str,
    /// The composer's field, at rest and focused.
    pub field: &'static str,
    pub field_focus: &'static str,
    /// The round badge over a video, and its play mark.
    pub scrim: &'static str,
    pub scrim_ink: &'static str,
    pub grip: &'static str,
    /// Placeholder rows while the list loads.
    pub skeleton: &'static str,
    /// Avatar colours and group sender names.
    pub tones: [&'static str; 12],
    /// Dark text on a coloured bubble reads thin in the regular face; light
    /// text does not.
    pub bold_mine: bool,
}

const GRAYS: [&str; 12] = ["#8e929b"; 12];
const LIGHT: Palette = Palette {
    bg: "#ffffff",
    sidebar: "#f2f2f5",
    surface: "#e9e9eb",
    selected: "#0870eb",
    sel_ink: "#ffffff",
    line: "#d1d1d6",
    ink: "#1c1c1e",
    high: "#000000",
    muted: "#5e5e63",
    dim: "#6e6e73",
    accent: "#0870eb",
    green: "#1a8737",
    pink: "#c2185b",
    yellow: "#9a5b00",
    red: "#d70015",
    on_accent: "#ffffff",
    raised: "#ffffff",
    popover: "#ffffff",
    field: "#ffffff",
    field_focus: "#ffffff",
    scrim: "#1c1c1e",
    scrim_ink: "#ffffff",
    grip: "#b8b8bf",
    skeleton: "#ececf0",
    tones: ["#7c808a"; 12],
    bold_mine: false,
};
const DARK_LOOK: Palette = Palette {
    bg: "#1e1e1e",
    sidebar: "#262628",
    surface: "#3a3a3c",
    selected: "#0870eb",
    sel_ink: "#ffffff",
    line: "#48484a",
    ink: "#f2f2f7",
    high: "#ffffff",
    muted: "#a1a1a6",
    dim: "#8e8e93",
    accent: "#0870eb",
    green: "#1a8737",
    pink: "#ff6482",
    yellow: "#ffd60a",
    red: "#ff6961",
    on_accent: "#ffffff",
    raised: "#2c2c2e",
    popover: "#2c2c2e",
    field: "#1e1e1e",
    field_focus: "#2c2c2e",
    scrim: "#1c1c1e",
    scrim_ink: "#ffffff",
    grip: "#5a5a5e",
    skeleton: "#2c2c2e",
    tones: GRAYS,
    bold_mine: false,
};
const KANAGAWA: Palette = Palette {
    bg: "#1f1f28",
    sidebar: "#1a1a22",
    surface: "#2a2a37",
    selected: "#223249",
    sel_ink: "#dcd7ba",
    line: "#363646",
    ink: "#dcd7ba",
    high: "#ece6c8",
    muted: "#a6a391",
    dim: "#8f8d80",
    accent: "#7e9cd8",
    green: "#98bb6c",
    pink: "#d27e99",
    yellow: "#e6c384",
    red: "#e46876",
    on_accent: "#16161d",
    raised: "#2d2d3b",
    popover: "#26262f",
    field: "#2a2a37",
    field_focus: "#2d2d3b",
    scrim: "#16161d",
    scrim_ink: "#ece6c8",
    grip: "#54546d",
    skeleton: "#23232e",
    tones: [
        "#d27e99", "#7e9cd8", "#98bb6c", "#e6c384", "#957fb8", "#7aa89f", "#ffa066", "#938aa9",
        "#7fb4ca", "#e46876", "#c0a36e", "#a3d4d5",
    ],
    bold_mine: true,
};

static LOOK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Draw in `look` from now on.
pub fn set_look(look: Look) {
    let i = Look::ALL.iter().position(|l| *l == look).unwrap_or(0);
    LOOK.store(i as u8, std::sync::atomic::Ordering::Relaxed);
}
pub fn look() -> Look {
    Look::ALL[usize::from(LOOK.load(std::sync::atomic::Ordering::Relaxed)) % Look::ALL.len()]
}
/// The palette being drawn.
pub fn pal() -> &'static Palette {
    look().palette()
}
pub fn tone(i: usize) -> &'static str {
    let t = &pal().tones;
    t[i % t.len()]
}

// Graphical metrics, in logical pixels.
pub const LIST_TOP: f32 = 86.0;
pub const ROW_H: f32 = 48.0;
/// The app frame's outer corners, in pixels, and the padding inside it
/// (beyond CORE's own 8) that keeps the panes clear of the curve.
pub const WINDOW_RADIUS: u16 = 22;
pub const WINDOW_PADDING: u16 = 6;
/// The panes' corners inside the frame, in logical pixels.
const PANE_RADIUS: f32 = 10.0;
const CHAR: f32 = 0.6;
/// Message text weight: see `Palette::bold_mine`.
fn bubble_bold(mine: bool) -> bool {
    mine && pal().bold_mine
}

// ---------------------------------------------------------------- time

fn zoned(ts: i64) -> Option<Zoned> {
    Some(Timestamp::from_second(ts).ok()?.to_zoned(TimeZone::system()))
}
pub fn clock(ts: i64) -> String {
    zoned(ts)
        .map(|z| z.strftime("%-I:%M %p").to_string())
        .unwrap_or_default()
}
fn days_ago(ts: i64) -> Option<i64> {
    let z = zoned(ts)?;
    let today = Zoned::now().with_time_zone(TimeZone::system()).date();
    Some(z.date().until(today).ok()?.get_days().into())
}
pub fn list_time(ts: i64) -> String {
    let Some(z) = zoned(ts) else {
        return String::new();
    };
    match days_ago(ts) {
        Some(0) => clock(ts),
        Some(1) => "Yesterday".into(),
        Some(2..=6) => z.strftime("%a").to_string(),
        _ if z.year() == Zoned::now().year() => z.strftime("%b %-d").to_string(),
        _ => z.strftime("%-m/%-d/%y").to_string(),
    }
}
fn sep_label(ts: i64) -> (String, String) {
    let Some(z) = zoned(ts) else {
        return (String::new(), String::new());
    };
    let day = match days_ago(ts) {
        Some(0) => "Today".into(),
        Some(1) => "Yesterday".into(),
        Some(2..=6) => z.strftime("%A").to_string(),
        _ if z.year() == Zoned::now().year() => z.strftime("%a, %b %-d").to_string(),
        _ => z.strftime("%b %-d, %Y").to_string(),
    };
    (day, clock(ts))
}

// ---------------------------------------------------------------- text

fn width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}
fn truncate(s: &str, max: usize) -> String {
    if width(s) <= max {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if w + cw + 1 > max {
            break;
        }
        out.push(c);
        w += cw;
    }
    out.push('…');
    out
}
fn wrap(text: &str, max: usize) -> Vec<String> {
    let max = max.max(4);
    let mut lines = vec![];
    for para in text.split('\n') {
        let mut line = String::new();
        let mut lw = 0;
        for word in para.split(' ') {
            let ww = width(word);
            if lw > 0 && lw + 1 + ww > max {
                lines.push(std::mem::take(&mut line));
                lw = 0;
            }
            if ww > max {
                for c in word.chars() {
                    let cw = c.width().unwrap_or(0);
                    if lw + cw > max {
                        lines.push(std::mem::take(&mut line));
                        lw = 0;
                    }
                    line.push(c);
                    lw += cw;
                }
                continue;
            }
            if lw > 0 {
                line.push(' ');
                lw += 1;
            }
            line.push_str(word);
            lw += ww;
        }
        lines.push(line);
    }
    while lines.len() > 1 && lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

// ---------------------------------------------------------------- thread model

/// One vertical piece of the conversation, shared by both presentations.
enum Block {
    Sep(String, String),
    Event(String),
    Name(String, usize),
    Bubble {
        guid: String,
        text: String,
        mine: bool,
        sms: bool,
        first: bool,
        #[allow(dead_code)]
        last: bool,
        /// Shown reactions, each with whether it is mine.
        reactions: Vec<(String, bool)>,
        /// Initials, tone and handle of the sender, beside the last bubble.
        avatar: Option<(String, usize, String)>,
        indent: bool,
        faded: bool,
    },
    Attachment {
        id: i64,
        label: String,
        /// Has a picture: a photo, or a video's poster frame.
        image: bool,
        video: bool,
        mine: bool,
        indent: bool,
        /// Logical size of a photo preview.
        size: (f32, f32),
    },
    Note(String, bool, &'static str),
}

fn blocks(app: &App) -> Vec<Block> {
    let Some(convo) = app.open_convo().or_else(|| {
        // A brand-new conversation has pending echoes but no chat yet.
        None
    }) else {
        return pending_only(app);
    };
    let group = convo.group;
    let mut messages: Vec<Message> = app.thread.clone();
    messages.extend(app.pending_messages());
    let mixed = messages.iter().any(|m| !m.is_sms()) && messages.iter().any(Message::is_sms);
    let last_mine = messages
        .iter()
        .rposition(|m| m.from_me && !m.pending && !m.failed && !m.is_event());
    let mut out = vec![];
    for (i, m) in messages.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| messages.get(p));
        let next = messages.get(i + 1);
        let new_time = prev.is_none_or(|p| m.date - p.date > 3600);
        if new_time {
            let (day, at) = sep_label(m.date);
            out.push(Block::Sep(day, at));
        }
        if let Body::Event(text) = &m.body {
            out.push(Block::Event(text.clone()));
            continue;
        }
        let same = |a: &Message, b: &Message| {
            a.from_me == b.from_me && a.sender == b.sender && !a.is_event() && !b.is_event()
        };
        let first = new_time || prev.is_none_or(|p| !same(p, m) || m.date - p.date > 300);
        let last = next.is_none_or(|n| !same(m, n) || n.date - m.date > 300 || n.date - m.date > 3600);
        let mine = m.from_me;
        let indent = group && !mine;
        if first && indent {
            out.push(Block::Name(
                app.contacts.first_name(&m.sender),
                model::tone_for(&format!("h:{}", model::handle_key(&m.sender))),
            ));
        }
        for a in &m.attachments {
            out.push(Block::Attachment {
                id: a.id,
                label: a.label(),
                image: a.is_image() || a.is_video(),
                video: a.is_video(),
                mine,
                indent,
                size: photo_size(app, a.id),
            });
        }
        let text = m.text().trim();
        if !text.is_empty() {
            let avatar = (indent && last).then(|| {
                let name = app.contacts.display(&m.sender);
                (
                    model::initials(&name),
                    model::tone_for(&format!("h:{}", model::handle_key(&m.sender))),
                    m.sender.clone(),
                )
            });
            let mut reactions: Vec<(String, bool)> = m
                .reactions
                .iter()
                .filter(|r| !(r.from_me && app.my_reacts.contains_key(&m.guid)))
                .map(|r| (model::React::of(r).shown().to_string(), r.from_me))
                .collect();
            if let Some(Some(r)) = app.my_reacts.get(&m.guid) {
                reactions.push((r.shown().to_string(), true));
            }
            out.push(Block::Bubble {
                guid: m.guid.clone(),
                text: text.to_string(),
                mine,
                sms: m.is_sms(),
                first,
                last,
                reactions,
                avatar,
                indent,
                faded: m.pending,
            });
        }
        if m.edited {
            out.push(Block::Note("Edited".into(), mine, pal().dim));
        }
        if mine && m.is_sms() && mixed && last {
            out.push(Block::Note("Sent as Text Message".into(), true, pal().dim));
        }
        if m.failed {
            out.push(Block::Note("Not delivered".into(), true, pal().red));
        } else if m.pending && next.is_none() {
            out.push(Block::Note("Sending…".into(), true, pal().dim));
        } else if Some(i) == last_mine {
            if m.read_at > 0 && !group {
                out.push(Block::Note(format!("Read {}", clock(m.read_at)), true, pal().dim));
            } else if m.delivered && !m.is_sms() {
                out.push(Block::Note("Delivered".into(), true, pal().dim));
            }
        }
    }
    out
}
/// Photos keep their shape inside a 240 × 220 box; until one arrives the
/// approved 220 × 132 card holds its place.
fn photo_size(app: &App, id: i64) -> (f32, f32) {
    match app.images.get(&id) {
        Some(Img::Ready(img)) => {
            let (w, h) = (img.width() as f32, img.height() as f32);
            let s = (240.0 / w).min(220.0 / h);
            ((w * s).max(60.0), (h * s).max(48.0))
        }
        _ => (220.0, 132.0),
    }
}

/// Resize, round the corners and encode a preview as a CORE skin asset.
fn make_skin(img: &RgbaImage, w: u32, h: u32, radius: f32) -> Option<Skin> {
    use starcore::image::imageops::{resize, FilterType};
    let mut scale = 1.0_f32;
    loop {
        let (sw, sh) = (((w as f32 * scale) as u32).max(8), ((h as f32 * scale) as u32).max(8));
        let mut out = resize(img, sw, sh, FilterType::Triangle);
        let r = radius * scale;
        for (x, y, px) in out.enumerate_pixels_mut() {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = if fx < r { r } else if fx > sw as f32 - r { sw as f32 - r } else { fx };
            let cy = if fy < r { r } else if fy > sh as f32 - r { sh as f32 - r } else { fy };
            let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            let a = (r - d + 0.5).clamp(0.0, 1.0);
            px.0[3] = (f32::from(px.0[3]) * a) as u8;
        }
        let (asset, png) = starcore::terminal_graphics::assets::encode_skin(&out).ok()?;
        if png.len() <= 320_000 || scale < 0.4 {
            return (png.len() <= 900_000).then(|| Skin { asset, png, size: [sw as u16, sh as u16] });
        }
        scale *= 0.75;
    }
}

/// Place a photo as a sprite, clipped to the visible thread. False means the
/// caller should draw the placeholder card instead.
#[allow(clippy::too_many_arguments)]
fn draw_photo(p: &mut Paint, app: &mut App, id: i64, img: &RgbaImage, x: f32, y: f32, w: f32, h: f32, clip_top: f32) -> bool {
    let res = p.k.clamp(1.0, 1.5);
    let key = (id, (w * res) as u16, (h * res) as u16);
    let skin = app
        .skins
        .entry(key)
        .or_insert_with(|| make_skin(img, u32::from(key.1), u32::from(key.2), 14.0 * res));
    let Some(skin) = skin.as_ref() else {
        return false;
    };
    place(p, &mut app.budget, skin, x, y, w, h, clip_top)
}

/// Put a skin on the surface at (x, y, w, h), cut off above `clip_top`.
#[allow(clippy::too_many_arguments)]
fn place(p: &mut Paint, budget: &mut SkinBudget, skin: &Skin, x: f32, y: f32, w: f32, h: f32, clip_top: f32) -> bool {
    let k = p.k;
    let (x0, y0) = ((x * k).round(), (y * k).round());
    let (x1, y1) = (((x + w) * k).round(), ((y + h) * k).round());
    let (cx0, cy0) = (x0.max(0.0), y0.max((clip_top * k).round()));
    let (cx1, cy1) = (x1.min(f32::from(p.s.width)), y1.min(f32::from(p.s.height)));
    if cx1 - cx0 < 4.0 || cy1 - cy0 < 4.0 {
        return true;
    }
    let (sw, sh) = (f32::from(skin.size[0]), f32::from(skin.size[1]));
    let fx = |v: f32| ((v - x0) / (x1 - x0) * sw).round().clamp(0.0, sw) as u16;
    let fy = |v: f32| ((v - y0) / (y1 - y0) * sh).round().clamp(0.0, sh) as u16;
    let source = PixelRect::new(fx(cx0), fy(cy0), fx(cx1) - fx(cx0), fy(cy1) - fy(cy0));
    if source.width < 4 || source.height < 4 || p.asset_bytes + skin.png.len() > 3_500_000 || !p.room() {
        return false;
    }
    if !budget.admit(skin) {
        return false;
    }
    p.asset_bytes += skin.png.len();
    p.s.assets.insert(skin.asset.clone(), Some(skin.png.clone()));
    p.s.nodes.push(Primitive::Sprite {
        rect: PixelRect::new(cx0 as u16, cy0 as u16, (cx1 - cx0) as u16, (cy1 - cy0) as u16),
        asset: skin.asset.clone(),
        source,
        insets: Some([1, 1, 1, 1]),
        tint: None,
    });
    true
}

/// A contact's photo in a circle of diameter `d`. False when there is none
/// (or it cannot be shown), so the caller draws the initials instead.
#[allow(clippy::too_many_arguments)]
fn face(p: &mut Paint, app: &mut App, handle: &str, x: f32, y: f32, d: f32, clip_top: f32) -> bool {
    let key = model::handle_key(handle);
    let Some(img) = app.photos.get(&key).cloned() else {
        return false;
    };
    let px = (d * p.k.clamp(1.0, 2.0)).round() as u16;
    let skin = app.face_skins.entry((key, px)).or_insert_with(|| {
        let side = img.width().min(img.height());
        let sq = starcore::image::imageops::crop_imm(&*img, (img.width() - side) / 2, (img.height() - side) / 2, side, side).to_image();
        make_skin(&sq, u32::from(px), u32::from(px), f32::from(px) / 2.0)
    });
    let Some(skin) = skin.as_ref() else {
        return false;
    };
    place(p, &mut app.budget, skin, x, y, d, d, clip_top)
}

fn pending_only(app: &App) -> Vec<Block> {
    app.pending_messages()
        .into_iter()
        .map(|m| Block::Bubble {
            guid: m.guid.clone(),
            text: m.text().to_string(),
            mine: true,
            sms: false,
            first: true,
            last: true,
            reactions: vec![],
            avatar: None,
            indent: false,
            faded: m.pending,
        })
        .collect()
}

// ---------------------------------------------------------------- native painter

struct Paint {
    s: Surface,
    k: f32,
    asset_bytes: usize,
}
impl Paint {
    fn new(size: [u16; 2], k: f32, background: &str) -> Self {
        Self {
            s: Surface::new(size[0].max(1), size[1].max(1), background.into()).with_ui_text().with_ui_sans(),
            k,
            asset_bytes: 0,
        }
    }
    fn w(&self) -> f32 {
        f32::from(self.s.width) / self.k
    }
    fn h(&self) -> f32 {
        f32::from(self.s.height) / self.k
    }
    /// Logical rectangle → clipped physical rectangle.
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Option<PixelRect> {
        let (mut x0, mut y0) = ((x * self.k).round(), (y * self.k).round());
        let (mut x1, mut y1) = (((x + w) * self.k).round(), ((y + h) * self.k).round());
        x0 = x0.max(0.0);
        y0 = y0.max(0.0);
        x1 = x1.min(f32::from(self.s.width));
        y1 = y1.min(f32::from(self.s.height));
        (x1 > x0 && y1 > y0).then(|| {
            PixelRect::new(x0 as u16, y0 as u16, (x1 - x0) as u16, (y1 - y0) as u16)
        })
    }
    fn full(&self, x: f32, y: f32, w: f32, h: f32) -> Option<PixelRect> {
        let r = self.rect(x, y, w, h)?;
        let want_w = (w * self.k).round() as u16;
        let want_h = (h * self.k).round() as u16;
        (r.height + 1 >= want_h && r.width + 1 >= want_w).then_some(r)
    }
    fn room(&self) -> bool {
        self.s.nodes.len() < 3900
    }
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, color: &str, radius: f32) {
        if let (Some(r), true) = (self.rect(x, y, w, h), self.room()) {
            let radius = ((radius * self.k).round() as u16).min(r.width / 2).min(r.height / 2);
            self.s.fill(r, color, radius);
        }
    }
    /// The whole surface as a pane on the frame, rounded at the top, the
    /// bottom or both.
    fn pane(&mut self, color: &str, top: bool, bottom: bool) {
        let (w, h) = (self.w(), self.h());
        self.fill(0.0, 0.0, w, h, color, PANE_RADIUS);
        if !top {
            self.fill(0.0, 0.0, w, (h / 2.0).min(PANE_RADIUS + 1.0), color, 0.0);
        }
        if !bottom {
            let band = (h / 2.0).min(PANE_RADIUS + 1.0);
            self.fill(0.0, h - band, w, band, color, 0.0);
        }
    }
    fn circle(&mut self, x: f32, y: f32, d: f32, color: &str) {
        self.fill(x, y, d, d, color, d / 2.0);
    }
    fn border(&mut self, x: f32, y: f32, w: f32, h: f32, color: &str, radius: f32) {
        if let (Some(r), true) = (self.full(x, y, w, h), self.room()) {
            self.s.nodes.push(Primitive::Border {
                rect: r,
                color: color.into(),
                radius: (radius * self.k).round() as u16,
            });
        }
    }
    fn text_node(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str, color: &str, size: f32, bold: bool, mono: bool) -> Option<u16> {
        let r = self.full(x, y, w, h)?;
        if t.is_empty() || !self.room() {
            return None;
        }
        let node = self.s.nodes.len() as u16;
        self.s.nodes.push(Primitive::Text {
            rect: r,
            text: t.replace(['\n', '\r', '\t'], " "),
            color: color.into(),
            size: (size * self.k).round().max(4.0) as u16,
            bold,
            mono,
        });
        Some(node)
    }
    fn text(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str, color: &str, size: f32, bold: bool) {
        self.text_node(x, y, w, h, t, color, size, bold, false);
    }
    fn mono(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str, color: &str, size: f32, bold: bool) {
        self.text_node(x, y, w, h, t, color, size, bold, true);
    }
    fn centered(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str, color: &str, size: f32, bold: bool) {
        if let Some(n) = self.text_node(x, y, w, h, t, color, size, bold, false) {
            self.s.centered_text.push(n);
        }
    }
    fn right(&mut self, x: f32, y: f32, w: f32, h: f32, t: &str, color: &str, size: f32, bold: bool) {
        if let Some(n) = self.text_node(x, y, w, h, t, color, size, bold, false) {
            self.s.right_aligned_text.push(n);
        }
    }
    /// Show `c` while the pointer is over this logical rectangle.
    fn cursor(&mut self, x: f32, y: f32, w: f32, h: f32, c: Cursor) {
        if let Some(r) = self.rect(x, y, w, h) {
            self.s.cursor(r, c);
        }
    }
    /// A logical font size as the frontend draws it, in physical pixels.
    fn px(&self, size: f32) -> f32 {
        (size * self.k).round().max(4.0)
    }
    /// The logical width of `t` in the UI face.
    fn tw(&self, t: &str, size: f32) -> f32 {
        self.twb(t, size, false)
    }
    fn twb(&self, t: &str, size: f32, bold: bool) -> f32 {
        ui_sans_width(t, self.px(size), bold) / self.k
    }
    /// `t`, cut with an ellipsis to fit `max` logical pixels.
    fn fit(&self, t: &str, max: f32, size: f32) -> String {
        if self.tw(t, size) <= max {
            return t.to_string();
        }
        let bounds: Vec<usize> = t.char_indices().map(|(i, _)| i).collect();
        let (mut lo, mut hi) = (0, bounds.len().saturating_sub(1));
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.tw(&format!("{}…", t[..bounds[mid]].trim_end()), size) <= max {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        format!("{}…", t[..bounds.get(lo).copied().unwrap_or(0)].trim_end())
    }
    /// Text wrapped as `wrap` does, as the bytes of `text` on each line.
    fn wrap_ranges(&self, text: &str, max: f32, size: f32, bold: bool) -> Vec<std::ops::Range<usize>> {
        let mut at = 0;
        let mut out = vec![];
        for line in self.wrap(text, max, size, bold) {
            // A line is a stretch of the text; the space or newline a wrap
            // dropped sits before it.
            let start = text[at..].find(line.as_str()).map_or(at, |i| at + i);
            at = start + line.len();
            out.push(start..at);
        }
        out
    }
    /// Text wrapped at spaces into lines of at most `max` logical pixels.
    fn wrap(&self, text: &str, max: f32, size: f32, bold: bool) -> Vec<String> {
        let max = max.max(size * 2.0);
        let space = self.twb(" ", size, bold);
        let mut lines = vec![];
        for para in text.split('\n') {
            let mut line = String::new();
            let mut lw = 0.0;
            for word in para.split(' ') {
                let ww = self.twb(word, size, bold);
                if !line.is_empty() && lw + space + ww > max {
                    lines.push(std::mem::take(&mut line));
                    lw = 0.0;
                }
                if ww > max {
                    // A word longer than a line breaks between characters.
                    for c in word.chars() {
                        let mut buf = [0; 4];
                        let cw = self.twb(c.encode_utf8(&mut buf), size, bold);
                        if !line.is_empty() && lw + cw > max {
                            lines.push(std::mem::take(&mut line));
                            lw = 0.0;
                        }
                        line.push(c);
                        lw += cw;
                    }
                    continue;
                }
                if !line.is_empty() {
                    line.push(' ');
                    lw += space;
                }
                line.push_str(word);
                lw += ww;
            }
            lines.push(line);
        }
        while lines.len() > 1 && lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        lines
    }
    fn finish(self) -> Option<Surface> {
        self.s.validate().ok()?;
        Some(self.s)
    }
}

// ---------------------------------------------------------------- native: sidebar

pub fn native_chats(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    app.scale = (f32::from(size[0]) / (f32::from(app.sidebar_cols) * 8.0)).max(0.5);
    app.sidebar_px = size;
    let mut p = Paint::new(size, app.scale, pal().surface);
    let (w, h) = (p.w(), p.h());
    p.pane(pal().sidebar, true, true);
    p.cursor(0.0, 0.0, w, h, Cursor::Default);
    p.cursor(w - 44.0, 0.0, 44.0, 38.0, Cursor::Pointer);
    p.cursor(10.0, 44.0, w - 20.0, 30.0, Cursor::Text);
    // Resize handle on the right edge.
    let grip = if app.dragging { pal().accent } else { pal().grip };
    p.fill(w - 5.0, h / 2.0 - 22.0, 3.0, 44.0, grip, 1.5);

    // Brand row.
    p.mono(16.0, 12.0, 60.0, 18.0, "STAR", pal().high, 12.0, true);
    p.mono(16.0 + 4.0 * 12.0 * CHAR, 12.0, 20.0, 18.0, "/", pal().accent, 12.0, true);
    p.mono(16.0 + 5.0 * 12.0 * CHAR, 12.0, 90.0, 18.0, "MESSAGES", pal().high, 12.0, true);
    let unread = app.total_unread();
    if unread > 0 {
        p.right(w - 150.0, 12.0, 104.0, 18.0, &format!("{unread} unread"), pal().dim, 11.0, false);
    }
    p.circle(w - 40.0, 7.0, 28.0, pal().accent);
    p.centered(w - 40.0, 10.0, 28.0, 22.0, "+", pal().on_accent, 16.0, true);

    // Search.
    let search_on = app.searching && app.focused == "chats";
    p.fill(10.0, 44.0, w - 20.0, 30.0, pal().surface, 8.0);
    if search_on {
        p.border(10.0, 44.0, w - 20.0, 30.0, pal().accent, 8.0);
    }
    p.border(21.0, 53.0, 10.0, 10.0, pal().dim, 5.0);
    p.fill(30.0, 62.0, 4.0, 2.0, pal().dim, 1.0);
    let label = if app.query.is_empty() && !search_on {
        "Search".to_string()
    } else {
        app.query.clone()
    };
    let color = if app.query.is_empty() && !search_on { pal().dim } else { pal().ink };
    let shown = p.fit(&label, w - 96.0, 13.0);
    p.text(42.0, 49.0, w - 90.0, 20.0, &shown, color, 13.0, false);
    if search_on {
        let cx = 42.0 + p.tw(&shown, 13.0) + 1.0;
        p.fill(cx, 50.0, 2.0, 18.0, pal().accent, 0.0);
    }
    let chip = if search_on || !app.query.is_empty() { "esc" } else { "/" };
    let cw = p.tw(chip, 10.0) + 10.0;
    p.fill(w - 20.0 - cw - 6.0, 51.0, cw, 16.0, pal().line, 4.0);
    p.centered(w - 20.0 - cw - 6.0, 51.0, cw, 16.0, chip, pal().dim, 10.0, false);

    // Conversations.
    let rows = (((h - LIST_TOP) / ROW_H).floor().max(1.0)) as usize;
    app.list_rows = rows;
    if !app.connected && app.convos.is_empty() {
        for i in 0..rows.min(12) {
            let y = LIST_TOP + i as f32 * ROW_H;
            let a = [70.0, 55.0, 82.0, 48.0, 64.0, 76.0, 52.0, 60.0, 72.0, 44.0, 68.0, 58.0][i];
            p.circle(16.0, y + 8.0, 32.0, pal().surface);
            p.fill(58.0, y + 13.0, (w - 80.0) * a / 100.0 * 0.6, 8.0, pal().surface, 4.0);
            p.fill(58.0, y + 28.0, (w - 80.0) * a / 100.0, 8.0, pal().skeleton, 4.0);
        }
        return with_grip(p);
    }
    if app.visible.is_empty() {
        p.centered(0.0, LIST_TOP + 20.0, w, 20.0, "No matches", pal().dim, 12.0, false);
        return with_grip(p);
    }
    let selected = app.selected_index();
    let top = app.list_top.min(app.visible.len().saturating_sub(1));
    let shown: Vec<(usize, usize)> = app.visible.iter().copied().enumerate().skip(top).take(rows + 1).collect();
    for (row, ci) in shown {
        let c: &Convo = &app.convos[ci].clone();
        let y = LIST_TOP + (row - top) as f32 * ROW_H;
        let focused = app.focused == "chats";
        p.cursor(6.0, y, w - 12.0, ROW_H - 2.0, Cursor::Pointer);
        // On a selection in the accent colour (Messages' blue row) all the
        // row's ink turns to `sel_ink`.
        let sel = Some(row) == selected;
        let solid = sel && pal().selected == pal().accent;
        let ink = |normal: &'static str| if solid { pal().sel_ink } else { normal };
        if sel {
            p.fill(6.0, y, w - 12.0, ROW_H - 2.0, pal().selected, 8.0);
            if focused && !solid {
                p.fill(6.0, y + 10.0, 3.0, ROW_H - 22.0, pal().accent, 1.5);
            }
        }
        let photo = (!c.group).then(|| c.members.first().cloned()).flatten();
        if !photo.is_some_and(|h| face(&mut p, app, &h, 16.0, y + 7.0, 32.0, 0.0)) {
            p.circle(16.0, y + 7.0, 32.0, tone(c.tone));
            p.centered(16.0, y + 13.0, 32.0, 20.0, &c.initials, pal().on_accent, 11.0, true);
        }
        let unread = app.unread(c);
        let time = list_time(c.date);
        let time_w = p.tw(&time, 11.0) + 4.0;
        let name_w = w - 62.0 - 18.0 - time_w - 6.0;
        p.text(58.0, y + 6.0, name_w, 20.0, &p.fit(&c.title, name_w, 13.0), ink(pal().high), 13.0, unread > 0);
        p.right(w - 18.0 - time_w, y + 7.0, time_w, 18.0, &time, ink(if unread > 0 { pal().accent } else { pal().dim }), 11.0, false);
        let mut tail = 0.0;
        if unread > 0 {
            let label = if unread > 99 { "99+".to_string() } else { unread.to_string() };
            let bw = (p.tw(&label, 10.0) + 10.0).max(16.0);
            p.fill(w - 18.0 - bw, y + 26.0, bw, 16.0, ink(pal().accent), 8.0);
            p.centered(w - 18.0 - bw, y + 26.0, bw, 16.0, &label, if solid { pal().accent } else { pal().on_accent }, 10.0, true);
            tail += bw + 6.0;
        }
        if c.is_sms() {
            let label = if c.service == "RCS" { "RCS" } else { "SMS" };
            let tw = p.tw(label, 10.0) + 2.0;
            p.right(w - 18.0 - tail - tw, y + 26.0, tw, 16.0, label, ink(pal().green), 10.0, true);
            tail += tw + 6.0;
        }
        let preview_w = w - 58.0 - 18.0 - tail;
        p.text(58.0, y + 25.0, preview_w, 18.0, &p.fit(&c.preview, preview_w, 12.0), ink(pal().muted), 12.0, false);
    }
    with_grip(p)
}

/// How far the list's drag handle reaches into the list and into the pane
/// beside it, in logical pixels. `App::handle_zone` adds the gap between.
pub const GRIP_IN: f32 = 5.0;
pub const GRIP_OUT: f32 = 6.0;

/// The list's right edge drags; it goes last so it wins over the rows.
fn with_grip(mut p: Paint) -> Option<Surface> {
    let (w, h) = (p.w(), p.h());
    p.cursor(w - GRIP_IN, 0.0, GRIP_IN, h, Cursor::ColumnResize);
    p.finish()
}

// ---------------------------------------------------------------- native: thread

pub fn native_thread(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    app.hits.clear();
    app.bubbles.clear();
    app.texts.clear();
    app.link_hits.clear();
    app.tap_slots.clear();
    app.pick_slots.clear();
    app.picker_rect = [0.0; 4];
    let k = app.scale;
    let mut p = Paint::new(size, k, pal().surface);
    p.pane(pal().bg, !app.new_mode, false);
    let (w, h) = (p.w(), p.h());
    p.cursor(0.0, 0.0, w, h, Cursor::Default);
    // The list's drag handle reaches a little way into the thread.
    p.cursor(0.0, 0.0, GRIP_OUT, h, Cursor::ColumnResize);
    if !app.connected {
        connecting(&mut p, app, w, h);
        return p.finish();
    }
    if app.new_mode {
        new_message(&mut p, app, w, h);
        return p.finish();
    }
    let Some(convo) = app.open_convo().cloned() else {
        p.centered(0.0, h / 2.0 - 10.0, w, 20.0, "Select a conversation", pal().dim, 13.0, false);
        return p.finish();
    };


    // Messages, laid out top-down then anchored to the bottom.
    let pad = 22.0;
    let max_bubble = ((w - 2.0 * pad) * 0.66).max(120.0);
    let line_h = 18.0;
    let blocks = blocks(app);
    struct Placed {
        y: f32,
        h: f32,
        /// Each line of a bubble, as bytes of its text.
        lines: Vec<std::ops::Range<usize>>,
    }
    let mut placed = vec![];
    let mut y = 0.0;
    for b in &blocks {
        let (gap, height, lines) = match b {
            Block::Sep(..) => (14.0, 18.0, vec![]),
            Block::Event(_) => (10.0, 18.0, vec![]),
            Block::Name(..) => (8.0, 15.0, vec![]),
            Block::Bubble { text, mine, first, reactions, indent, .. } => {
                let avail = max_bubble - if *indent { 30.0 } else { 0.0 };
                let lines = p.wrap_ranges(text, avail - 24.0, 13.0, bubble_bold(*mine));
                let gap = if !reactions.is_empty() { 14.0 } else if *first { 6.0 } else { 2.0 };
                (gap, lines.len() as f32 * line_h + 12.0, lines)
            }
            Block::Attachment { image: true, size, .. } => (4.0, size.1, vec![]),
            Block::Attachment { .. } => (4.0, 40.0, vec![]),
            Block::Note(..) => (3.0, 15.0, vec![]),
        };
        y += gap;
        placed.push(Placed { y, h: height, lines });
        y += height;
    }
    let content = y + 10.0;
    let area_top = 50.0;
    let area = h - area_top;
    let step = 36.0;
    let max_scroll = ((content - area) / step).ceil().max(0.0) as u32;
    app.clamp_scroll(max_scroll);
    let offset = area_top + (area - content).max(0.0).min(area) - if content > area { content - area - app.scroll as f32 * step } else { 0.0 };
    let offset = if content > area { area_top + area - content + app.scroll as f32 * step } else { offset };
    let mut tapbar_at: Option<(f32, f32, f32, f32, bool)> = None;
    for (b, pl) in blocks.iter().zip(&placed) {
        let top = offset + pl.y;
        if top + pl.h < area_top - 24.0 || top > h {
            continue;
        }
        match b {
            Block::Sep(day, at) => {
                if top >= area_top {
                    // "Today 9:41 AM", the day in bold.
                    let (dw, aw) = (p.twb(day, 11.0, true), p.tw(at, 11.0));
                    let x = (w - dw - 4.0 - aw) / 2.0;
                    p.text(x, top, dw + 4.0, 18.0, day, pal().dim, 11.0, true);
                    p.text(x + dw + 4.0, top, aw + 4.0, 18.0, at, pal().dim, 11.0, false);
                }
            }
            Block::Event(t) => {
                if top >= area_top {
                    p.centered(0.0, top, w, 18.0, &p.fit(t, w - 40.0, 11.0), pal().dim, 11.0, false);
                }
            }
            Block::Name(name, t) => {
                if top >= area_top {
                    p.text(pad + 40.0, top, 200.0, 15.0, name, tone(*t), 11.0, false);
                }
            }
            Block::Bubble { guid, text, mine, sms, last, reactions, avatar, indent, faded, .. } => {
                let bold = bubble_bold(*mine);
                let text_w = pl.lines.iter().map(|l| p.twb(&text[l.clone()], 13.0, bold)).fold(0.0, f32::max);
                let bw = (text_w + 26.0).max(36.0);
                let bx = if *mine { w - pad - bw } else { pad + if *indent { 30.0 } else { 0.0 } };
                let bg = if *mine {
                    if *sms { pal().green } else { pal().accent }
                } else {
                    pal().surface
                };
                let bg = if *faded { mix(bg, pal().bg, 0.45) } else { bg.to_string() };
                let ink = if *mine { pal().on_accent } else { pal().ink };
                if top >= area_top - pl.h {
                    let y0 = top.max(area_top);
                    app.bubbles.push(crate::react::BubbleHit { guid: guid.clone(), rect: [bx, y0, bw, top + pl.h - y0] });
                    if app.tapbar.as_ref().is_some_and(|t| t.guid == *guid) {
                        tapbar_at = Some((bx, top, bw, pl.h, *mine));
                    }
                    p.fill(bx, top, bw, pl.h, &bg, 15.0);
                    if *last {
                        tail(&mut p, bx, bw, top, top + pl.h, &bg, *mine);
                    }
                    let hit = crate::select::TextHit {
                        guid: guid.clone(),
                        text: text.clone(),
                        lines: pl.lines.iter().enumerate().map(|(i, r)| ([bx + 12.0, top + 6.0 + i as f32 * line_h, bw - 18.0, line_h], r.clone())).collect(),
                        px: p.px(13.0),
                        k: p.k,
                        bold,
                        clip_top: area_top,
                    };
                    let selected = app.selection.as_ref().filter(|s| s.guid == *guid).map(|s| s.range()).filter(|r| !r.is_empty());
                    let links = crate::select::links(text);
                    for ([lx, ly, _, lh], r) in &hit.lines {
                        let (lx, ly, lh) = (*lx, *ly, *lh);
                        if ly < area_top {
                            continue;
                        }
                        let span = |a: usize, b: usize| {
                            let (a, b) = (a.clamp(r.start, r.end), b.clamp(r.start, r.end));
                            (a < b).then(|| (lx + hit.width(r.start..a), hit.width(a..b)))
                        };
                        if let Some((sx, sw)) = selected.as_ref().and_then(|s| span(s.start, s.end)) {
                            p.fill(sx, ly, sw, lh, &mix(ink, &bg, 0.55), 3.0);
                        }
                        p.text(lx, ly, bw - 18.0, lh, &text[r.clone()], ink, 13.0, bold);
                        p.cursor(lx, ly, hit.width(r.clone()), lh, Cursor::Text);
                        for (lr, url) in &links {
                            if let Some((ux, uw)) = span(lr.start, lr.end) {
                                p.fill(ux, ly + lh - 2.5, uw, 1.0, ink, 0.0);
                                p.cursor(ux, ly, uw, lh, Cursor::Pointer);
                                app.link_hits.push((guid.clone(), [ux, ly, uw, lh], url.clone()));
                            }
                        }
                    }
                    app.texts.push(hit);
                    if !reactions.is_empty() && top - 11.0 >= area_top {
                        reaction_pill(&mut p, reactions, bx, bw, top, *mine);
                    }
                    if let Some((initials, t, handle)) = avatar {
                        if !face(&mut p, app, handle, pad, top + pl.h - 22.0, 22.0, area_top) {
                            p.circle(pad, top + pl.h - 22.0, 22.0, tone(*t));
                            p.centered(pad, top + pl.h - 19.0, 22.0, 16.0, initials, pal().on_accent, 9.0, true);
                        }
                    }
                }
            }
            Block::Attachment { id, label, image, video, mine, indent, size } => {
                let aw = if *image { size.0 } else { (p.tw(label, 12.0) + 30.0).min(max_bubble) };
                let ah = pl.h;
                let ax = if *mine { w - pad - aw } else { pad + if *indent { 30.0 } else { 0.0 } };
                let mut label = label.clone();
                if *image && *id > 0 {
                    let y0 = top.max(area_top);
                    app.hits.push((*id, *video, [ax, y0, aw, top + ah - y0]));
                    p.cursor(ax, y0, aw, top + ah - y0, Cursor::Pointer);
                }
                let badge = |p: &mut Paint| {
                    if *video && top + ah / 2.0 - 22.0 >= area_top {
                        p.circle(ax + aw / 2.0 - 22.0, top + ah / 2.0 - 22.0, 44.0, pal().scrim);
                        p.centered(ax + aw / 2.0 - 20.0, top + ah / 2.0 - 12.0, 44.0, 24.0, "▶", pal().scrim_ink, 18.0, false);
                    }
                };
                if *image {
                    app.want_image(*id, *video);
                    let ready = match app.images.get(id) {
                        Some(Img::Ready(img)) => Some(img.clone()),
                        Some(Img::Failed(e)) => {
                            label = format!("{label} · {}", e.lines().last().unwrap_or("unavailable"));
                            None
                        }
                        _ => {
                            label = if *video { "Loading video…" } else { "Loading photo…" }.into();
                            None
                        }
                    };
                    if let Some(img) = ready {
                        if draw_photo(&mut p, app, *id, &img, ax, top, aw, ah, area_top) {
                            badge(&mut p);
                            continue;
                        }
                    }
                }
                let label = &label;
                if top >= area_top - ah + 20.0 {
                    p.fill(ax, top, aw, ah, pal().surface, 15.0);
                    if *image {
                        p.border(ax + aw / 2.0 - 11.0, top + 40.0, 22.0, 18.0, pal().muted, 4.0);
                        p.circle(ax + aw / 2.0 - 5.0, top + 45.0, 5.0, pal().muted);
                        p.centered(ax + 8.0, top + 72.0, aw - 16.0, 18.0, &p.fit(label, aw - 16.0, 11.0), pal().muted, 11.0, false);
                    } else {
                        p.text(ax + 14.0, top + 11.0, aw - 20.0, 18.0, &p.fit(label, aw - 24.0, 12.0), pal().muted, 12.0, false);
                    }
                }
            }
            Block::Note(text, right, color) => {
                if top >= area_top {
                    if *right {
                        p.right(pad, top, w - 2.0 * pad - 4.0, 15.0, text, color, 11.0, false);
                    } else {
                        p.text(pad + 4.0, top, w - 2.0 * pad, 15.0, text, color, 11.0, false);
                    }
                }
            }
        }
    }
    if app.thread_loading && app.thread.is_empty() {
        p.centered(0.0, h / 2.0, w, 20.0, "Loading…", pal().dim, 12.0, false);
    }
    if app.scroll > 0 {
        let label = "↓ newest  End";
        let bw = p.tw(label, 11.0) + 20.0;
        p.fill(w / 2.0 - bw / 2.0, h - 30.0, bw, 22.0, pal().selected, 11.0);
        p.centered(w / 2.0 - bw / 2.0, h - 28.0, bw, 18.0, label, pal().ink, 11.0, false);
    }
    thread_header(&mut p, app, &convo, w);
    if let Some(at) = tapbar_at {
        draw_tapbar(&mut p, app, at, w, h);
    }
    if app.picker.is_some() {
        draw_picker(&mut p, app, w, h);
    }
    p.finish()
}

/// The tail on the last bubble of a run: a horn at the bottom corner facing
/// the sender, cut from a square by a rounded block of the pane's colour.
fn tail(p: &mut Paint, bx: f32, bw: f32, top: f32, bottom: f32, color: &str, mine: bool) {
    let mask_top = (bottom - 34.0).max(top);
    if mine {
        let r = bx + bw;
        p.fill(r - 16.0, bottom - 18.0, 23.0, 18.0, color, 3.0);
        p.fill(r + 0.5, mask_top, 20.0, bottom - 1.5 - mask_top, pal().bg, 10.0);
    } else {
        p.fill(bx - 7.0, bottom - 18.0, 23.0, 18.0, color, 3.0);
        p.fill(bx - 20.5, mask_top, 20.0, bottom - 1.5 - mask_top, pal().bg, 10.0);
    }
}

/// The conversation header, painted last on an opaque band so bubbles
/// Reactions sit on the bubble's top corner, blue when one is mine.
fn reaction_pill(p: &mut Paint, reactions: &[(String, bool)], bx: f32, bw: f32, top: f32, mine: bool) {
    let shown: Vec<&str> = reactions.iter().rev().take(3).map(|(e, _)| e.as_str()).collect();
    let label = shown.join("");
    let rw = (shown.len() as f32 * 17.0 + 12.0).max(28.0);
    let rx = if mine { bx - 12.0 } else { bx + bw - rw + 12.0 };
    let tint = if reactions.iter().any(|(_, m)| *m) { pal().accent } else { pal().surface };
    p.fill(rx - 2.0, top - 15.0, rw + 4.0, 28.0, pal().bg, 14.0);
    p.fill(rx, top - 13.0, rw, 24.0, tint, 12.0);
    p.centered(rx, top - 11.0, rw, 20.0, &label, pal().ink, 13.0, false);
}

/// The tapback bar over (or, near the top, under) a bubble, and the menu a
/// right-click adds.
fn draw_tapbar(p: &mut Paint, app: &mut App, (bx, top, bw, bh, mine): (f32, f32, f32, f32, bool), w: f32, h: f32) {
    let Some(bar) = app.tapbar.clone() else {
        return;
    };
    let current = app.my_reaction(&bar.guid);
    let slots = crate::react::bar();
    let (cell, pad, th) = (36.0, 6.0, 44.0);
    let tw = slots.len() as f32 * cell + 2.0 * pad;
    let tx = if mine { bx + bw - tw } else { bx }.clamp(8.0, (w - tw - 8.0).max(8.0));
    let above = top - th - 8.0;
    let ty = if above >= 58.0 { above } else { (top + bh + 8.0).min(h - th - 4.0) };
    p.fill(tx - 2.0, ty - 2.0, tw + 4.0, th + 4.0, pal().bg, th / 2.0 + 2.0);
    p.fill(tx, ty, tw, th, pal().raised, th / 2.0);
    p.border(tx, ty, tw, th, pal().line, th / 2.0);
    for (i, slot) in slots.into_iter().enumerate() {
        let sx = tx + pad + i as f32 * cell;
        let chosen = matches!(&slot, crate::react::Slot::React(r) if Some(r) == current.as_ref());
        if chosen {
            p.circle(sx + 2.0, ty + 6.0, cell - 4.0, pal().accent);
        }
        let (label, size) = match &slot {
            crate::react::Slot::React(r) => (r.shown().to_string(), 17.0),
            crate::react::Slot::More => ("+".to_string(), 17.0),
            crate::react::Slot::Copy => (String::new(), 0.0),
        };
        p.centered(sx, ty + 10.0, cell, 24.0, &label, if chosen { pal().high } else { pal().ink }, size, false);
        p.cursor(sx, ty, cell, th, Cursor::Pointer);
        app.tap_slots.push((slot, [sx, ty, cell, th]));
    }
    // A custom emoji reaction of mine shows on the "+".
    if let Some(crate::model::React::Emoji(e)) = &current {
        let sx = tx + pad + 6.0 * cell;
        p.fill(sx + 2.0, ty + 6.0, cell - 4.0, cell - 4.0, pal().bg, (cell - 4.0) / 2.0);
        p.circle(sx + 2.0, ty + 6.0, cell - 4.0, pal().accent);
        p.centered(sx, ty + 10.0, cell, 24.0, e, pal().high, 17.0, false);
    }
    if bar.menu {
        let items = [(crate::react::Slot::Copy, "Copy")];
        let (mw, row) = (170.0, 30.0);
        let mh = items.len() as f32 * row + 8.0;
        let mx = if mine { bx + bw - mw } else { bx }.clamp(8.0, (w - mw - 8.0).max(8.0));
        let below = top + bh + 8.0;
        let my = if ty > top { ty + th + 8.0 } else if below + mh <= h - 4.0 { below } else { (top - mh - 8.0).max(58.0) };
        p.fill(mx, my, mw, mh, pal().raised, 10.0);
        p.border(mx, my, mw, mh, pal().line, 10.0);
        for (i, (slot, label)) in items.into_iter().enumerate() {
            let ry = my + 4.0 + i as f32 * row;
            p.text(mx + 14.0, ry + 6.0, mw - 28.0, 18.0, label, pal().ink, 13.0, false);
            p.cursor(mx, ry, mw, row, Cursor::Pointer);
            app.tap_slots.push((slot, [mx, ry, mw, row]));
        }
    }
}

/// The emoji picker: search, group tabs and a scrolling grid. It sits over
/// the thread's lower right, above the composer's smiley.
fn draw_picker(p: &mut Paint, app: &mut App, w: f32, h: f32) {
    use crate::react::{listed, Pick, Target, GROUPS};
    let Some(picker) = app.picker.clone() else {
        return;
    };
    let pw = 372.0_f32.min(w - 16.0);
    let ph = 360.0_f32.min(h - 64.0);
    if pw < 200.0 || ph < 160.0 {
        return;
    }
    let (px, py) = (w - pw - 16.0, h - ph - 8.0);
    app.picker_rect = [px, py, pw, ph];
    p.cursor(px, py, pw, ph, Cursor::Default);
    p.fill(px - 2.0, py - 2.0, pw + 4.0, ph + 4.0, pal().bg, 16.0);
    p.fill(px, py, pw, ph, pal().popover, 14.0);
    p.border(px, py, pw, ph, pal().line, 14.0);

    // Search.
    let (sx, sy, sw, sh) = (px + 12.0, py + 12.0, pw - 24.0, 30.0);
    p.fill(sx, sy, sw, sh, pal().surface, 15.0);
    p.circle(sx + 12.0, sy + 9.0, 10.0, pal().dim);
    p.circle(sx + 14.0, sy + 11.0, 6.0, pal().surface);
    let title = match &picker.target {
        Target::Composer => "Search emoji",
        Target::React(_) => "React with any emoji",
    };
    if picker.query.is_empty() {
        p.text(sx + 36.0, sy + 6.0, sw - 44.0, 18.0, title, pal().dim, 12.0, false);
        p.fill(sx + 31.0, sy + 7.0, 2.0, 16.0, pal().accent, 1.0);
    } else {
        p.text(sx + 32.0, sy + 6.0, sw - 40.0, 18.0, &picker.query, pal().ink, 12.0, false);
        let cx = sx + 32.0 + p.tw(&picker.query, 12.0) + 1.0;
        p.fill(cx.min(sx + sw - 8.0), sy + 7.0, 2.0, 16.0, pal().accent, 1.0);
    }

    // Group tabs.
    let ty = sy + sh + 8.0;
    let tab = (pw - 24.0) / GROUPS.len() as f32;
    for (i, (_, icon, _)) in GROUPS.iter().enumerate() {
        let tx = px + 12.0 + i as f32 * tab;
        if picker.query.is_empty() && i == picker.group {
            p.fill(tx + 2.0, ty, tab - 4.0, 30.0, pal().selected, 8.0);
        }
        p.centered(tx, ty + 5.0, tab, 22.0, icon, pal().ink, 15.0, false);
        p.cursor(tx, ty, tab, 30.0, Cursor::Pointer);
        app.pick_slots.push((Pick::Group(i), [tx, ty, tab, 30.0]));
    }

    // Grid.
    let list = listed(&picker);
    let label = if picker.query.is_empty() {
        GROUPS[picker.group].2.to_string()
    } else if list.is_empty() {
        "No emoji found".to_string()
    } else {
        format!("{} found", list.len())
    };
    let ly = ty + 38.0;
    p.text(px + 14.0, ly, pw - 28.0, 16.0, &label, pal().dim, 11.0, false);
    let gy = ly + 20.0;
    let cell = 38.0;
    let cols = ((pw - 16.0) / cell).floor().max(1.0) as usize;
    let gx = px + (pw - cols as f32 * cell) / 2.0;
    let visible = ((py + ph - 8.0 - gy) / cell).floor().max(1.0) as usize;
    let rows = list.len().div_ceil(cols);
    let scroll = picker.scroll.min(rows.saturating_sub(visible));
    app.picker_rows = (rows, visible);
    for (n, e) in list.iter().enumerate().skip(scroll * cols).take(visible * cols) {
        let i = n - scroll * cols;
        let (cx, cy) = (gx + (i % cols) as f32 * cell, gy + (i / cols) as f32 * cell);
        p.centered(cx, cy + 7.0, cell, 26.0, e.as_str(), pal().ink, 20.0, false);
        p.cursor(cx, cy, cell, cell, Cursor::Pointer);
        app.pick_slots.push((Pick::Emoji(e.as_str()), [cx, cy, cell, cell]));
    }
    if rows > visible {
        let track = py + ph - 8.0 - gy;
        let thumb = (track * visible as f32 / rows as f32).max(16.0);
        let at = gy + (track - thumb) * scroll as f32 / (rows - visible) as f32;
        p.fill(px + pw - 7.0, at, 3.0, thumb, pal().line, 1.5);
    }
}

/// The composer's smiley button, inside the field's right end, in logical
/// coordinates of a composer `w` wide.
pub fn smiley_box(w: f32) -> [f32; 4] {
    let (pad, button) = (22.0, 34.0);
    let fw = (w - 2.0 * pad - button - 10.0).max(60.0);
    [pad + fw - 36.0, 0.0, 34.0, 200.0]
}

/// scrolled up behind it never show over it.
fn thread_header(p: &mut Paint, app: &mut App, convo: &model::Convo, w: f32) {
    // Rounded at the top with the pane, square where it meets the thread.
    let r = if app.new_mode { 0.0 } else { PANE_RADIUS };
    p.fill(0.0, 0.0, w, 49.0, pal().bg, r);
    p.fill(0.0, r, w, 49.0 - r, pal().bg, 0.0);
    let mut x = 18.0;
    if convo.group && !convo.members.is_empty() {
        for (i, m) in convo.members.iter().take(3).enumerate() {
            let name = app.contacts.display(m);
            let t = model::tone_for(&format!("h:{}", model::handle_key(m)));
            p.circle(x - 2.0, 12.0, 26.0, pal().bg);
            if !face(p, app, m, x, 14.0, 22.0, 0.0) {
                p.circle(x, 14.0, 22.0, tone(t));
                p.centered(x, 17.0, 22.0, 16.0, &model::initials(&name), pal().on_accent, 9.0, true);
            }
            x += if i + 1 < convo.members.len().min(3) { 16.0 } else { 30.0 };
        }
    } else {
        let photo = convo.members.first().is_some_and(|m| face(p, app, m, x, 10.0, 30.0, 0.0));
        if !photo {
            p.circle(x, 10.0, 30.0, tone(convo.tone));
            p.centered(x, 15.0, 30.0, 20.0, &convo.initials, pal().on_accent, 11.0, true);
        }
        x += 40.0;
    }
    let name_w = p.twb(&convo.title, 14.0, true).min(w * 0.45);
    p.text(x, 14.0, name_w + 4.0, 22.0, &p.fit(&convo.title, w * 0.45, 14.0), pal().high, 14.0, true);
    let sub_x = x + name_w + 14.0;
    p.text(sub_x, 16.0, (w - sub_x - 16.0).max(0.0), 18.0, &p.fit(&convo.subtitle, w - sub_x - 16.0, 12.0), pal().dim, 12.0, false);
    p.fill(0.0, 49.0, w, 1.0, pal().surface, 0.0);
}

// ---------------------------------------------------------------- native: viewer

/// The expanded photo or video. The picture itself is a scene image placed
/// over `app.viewer_box` by the controller; this draws everything around it.
pub fn native_viewer(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    let k = app.scale;
    let mut p = Paint::new(size, k, pal().on_accent);
    let (w, h) = (p.w(), p.h());
    let Some(v) = &app.viewer else {
        return p.finish();
    };
    let shot = v.current().clone();
    let (index, count) = (v.index, v.items.len());
    p.cursor(0.0, 0.0, w, h, Cursor::Default);

    // Header: who sent it and when, position, close.
    let who = if shot.from.is_empty() { "You".to_string() } else { app.contacts.display(&shot.from) };
    let (day, at) = sep_label(shot.date);
    p.text(20.0, 15.0, w * 0.4, 20.0, &p.fit(&who, w * 0.4, 14.0), pal().high, 14.0, true);
    let sub_x = 20.0 + p.twb(&p.fit(&who, w * 0.4, 14.0), 14.0, true) + 14.0;
    let kind = if shot.video { "Video" } else { "Photo" };
    p.text(sub_x, 17.0, (w * 0.5).max(0.0), 18.0, &format!("{day} {at} · {kind}"), pal().dim, 12.0, false);
    if count > 1 {
        let label = format!("{} / {count}", index + 1);
        p.centered(w / 2.0 - 60.0, 17.0, 120.0, 18.0, &label, pal().muted, 12.0, false);
    }
    p.circle(w - 46.0, 10.0, 30.0, pal().surface);
    p.centered(w - 46.0, 15.0, 30.0, 20.0, "✕", pal().ink, 13.0, false);
    p.fill(0.0, 49.0, w, 1.0, pal().surface, 0.0);

    // Picture area, with arrows to browse either side.
    let side = 56.0;
    let (bx, by) = (side, 62.0);
    let (bw, bh) = ((w - 2.0 * side).max(40.0), (h - by - 46.0).max(40.0));
    app.viewer_box = [bx * k, by * k, bw * k, bh * k];
    // Where a click does something, as viewer_pointer decides it.
    p.cursor(w - 60.0, 0.0, 60.0, 50.0, Cursor::Pointer);
    if index > 0 {
        p.cursor(0.0, by, bx, h - by, Cursor::Pointer);
    }
    if index + 1 < count {
        p.cursor(bx + bw, by, w - bx - bw, h - by, Cursor::Pointer);
    }
    if shot.video {
        p.cursor(bx, by, bw, bh, Cursor::Pointer);
    }
    p.cursor(bx, by + bh, bw, h - by - bh, Cursor::Pointer);
    let mid = by + bh / 2.0 - 18.0;
    if index > 0 {
        p.circle(10.0, mid, 36.0, pal().surface);
        p.centered(10.0, mid + 7.0, 36.0, 22.0, "‹", pal().ink, 20.0, true);
    }
    if index + 1 < count {
        p.circle(w - 46.0, mid, 36.0, pal().surface);
        p.centered(w - 46.0, mid + 7.0, 36.0, 22.0, "›", pal().ink, 20.0, true);
    }
    match app.full.get(&shot.id) {
        Some(FullImg::Ready(_)) => {}
        Some(FullImg::Failed(e)) => {
            p.centered(bx, by + bh / 2.0 - 20.0, bw, 20.0, &p.fit(&shot.name, bw, 13.0), pal().muted, 13.0, false);
            let e = e.lines().last().unwrap_or("unavailable");
            p.centered(bx, by + bh / 2.0 + 4.0, bw, 18.0, &p.fit(e, bw, 12.0), pal().red, 12.0, false);
        }
        _ => p.centered(bx, by + bh / 2.0 - 10.0, bw, 20.0, if shot.video { "Loading video frame…" } else { "Loading photo…" }, pal().dim, 13.0, false),
    }

    // Caption.
    let playing = app.video.as_ref().filter(|v| v.id == shot.id).map(|v| &v.host);
    let caption = if let Some(h) = playing {
        let state = if h.finished {
            "finished · space to play again"
        } else if h.buffering {
            "loading…"
        } else if h.paused {
            "paused · space to play"
        } else {
            "playing · space to pause"
        };
        let at = h.position.max(0.0) as u64;
        format!("{} · {}:{:02} · {state}", shot.name, at / 60, at % 60)
    } else if shot.video && app.can_video {
        format!("{} · click the picture or press space to play", shot.name)
    } else if shot.video {
        format!("{} · click the picture or press space to play in mpv", shot.name)
    } else {
        shot.name.clone()
    };
    p.centered(bx, h - 36.0, bw, 18.0, &p.fit(&caption, bw, 12.0), pal().dim, 12.0, false);
    p.finish()
}

fn connecting(p: &mut Paint, app: &App, w: f32, h: f32) {
    let cw = 420.0_f32.min(w - 40.0);
    let x = (w - cw) / 2.0;
    let y = (h / 2.0 - 120.0).max(20.0);
    let title = "Connecting to your Mac";
    p.text(x, y, cw, 22.0, title, pal().high, 16.0, true);
    let host = if app.demo { "demo data".to_string() } else { format!("ssh {}", app.host) };
    p.mono(x + p.tw(title, 16.0) + 12.0, y + 3.0, 160.0, 18.0, &host, pal().dim, 12.0, false);
    let list_y = y + 36.0;
    p.fill(x, list_y, cw, 12.0 + 32.0 * STEPS.len() as f32, pal().sidebar, 10.0);
    for (i, (name, step)) in STEPS.iter().zip(&app.steps).enumerate() {
        let ry = list_y + 6.0 + i as f32 * 32.0;
        let dot = if step.done { pal().green } else if step.active { pal().accent } else { pal().line };
        p.circle(x + 14.0, ry + 12.0, 8.0, dot);
        p.text(x + 32.0, ry + 6.0, 200.0, 20.0, name, if step.done || step.active { pal().ink } else { pal().dim }, 13.0, false);
        p.right(x + cw - 200.0, ry + 7.0, 186.0, 18.0, &step.detail, pal().dim, 11.0, false);
    }
    let done = app.steps.iter().filter(|s| s.done).count() as f32;
    let active = app.steps.iter().any(|s| s.active) as u8 as f32 * 0.5;
    let bar_y = list_y + 12.0 + 32.0 * STEPS.len() as f32 + 14.0;
    p.fill(x, bar_y, cw, 4.0, pal().surface, 2.0);
    p.fill(x, bar_y, cw * ((done + active) / STEPS.len() as f32).min(1.0), 4.0, pal().accent, 2.0);
    let mut ny = bar_y + 18.0;
    if let Some(problem) = &app.problem {
        for line in p.wrap(problem, cw, 12.0, false).iter().take(3) {
            p.text(x, ny, cw, 18.0, line, pal().red, 12.0, false);
            ny += 18.0;
        }
        ny += 4.0;
    }
    for line in p.wrap("Read-only access to ~/Library/Messages/chat.db. Messages are sent through the Messages app on the Mac.", cw, 12.0, false) {
        p.text(x, ny, cw, 18.0, &line, pal().dim, 12.0, false);
        ny += 18.0;
    }
}

fn new_message(p: &mut Paint, app: &mut App, w: f32, h: f32) {
    let suggestions = app.suggestions();
    let mut y = 10.0;
    if let Some((name, handle)) = &app.recipient {
        p.text(20.0, y, w - 40.0, 20.0, &format!("To {name} · {}", model::pretty_handle(handle)), pal().high, 13.0, true);
        p.text(20.0, y + 22.0, w - 40.0, 18.0, "Write your message below and press Enter to send.", pal().dim, 12.0, false);
        let pending = blocks(app);
        if !pending.is_empty() {
            p.right(20.0, h - 30.0, w - 40.0, 18.0, "Sending…", pal().dim, 11.0, false);
        }
        return;
    }
    if !suggestions.is_empty() {
        p.mono(20.0, y, 120.0, 16.0, "CONTACTS", pal().dim, 11.0, true);
        y += 24.0;
        for (i, (name, handle)) in suggestions.iter().enumerate() {
            if i == app.sugg_sel {
                p.fill(10.0, y, w - 20.0, 40.0, pal().surface, 8.0);
            }
            let t = model::tone_for(&format!("h:{}", model::handle_key(handle)));
            if !face(p, app, handle, 20.0, y + 6.0, 28.0, 0.0) {
                p.circle(20.0, y + 6.0, 28.0, tone(t));
                p.centered(20.0, y + 10.0, 28.0, 20.0, &model::initials(name), pal().on_accent, 10.0, true);
            }
            p.text(60.0, y + 10.0, 200.0, 20.0, &p.fit(name, 200.0, 13.0), pal().high, 13.0, false);
            p.text(270.0, y + 11.0, w - 290.0, 18.0, &model::pretty_handle(handle), pal().muted, 12.0, false);
            y += 42.0;
        }
    }
    let hint = if app.to_field.trim().is_empty() {
        "Type a name, phone number or email, then press Enter"
    } else if suggestions.is_empty() {
        "No contact matches. Press Enter to use it as a number or email"
    } else {
        "↑ ↓ to choose, Enter to pick, Esc to cancel"
    };
    p.centered(0.0, (h / 2.0).max(y + 20.0), w, 18.0, hint, pal().dim, 12.0, false);
}

pub fn native_footer(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    let k = (f32::from(size[1]) / 24.0).max(0.5);
    let mut p = Paint::new(size, k, pal().surface);
    let (w, h) = (p.w(), p.h());
    // One line, centred like the renderer badge seated at its right end.
    let ty = (h - 16.0) / 2.0;
    let left = 20.0;
    let right = w - 20.0 - FOOTER_BADGE / k;
    let (dot, status) = status(app);
    let sw = p.tw(&status, 11.0) + 4.0;
    let sx = (right - sw).max(left);
    p.circle(sx - 12.0, h / 2.0 - 3.0, 6.0, dot);
    p.right(sx, ty, right - sx, 16.0, &status, pal().dim, 11.0, false);
    let room = sx - 24.0 - left;
    if !app.status.is_empty() {
        // A note replaces the key hints until it fades.
        let failed = ["fail", "not sent", "not allowed", "could not", "are off", "cannot"]
            .iter()
            .any(|w| app.status.to_lowercase().contains(w));
        p.circle(left, h / 2.0 - 3.0, 6.0, if failed { pal().red } else { pal().accent });
        p.text(left + 14.0, ty, room - 14.0, 16.0, &p.fit(&app.status, room - 14.0, 11.0), pal().ink, 11.0, false);
    } else {
        let mut x = left;
        for (key, label) in hints(app) {
            let need = p.tw(key, 11.0) + 6.0 + p.tw(label, 11.0);
            if x + need > left + room {
                break;
            }
            p.text(x, ty, 80.0, 16.0, key, pal().ink, 11.0, false);
            x += p.tw(key, 11.0) + 6.0;
            p.text(x, ty, 160.0, 16.0, label, pal().dim, 11.0, false);
            x += p.tw(label, 11.0) + 16.0;
        }
    }
    p.finish()
}

/// Physical pixels kept free at the footer's right end for STAR/CORE's
/// GPU/CPU badge (44 wide, 8 from the edge) and a gap before it.
const FOOTER_BADGE: f32 = 60.0;

// ---------------------------------------------------------------- composer

fn composer_state(app: &App) -> (bool, bool, &'static str) {
    let enabled = app.connected && (app.thread_key.is_some() || app.recipient.is_some());
    let service = app.open_convo().map(|c| c.service.as_str()).unwrap_or("iMessage");
    let placeholder = if !app.connected {
        "Connecting…"
    } else if !enabled {
        "Choose a conversation"
    } else {
        model::service_label(service)
    };
    (enabled, service == "SMS", placeholder)
}

/// A rounded message field in the bubbles' language, with a send button that
/// takes the conversation's colour (blue iMessage, green SMS).
pub fn native_composer(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    let k = app.scale;
    let mut p = Paint::new(size, k, pal().surface);
    p.pane(pal().bg, false, true);
    let (w, h) = (p.w(), p.h());
    app.composer_width = size[0];
    let focused = app.focused == "composer";
    let (enabled, sms, placeholder) = composer_state(app);
    p.fill(0.0, 0.0, w, 1.0, pal().surface, 0.0);

    let pad = 22.0;
    let button = 34.0;
    let (fx, fy) = (pad, 9.0);
    let (fw, fh) = ((w - 2.0 * pad - button - 10.0).max(60.0), (h - 18.0).max(20.0));
    let radius = 17.0_f32.min(fh / 2.0);
    p.fill(fx, fy, fw, fh, if focused || app.drop_hover { pal().field_focus } else { pal().field }, radius);
    p.border(fx, fy, fw, fh, if focused || app.drop_hover { pal().accent } else { pal().line }, radius);

    // Files to send, as chips across the top of the field.
    app.chip_hits.clear();
    let chips = if app.attachments.is_empty() { 0.0 } else { 30.0 };
    if chips > 0.0 {
        let (cy, ch) = (fy + 7.0, 24.0);
        let mut x = fx + 10.0;
        let end = fx + fw - 12.0;
        let labels = chip_labels(app);
        for (i, label) in labels.iter().enumerate() {
            let tw = p.tw(label, 12.0);
            let cw = tw + 34.0;
            if x + cw > end {
                let more = format!("+{} more", labels.len() - i);
                p.text(x, cy + 3.0, end - x, 18.0, &more, pal().dim, 12.0, false);
                break;
            }
            p.fill(x, cy, cw, ch, pal().selected, 12.0);
            p.text(x + 10.0, cy + 3.0, tw + 4.0, 18.0, label, pal().ink, 12.0, false);
            p.centered(x + cw - 22.0, cy + 2.0, 18.0, 20.0, "×", pal().dim, 14.0, true);
            p.cursor(x + cw - 24.0, cy, 24.0, ch, Cursor::Pointer);
            app.chip_hits.push([x + cw - 24.0, cy, 24.0, ch]);
            x += cw + 6.0;
        }
    }

    let inner = fw - 64.0;
    app.composer_fit = Some((inner * k, p.px(13.0)));
    let rows = app.composer_rows();
    let text = &app.composer.text;
    let (row, byte) = edit::caret(&rows, text, app.composer.cursor);
    let line_h = 18.0;
    let visible = rows.len().clamp(1, 6);
    let first = row.saturating_sub(visible - 1);
    let top = fy + chips + (fh - chips - visible as f32 * line_h) / 2.0;
    let tx = fx + 17.0;
    let placeholder = if app.drop_hover {
        "Drop to add to the message"
    } else if !app.attachments.is_empty() {
        "Add a message or send"
    } else {
        placeholder
    };
    if text.is_empty() {
        p.text(tx, top, inner, line_h, placeholder, pal().dim, 13.0, false);
        if focused {
            p.fill(tx - 1.0, top + 1.0, 2.0, line_h - 2.0, pal().accent, 1.0);
        }
    } else {
        for (i, &(a, b)) in rows.iter().enumerate().skip(first).take(visible) {
            let y = top + (i - first) as f32 * line_h;
            let node = p.text_node(tx, y, inner + 8.0, line_h, &text[a..b], pal().ink, 13.0, false, false);
            if focused && i == row {
                match node {
                    Some(node) => p.s.text_carets.push(TextCaret { node, byte, color: pal().accent.into() }),
                    None => p.fill(tx - 1.0, y + 1.0, 2.0, line_h - 2.0, pal().accent, 1.0),
                }
            }
        }
    }

    let ready = enabled && (!text.trim().is_empty() || !app.attachments.is_empty());
    p.cursor(0.0, fy + chips, w - 60.0, h - fy - chips, if enabled { Cursor::Text } else { Cursor::NotAllowed });
    // Emoji: the picker opens over the thread.
    let [ex, _, ew, _] = smiley_box(w);
    let open = app.picker.as_ref().is_some_and(|p| p.target == crate::react::Target::Composer);
    // Centered on one line; on several it stays by the last.
    let mid = fy + fh - (fh / 2.0).min(18.0);
    if open {
        p.circle(ex + 3.0, mid - 14.0, 28.0, pal().selected);
    }
    p.centered(ex, mid - 11.0, ew, 22.0, "🙂", pal().ink, 15.0, false);
    p.cursor(ex, 0.0, ew, h, Cursor::Pointer);
    p.cursor(w - 60.0, 0.0, 60.0, h, if ready { Cursor::Pointer } else { Cursor::Default });
    p.cursor(0.0, 0.0, GRIP_OUT, h, Cursor::ColumnResize);
    let bx = w - pad - button;
    let by = fy + fh / 2.0 - button / 2.0;
    let color = if !ready { pal().surface } else if sms { pal().green } else { pal().accent };
    p.circle(bx, by, button, color);
    p.centered(bx, by + 7.0, button, 20.0, "↑", if ready { pal().on_accent } else { pal().dim }, 16.0, true);
    p.finish()
}

/// "📎 name · size" for each file waiting to be sent.
fn chip_labels(app: &App) -> Vec<String> {
    app.attachments
        .iter()
        .map(|a| format!("📎 {} · {}", truncate(&a.name, 24), crate::attach::size(a.bytes)))
        .collect()
}

pub fn cell_composer(app: &mut App, buf: &mut Buffer) -> bool {
    clear(buf, pal().bg);
    let focused = app.focused == "composer";
    let (enabled, sms, placeholder) = composer_state(app);
    let mut c = Cells { buf };
    let (w, h) = (c.w(), c.h());
    app.composer_width = w;
    let inner = w.saturating_sub(12).max(4);
    app.composer_cols = usize::from(inner);
    app.composer_fit = None;
    let rows = app.composer_rows();
    let text = &app.composer.text;
    let (row, byte) = edit::caret(&rows, text, app.composer.cursor);
    let off = u16::from(!app.attachments.is_empty());
    let visible = usize::from(h.saturating_sub(2 + off)).clamp(1, rows.len().max(1));
    let first = row.saturating_sub(visible - 1);
    let fill = if focused || app.drop_hover { pal().selected } else { pal().surface };
    app.chip_hits.clear();
    if off == 1 {
        let mut x = 4u16;
        let labels = chip_labels(app);
        for (i, label) in labels.iter().enumerate() {
            let cw = width(label) as u16 + 4;
            if x + cw + 4 > w {
                c.put(x, 0, &format!("+{} more", labels.len() - i), pal().dim, None, false);
                break;
            }
            c.put(x, 0, &format!(" {label} "), pal().ink, Some(pal().surface), false);
            c.put(x + cw - 2, 0, "×", pal().red, Some(pal().surface), true);
            app.chip_hits.push([f32::from(x + cw - 2), 0.0, 2.0, 1.0]);
            x += cw + 1;
        }
    }
    let placeholder = if app.drop_hover {
        "Drop to add to the message"
    } else if off == 1 {
        "Add a message or send"
    } else {
        placeholder
    };
    for r in 0..visible.max(1) {
        let y = 1 + off + r as u16;
        c.put(2, y, "▐", fill, None, false);
        c.bg(3, y, inner + 2, fill);
        c.put(5 + inner, y, "▌", fill, None, false);
    }
    if text.is_empty() {
        c.put(4, 1 + off, placeholder, pal().dim, Some(fill), false);
        if focused {
            let first_char = placeholder.chars().next().unwrap_or(' ').to_string();
            c.put(4, 1 + off, &first_char, pal().on_accent, Some(pal().accent), false);
        }
    } else {
        for (i, &(a, b)) in rows.iter().enumerate().skip(first).take(visible) {
            let y = 1 + off + (i - first) as u16;
            c.put(4, y, &text[a..b], pal().ink, Some(fill), false);
            if focused && i == row {
                let col = width(&text[a..a + byte]) as u16;
                let under = text[a + byte..b].chars().next().filter(|ch| *ch != '\n').unwrap_or(' ');
                c.put(4 + col, y, &under.to_string(), pal().on_accent, Some(pal().accent), false);
            }
        }
    }
    let ready = enabled && (!text.trim().is_empty() || off == 1);
    let send = if !ready { pal().dim } else if sms { pal().green } else { pal().accent };
    c.put(w.saturating_sub(4), 1 + off, "⏎", send, None, true);
    true
}

fn hints(app: &App) -> Vec<(&'static str, &'static str)> {
    if let Some(v) = &app.viewer {
        let play = match (v.current().video, &app.video) {
            (true, Some(p)) if p.id == v.current().id && !p.host.paused && !p.host.finished => "pause",
            (true, _) => "play",
            _ => "open in mpv",
        };
        return vec![("← →", "browse"), ("space", play), ("esc", "close")];
    }
    match app.focused.as_str() {
        "composer" => vec![("⏎", "send"), ("alt+⏎", "new line"), ("esc", "list"), ("pgup", "scroll")],
        "to" => vec![("↑↓", "choose"), ("⏎", "pick"), ("esc", "cancel")],
        "thread" => vec![("↑↓", "scroll"), ("o", "open media"), ("⏎", "reply"), ("esc", "list")],
        _ => vec![("↑↓", "navigate"), ("⏎", "reply"), ("/", "search"), ("^n", "new"), ("F1", "help")],
    }
}

fn status(app: &App) -> (&'static str, String) {
    if let Some(problem) = &app.problem {
        if !app.connected {
            return (pal().red, format!("{} · {}", app.host, truncate(problem, 60)));
        }
        return (pal().yellow, format!("{} · reconnecting", app.host));
    }
    if !app.connected {
        return (pal().yellow, format!("{} · connecting", app.host));
    }
    let ago = app.last_sync.map(|t| t.elapsed().as_secs()).unwrap_or(0);
    let when = if ago < 5 { "synced just now".to_string() } else { format!("synced {ago}s ago") };
    (pal().green, format!("{} · {when}", app.host))
}

/// Linear mix of two #rrggbb colors.
fn mix(a: &str, b: &str, t: f32) -> String {
    let parse = |s: &str| {
        let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0);
        [(v >> 16) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32]
    };
    let (a, b) = (parse(a), parse(b));
    let c: Vec<u8> = (0..3).map(|i| (a[i] + (b[i] - a[i]) * t).round() as u8).collect();
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

// ---------------------------------------------------------------- cells

fn rgb(hex: &str) -> Color {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    Color::Rgb((v >> 16) as u8, ((v >> 8) & 255) as u8, (v & 255) as u8)
}
struct Cells<'a> {
    buf: &'a mut Buffer,
}
impl Cells<'_> {
    fn w(&self) -> u16 {
        self.buf.area.width
    }
    fn h(&self) -> u16 {
        self.buf.area.height
    }
    fn bg(&mut self, x: u16, y: u16, w: u16, color: &str) {
        if y >= self.h() {
            return;
        }
        let (ox, oy) = (self.buf.area.x, self.buf.area.y);
        for i in x..x.saturating_add(w).min(self.w()) {
            if let Some(cell) = self.buf.cell_mut((ox + i, oy + y)) {
                cell.set_symbol(" ");
                cell.set_bg(rgb(color));
            }
        }
    }
    /// Draw text keeping each cell's existing background unless one is given.
    fn put(&mut self, x: u16, y: u16, text: &str, fg: &str, bg: Option<&str>, bold: bool) -> u16 {
        if y >= self.h() || x >= self.w() {
            return x;
        }
        let (ox, oy) = (self.buf.area.x, self.buf.area.y);
        let mut cx = x;
        for c in text.chars() {
            let cw = c.width().unwrap_or(0) as u16;
            if cw == 0 {
                continue;
            }
            if cx + cw > self.w() {
                break;
            }
            if let Some(cell) = self.buf.cell_mut((ox + cx, oy + y)) {
                cell.set_char(c);
                cell.set_fg(rgb(fg));
                if let Some(bg) = bg {
                    cell.set_bg(rgb(bg));
                }
                let mut m = Modifier::empty();
                if bold {
                    m |= Modifier::BOLD;
                }
                cell.modifier = m;
            }
            if cw == 2 {
                if let Some(cell) = self.buf.cell_mut((ox + cx + 1, oy + y)) {
                    cell.set_symbol("");
                    if let Some(bg) = bg {
                        cell.set_bg(rgb(bg));
                    }
                }
            }
            cx += cw;
        }
        cx
    }
    fn right(&mut self, end: u16, y: u16, text: &str, fg: &str, bg: Option<&str>, bold: bool) -> u16 {
        let x = end.saturating_sub(width(text) as u16);
        self.put(x, y, text, fg, bg, bold);
        x
    }
    fn center(&mut self, y: u16, text: &str, fg: &str) {
        let x = self.w().saturating_sub(width(text) as u16) / 2;
        self.put(x, y, text, fg, None, false);
    }
}
fn clear(buf: &mut Buffer, color: &str) {
    let area = buf.area;
    let style = Style::default().bg(rgb(color)).fg(rgb(pal().ink));
    buf.set_style(area, style);
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_symbol(" ");
                cell.modifier = Modifier::empty();
            }
        }
    }
}

pub fn cell_chats(app: &mut App, buf: &mut Buffer) -> bool {
    clear(buf, pal().sidebar);
    let mut c = Cells { buf };
    let (w, h) = (c.w(), c.h());
    app.sidebar_px = [w, h];
    let x = c.put(1, 0, "STAR", pal().high, None, true);
    let x = c.put(x, 0, "/", pal().accent, None, true);
    c.put(x, 0, "MESSAGES", pal().high, None, true);
    let end = c.right(w.saturating_sub(1), 0, " + new", pal().accent, None, true);
    let unread = app.total_unread();
    if unread > 0 && w > 32 {
        c.right(end.saturating_sub(1), 0, &format!("{unread} unread"), pal().dim, None, false);
    }
    let search_on = app.searching && app.focused == "chats";
    c.bg(1, 1, w.saturating_sub(2), if search_on { pal().selected } else { pal().surface });
    let label = if app.query.is_empty() && !search_on { "⌕ Search".to_string() } else { format!("⌕ {}", app.query) };
    let after = c.put(2, 1, &truncate(&label, w.saturating_sub(10) as usize), if app.query.is_empty() && !search_on { pal().dim } else { pal().ink }, None, false);
    if search_on {
        c.put(after, 1, "▏", pal().accent, None, false);
    }
    c.right(w.saturating_sub(2), 1, if search_on || !app.query.is_empty() { " esc " } else { " / " }, pal().dim, Some(pal().line), false);

    let rows = (h.saturating_sub(3) / 2).max(1) as usize;
    app.list_rows = rows;
    if !app.connected && app.convos.is_empty() {
        for i in 0..rows.min(12) {
            let y = 3 + i as u16 * 2;
            let a = [70, 55, 82, 48, 64, 76, 52, 60, 72, 44, 68, 58][i] as u16;
            c.put(1, y, "●", pal().surface, None, false);
            c.put(3, y, &"▬".repeat(((w.saturating_sub(8)) * a / 200) as usize), pal().surface, None, false);
            c.put(3, y + 1, &"▬".repeat(((w.saturating_sub(8)) * a / 100) as usize), pal().skeleton, None, false);
        }
        return true;
    }
    if app.visible.is_empty() {
        c.center(4, "No matches", pal().dim);
        return true;
    }
    let selected = app.selected_index();
    let top = app.list_top.min(app.visible.len().saturating_sub(1));
    for (row, &ci) in app.visible.iter().enumerate().skip(top).take(rows) {
        let convo = &app.convos[ci];
        let y = 3 + (row - top) as u16 * 2;
        let is_sel = Some(row) == selected;
        if is_sel {
            c.bg(0, y, w, pal().selected);
            c.bg(0, y + 1, w, pal().selected);
            if app.focused == "chats" {
                c.put(0, y, "▌", pal().accent, None, false);
                c.put(0, y + 1, "▌", pal().accent, None, false);
            }
        }
        let unread = app.unread(convo);
        c.put(1, y, "●", tone(convo.tone), None, false);
        let time = list_time(convo.date);
        let time_x = c.right(w.saturating_sub(1), y, &time, if unread > 0 { pal().accent } else { pal().dim }, None, false);
        let name_max = time_x.saturating_sub(4) as usize;
        c.put(3, y, &truncate(&convo.title, name_max), pal().high, None, unread > 0 || is_sel);
        let mut end = w.saturating_sub(1);
        if unread > 0 {
            end = c.right(end, y + 1, &format!(" {} ", unread.min(99)), pal().on_accent, Some(pal().accent), true);
            end = end.saturating_sub(1);
        }
        if convo.is_sms() {
            end = c.right(end, y + 1, if convo.service == "RCS" { "rcs" } else { "sms" }, pal().green, None, false);
            end = end.saturating_sub(1);
        }
        c.put(3, y + 1, &truncate(&convo.preview, end.saturating_sub(4) as usize), pal().muted, None, false);
    }
    true
}

pub fn cell_thread(app: &mut App, buf: &mut Buffer) -> bool {
    app.hits.clear();
    clear(buf, pal().bg);
    let mut c = Cells { buf };
    let (w, h) = (c.w(), c.h());
    if !app.connected {
        let y0 = (h / 2).saturating_sub(5);
        let x0 = w.saturating_sub(44) / 2;
        let x = c.put(x0, y0, "Connecting to your Mac", pal().high, None, true);
        let host = if app.demo { "demo data".to_string() } else { format!("ssh {}", app.host) };
        c.put(x + 2, y0, &host, pal().dim, None, false);
        for (i, (name, step)) in STEPS.iter().zip(&app.steps).enumerate() {
            let y = y0 + 2 + i as u16;
            let (dot, color) = if step.done { ("●", pal().green) } else if step.active { ("◐", pal().accent) } else { ("○", pal().dim) };
            c.put(x0, y, dot, color, None, false);
            c.put(x0 + 2, y, name, if step.done || step.active { pal().ink } else { pal().dim }, None, false);
            c.right(x0 + 44, y, &step.detail, pal().dim, None, false);
        }
        if let Some(problem) = &app.problem {
            c.put(x0, y0 + 7, &truncate(problem, 60), pal().red, None, false);
        }
        return true;
    }
    if app.new_mode {
        let sugg = app.suggestions();
        if let Some((name, handle)) = &app.recipient {
            c.put(2, 1, &format!("To {name} · {}", model::pretty_handle(handle)), pal().high, None, true);
            c.put(2, 2, "Write your message below and press Enter to send.", pal().dim, None, false);
        } else {
            if !sugg.is_empty() {
                c.put(2, 1, "CONTACTS", pal().dim, None, true);
            }
            for (i, (name, handle)) in sugg.iter().enumerate() {
                let y = 2 + i as u16;
                if i == app.sugg_sel {
                    c.bg(1, y, w.saturating_sub(2), pal().surface);
                }
                let t = model::tone_for(&format!("h:{}", model::handle_key(handle)));
                c.put(2, y, "●", tone(t), None, false);
                c.put(4, y, &truncate(name, 24), pal().high, None, i == app.sugg_sel);
                c.put(30, y, &model::pretty_handle(handle), pal().muted, None, false);
            }
            let hint = if sugg.is_empty() {
                "Type a name, number or email · Enter to pick · Esc to cancel"
            } else {
                "↑↓ choose · Enter pick · Esc cancel"
            };
            c.center(h / 2 + 2, hint, pal().dim);
        }
        return true;
    }
    let Some(convo) = app.open_convo().cloned() else {
        c.center(h / 2, "Select a conversation", pal().dim);
        return true;
    };
    let x = c.put(1, 0, "●", tone(convo.tone), None, false);
    let x = c.put(x + 1, 0, &truncate(&convo.title, (w / 2) as usize), pal().high, None, true);
    c.put(x + 2, 0, &truncate(&convo.subtitle, w.saturating_sub(x + 4) as usize), pal().dim, None, false);
    c.put(0, 1, &"─".repeat(w as usize), pal().surface, None, false);

    let blocks = blocks(app);
    let max_bubble = ((u32::from(w.saturating_sub(4)) * 64 / 100) as u16).max(16);
    struct Placed {
        y: i32,
        lines: Vec<String>,
    }
    let mut placed = vec![];
    let mut y: i32 = 0;
    for b in &blocks {
        let (gap, lines) = match b {
            Block::Sep(..) => (1, vec![String::new()]),
            Block::Event(t) => (0, vec![t.clone()]),
            Block::Name(n, _) => (0, vec![n.clone()]),
            Block::Bubble { text, first, indent, .. } => {
                let avail = max_bubble.saturating_sub(if *indent { 3 } else { 0 });
                (i32::from(*first && y > 0) , wrap(text, avail.saturating_sub(4) as usize))
            }
            Block::Attachment { label, .. } => (0, vec![label.clone()]),
            Block::Note(t, ..) => (0, vec![t.clone()]),
        };
        y += gap;
        let hgt = lines.len() as i32;
        placed.push(Placed { y, lines });
        y += hgt;
    }
    let area_top = 2i32;
    let area = i32::from(h) - area_top;
    let step = 2i32;
    let content = y + 1;
    let max_scroll = ((content - area).max(0) + step - 1) / step;
    app.clamp_scroll(max_scroll as u32);
    let offset = if content > area { area_top + area - content + app.scroll as i32 * step } else { area_top + area - content };
    for (b, pl) in blocks.iter().zip(&placed) {
        for (i, line) in pl.lines.iter().enumerate() {
            let row = offset + pl.y + i as i32;
            if row < area_top || row >= i32::from(h) {
                continue;
            }
            let row = row as u16;
            match b {
                Block::Sep(day, at) => {
                    let label = format!(" {day} {at} ");
                    let lw = width(&label) as u16;
                    let side = w.saturating_sub(lw + 4) / 2;
                    c.put(2, row, &"─".repeat(side as usize), pal().surface, None, false);
                    c.put(2 + side, row, &label, pal().dim, None, false);
                    c.put(2 + side + lw, row, &"─".repeat(w.saturating_sub(4 + side + lw) as usize), pal().surface, None, false);
                }
                Block::Event(_) => c.center(row, &truncate(line, w.saturating_sub(4) as usize), pal().dim),
                Block::Name(_, t) => {
                    c.put(5, row, line, tone(*t), None, false);
                }
                Block::Bubble { mine, sms, reactions, avatar, indent, faded, .. } => {
                    let bw = pl.lines.iter().map(|l| width(l)).max().unwrap_or(0) as u16 + 2;
                    let bx = if *mine { w.saturating_sub(bw + 4) } else { 2 + if *indent { 3 } else { 0 } };
                    let bg = if *mine { if *sms { pal().green } else { pal().accent } } else { pal().surface };
                    let bg = if *faded { mix(bg, pal().bg, 0.45) } else { bg.to_string() };
                    let ink = if *mine { pal().on_accent } else { pal().ink };
                    c.put(bx, row, "▐", &bg, None, false);
                    c.bg(bx + 1, row, bw, &bg);
                    c.put(bx + 2, row, line, ink, None, false);
                    c.put(bx + 1 + bw, row, "▌", &bg, None, false);
                    if i == 0 && !reactions.is_empty() {
                        let label = reactions.iter().rev().take(3).map(|(e, _)| e.as_str()).collect::<String>();
                        if *mine {
                            c.right(bx.saturating_sub(1), row, &label, pal().pink, None, true);
                        } else {
                            c.put(bx + bw + 3, row, &label, pal().pink, None, true);
                        }
                    }
                    if i + 1 == pl.lines.len() {
                        if let Some((initials, t, _)) = avatar {
                            c.put(2, row, &truncate(initials, 2), tone(*t), None, true);
                        }
                    }
                }
                Block::Attachment { id, mine, indent, image, video, .. } => {
                    let icon = if *video { "▶" } else if *image { "▣" } else { "▤" };
                    let label = format!("{icon} {line}");
                    let label = truncate(&label, max_bubble as usize);
                    let lw = width(&label) as u16 + 2;
                    let ax = if *mine { w.saturating_sub(lw + 4) } else { 2 + if *indent { 3 } else { 0 } };
                    if *image && *id > 0 {
                        app.hits.push((*id, *video, [f32::from(ax), f32::from(row), f32::from(lw + 2), 1.0]));
                    }
                    c.put(ax, row, "▐", pal().surface, None, false);
                    c.bg(ax + 1, row, lw, pal().surface);
                    c.put(ax + 2, row, &label, pal().muted, None, false);
                    c.put(ax + 1 + lw, row, "▌", pal().surface, None, false);
                }
                Block::Note(_, right, color) => {
                    if *right {
                        c.right(w.saturating_sub(4), row, line, color, None, false);
                    } else {
                        c.put(4, row, line, color, None, false);
                    }
                }
            }
        }
    }
    if app.scroll > 0 {
        c.right(w.saturating_sub(2), h.saturating_sub(1), " ↓ newest · End ", pal().ink, Some(pal().selected), false);
    }
    true
}

pub fn cell_footer(app: &mut App, buf: &mut Buffer) -> bool {
    clear(buf, pal().bg);
    let mut c = Cells { buf };
    let w = c.w();
    let mut x = 0;
    for (key, label) in hints(app) {
        x = c.put(x, 0, &format!(" {key} "), pal().on_accent, Some(pal().accent), true);
        x = c.put(x, 0, &format!(" {label}  "), pal().ink, None, false);
    }
    let (dot, status) = status(app);
    let sx = c.right(w.saturating_sub(1), 0, &status, pal().dim, None, false);
    c.put(sx.saturating_sub(2), 0, "●", dot, None, false);
    if !app.status.is_empty() && sx > x + 4 {
        c.right(sx.saturating_sub(4), 0, &truncate(&app.status, (sx - x - 4) as usize), pal().ink, None, false);
    }
    true
}
