//! Both presentations of the design, in its three looks. Graphics draw with
//! CORE surface primitives in logical pixels scaled to the slot; cells draw
//! the same structure into the slot's buffer.
use starcore::terminal_graphics::text::ui_sans_width;
use crate::app::{App, FullImg, Img, Skin, SkinBudget};
use crate::glyph::Glyph;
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
    Dock,
}

impl Look {
    pub const ALL: [Look; 3] = [Look::Light, Look::Dark, Look::Kanagawa];
    pub fn name(self) -> &'static str {
        match self {
            Look::Light => "light",
            Look::Dark => "dark",
            Look::Kanagawa => "kanagawa",
            Look::Dock => "dock",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Look::Light => "Light",
            Look::Dark => "Dark",
            Look::Kanagawa => "Kanagawa",
            Look::Dock => "Dock",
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
            Look::Dock => &DOCK,
        }
    }
}

/// Colours by role.
pub struct Palette {
    /// The thread and composer panes.
    pub bg: &'static str,
    /// Around the window: the margin, the footer and the panes' corners.
    pub frame: &'static str,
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
    frame: "#dedee3",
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
    skeleton: "#ececf0",
    tones: ["#7c808a"; 12],
    bold_mine: false,
};
const DARK_LOOK: Palette = Palette {
    bg: "#1e1e1e",
    frame: "#0e0e0f",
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
    skeleton: "#2c2c2e",
    tones: GRAYS,
    bold_mine: false,
};
const KANAGAWA: Palette = Palette {
    bg: "#1a1a22",
    frame: "#1f1f28",
    sidebar: "#16161d",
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
    skeleton: "#23232e",
    tones: [
        "#d27e99", "#7e9cd8", "#98bb6c", "#e6c384", "#957fb8", "#7aa89f", "#ffa066", "#938aa9",
        "#7fb4ca", "#e46876", "#c0a36e", "#a3d4d5",
    ],
    bold_mine: true,
};

mod dock;
pub use dock::{DOCK_ROW, DOCK_TOP};

const DOCK: Palette = Palette {
    bg: "#16181a", frame: "#191c1e", sidebar: "#1e2124", surface: "#2c3034",
    selected: "#272634", line: "#373e44", ink: "#e6e9ed", dim: "#a0acb6",
    accent: "#c8afff", green: "#97e4d3", on_accent: "#16181a",
    field: "#141618", field_focus: "#141618", tones: KANAGAWA.tones,
    ..DARK_LOOK
};

// The panel look is launch-only, outside the standalone theme cycle.
const LOOKS: [Look; 4] = [Look::Light, Look::Dark, Look::Kanagawa, Look::Dock];
static LOOK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Draw in `look` from now on.
pub fn set_look(look: Look) {
    let i = LOOKS.iter().position(|l| *l == look).unwrap_or(0);
    LOOK.store(i as u8, std::sync::atomic::Ordering::Relaxed);
}
pub fn look() -> Look {
    LOOKS[usize::from(LOOK.load(std::sync::atomic::Ordering::Relaxed))]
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
pub const LIST_TOP: f32 = 56.0;
/// Pinned conversations: up to nine large photos, three to a row, above
/// the list (Messages' limit).
pub const MAX_PINS: usize = 9;
const PIN_H: f32 = 90.0;
const PIN_AV: f32 = 58.0;

/// Where the list's rows start below `pins` pinned conversations.
pub fn list_top(pins: usize) -> f32 {
    if pins == 0 { LIST_TOP } else { LIST_TOP + pins.div_ceil(3) as f32 * PIN_H + 6.0 }
}

/// The pinned cell n: x, y, width, height.
fn pin_cell(n: usize, w: f32) -> [f32; 4] {
    let cw = (w - 24.0 - 8.0) / 3.0;
    [12.0 + (n % 3) as f32 * (cw + 4.0), LIST_TOP + (n / 3) as f32 * PIN_H, cw, PIN_H - 4.0]
}

/// Which pinned conversation a point in the list falls on.
pub fn pin_at(x: f32, y: f32, w: f32, pins: usize) -> Option<usize> {
    (0..pins).find(|&n| {
        let [cx, cy, cw, ch] = pin_cell(n, w);
        x >= cx && x < cx + cw && y >= cy && y < cy + ch
    })
}
pub const ROW_H: f32 = 64.0;
/// The search field's height and the compose button's width, at the top of
/// the list.
pub const SEARCH_BOTTOM: f32 = 48.0;
pub const COMPOSE_W: f32 = 48.0;
/// The app frame's outer corners, in pixels, and the padding inside it
/// (beyond CORE's own 8) that keeps the panes clear of the curve.
pub const WINDOW_RADIUS: u16 = 22;
pub const WINDOW_PADDING: u16 = 6;
/// The panes' corners inside the frame, in logical pixels.
const PANE_RADIUS: f32 = 12.0;
/// The thread's To: band.
const HEADER_H: f32 = 52.0;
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
        Some(2..=6) => z.strftime("%A").to_string(),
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
        /// Plays in its bubble; `label` is then the name to show.
        audio: bool,
        mine: bool,
        indent: bool,
        /// Logical size of a photo preview.
        size: (f32, f32),
    },
    Note(String, bool, &'static str),
    /// A link preview card. Its reactions show on it when the link is the
    /// whole message and so has no bubble of its own.
    Link {
        guid: String,
        link: model::LinkPreview,
        mine: bool,
        indent: bool,
        reactions: Vec<(String, bool)>,
        /// The picture's logical size inside the card.
        size: (f32, f32),
    },
    /// What a reply answers, faint above it.
    Quote {
        who: String,
        text: String,
        mine: bool,
        indent: bool,
    },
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
        if let Some(r) = &m.reply {
            let text = if r.text.is_empty() { "a message".to_string() } else { r.text.replace(['\n', '\r'], " ") };
            out.push(Block::Quote {
                who: if r.who.is_empty() { String::new() } else { r.who.clone() },
                text,
                mine,
                indent,
            });
        }
        if first && indent {
            out.push(Block::Name(
                app.contacts.first_name(&m.sender),
                model::tone_for(&format!("h:{}", model::handle_key(&m.sender))),
            ));
        }
        for a in &m.attachments {
            let audio = a.is_audio() && a.id > 0;
            out.push(Block::Attachment {
                id: a.id,
                label: if audio { a.name.rsplit_once('.').map_or(a.name.as_str(), |(stem, _)| stem).to_string() } else { a.label() },
                image: a.is_image() || a.is_video(),
                video: a.is_video(),
                audio,
                mine,
                indent,
                size: photo_size(app, a.id),
            });
        }
        let text = m.text().trim();
        // A link on its own is shown by its card alone, as in Messages.
        let only_link = m.link.as_ref().is_some_and(|l| same_url(text, &l.url));
        let shown_reactions = || {
            let mut reactions: Vec<(String, bool)> = m
                .reactions
                .iter()
                .filter(|r| !(r.from_me && app.my_reacts.contains_key(&m.guid)))
                .map(|r| (model::React::of(r).shown().to_string(), r.from_me))
                .collect();
            if let Some(Some(r)) = app.my_reacts.get(&m.guid) {
                reactions.push((r.shown().to_string(), true));
            }
            reactions
        };
        if !text.is_empty() && !only_link {
            let avatar = (indent && last).then(|| {
                let name = app.contacts.display(&m.sender);
                (
                    model::initials(&name),
                    model::tone_for(&format!("h:{}", model::handle_key(&m.sender))),
                    m.sender.clone(),
                )
            });
            let reactions = shown_reactions();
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
        if let Some(link) = &m.link {
            out.push(Block::Link {
                guid: m.guid.clone(),
                link: link.clone(),
                mine,
                indent,
                reactions: if only_link || text.is_empty() { shown_reactions() } else { vec![] },
                size: card_picture(app, link.image),
            });
        }
        let replies = messages.iter().filter(|r| r.reply.as_ref().is_some_and(|o| o.guid == m.guid)).count();
        if replies > 0 {
            let label = if replies == 1 { "1 Reply".to_string() } else { format!("{replies} Replies") };
            out.push(Block::Note(label, mine, pal().accent));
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
/// The same link, give or take a trailing slash.
fn same_url(text: &str, url: &str) -> bool {
    let t = text.trim().trim_end_matches('/');
    !t.is_empty() && t == url.trim().trim_end_matches('/')
}

/// Width of a link card.
pub const CARD_W: f32 = 264.0;
/// Height of a link card's title and site.
const CARD_FOOT: f32 = 50.0;

/// A link picture's size in a card: the card's width, its own shape, but
/// neither a sliver nor a tower. None without a picture.
fn card_picture(app: &App, image: Option<i64>) -> (f32, f32) {
    let Some(id) = image else {
        return (CARD_W, 0.0);
    };
    let h = match app.images.get(&id) {
        Some(Img::Ready(img)) => CARD_W * img.height() as f32 / img.width().max(1) as f32,
        Some(Img::Failed(_)) => 0.0,
        _ => CARD_W * 0.52,
    };
    (CARD_W, if h == 0.0 { 0.0 } else { h.clamp(96.0, 220.0) })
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
    make_skin_corners(img, w, h, radius, true)
}
/// As `make_skin`, with the bottom corners square when `bottom` is false.
fn make_skin_corners(img: &RgbaImage, w: u32, h: u32, radius: f32, bottom: bool) -> Option<Skin> {
    use starcore::image::imageops::{resize, FilterType};
    let mut scale = 1.0_f32;
    loop {
        let (sw, sh) = (((w as f32 * scale) as u32).max(8), ((h as f32 * scale) as u32).max(8));
        let mut out = resize(img, sw, sh, FilterType::Triangle);
        let r = radius * scale;
        for (x, y, px) in out.enumerate_pixels_mut() {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = if fx < r { r } else if fx > sw as f32 - r { sw as f32 - r } else { fx };
            let cy = if fy < r { r } else if bottom && fy > sh as f32 - r { sh as f32 - r } else { fy };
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
    draw_photo_corners(p, app, id, img, [x, y, w, h], clip_top, true)
}
/// A photo with its bottom corners square, for the top of a card.
fn draw_photo_corners(p: &mut Paint, app: &mut App, id: i64, img: &RgbaImage, [x, y, w, h]: [f32; 4], clip_top: f32, bottom: bool) -> bool {
    let res = p.k.clamp(1.0, 1.5);
    let key = (id, (w * res) as u16, (h * res) as u16);
    let r = if bottom { 14.0 } else { 18.0 };
    let skin = app
        .skins
        .entry(key)
        .or_insert_with(|| make_skin_corners(img, u32::from(key.1), u32::from(key.2), r * res, bottom));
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
    rigid: bool,
}
impl Paint {
    fn new(size: [u16; 2], k: f32, background: &str) -> Self {
        Self {
            s: Surface::new(size[0].max(1), size[1].max(1), background.into()).with_ui_text().with_ui_sans(),
            k,
            asset_bytes: 0,
            rigid: look() == Look::Dock,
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
        self.shape(x, y, w, h, color, if self.rigid { 0.0 } else { radius });
    }
    // Bubble artwork keeps its silhouette independently of panel chrome.
    fn shape(&mut self, x: f32, y: f32, w: f32, h: f32, color: &str, radius: f32) {
        if let (Some(r), true) = (self.rect(x, y, w, h), self.room()) {
            let radius = ((radius * self.k).round() as u16).min(r.width / 2).min(r.height / 2);
            self.s.fill(r, color, radius);
        }
    }
    /// The whole surface as a pane on the frame, rounded at the corners
    /// given (top left, top right, bottom right, bottom left) and square
    /// where it meets another pane.
    fn pane(&mut self, color: &str, round: [bool; 4]) {
        let (w, h) = (self.w(), self.h());
        self.fill(0.0, 0.0, w, h, color, PANE_RADIUS);
        let c = (PANE_RADIUS + 1.0).min(w / 2.0).min(h / 2.0);
        for (i, (x, y)) in [(0.0, 0.0), (w - c, 0.0), (w - c, h - c), (0.0, h - c)].into_iter().enumerate() {
            if !round[i] {
                self.fill(x, y, c, c, color, 0.0);
            }
        }
    }
    /// A curved shape from `glyph`, tinted `color`, in the logical box given.
    /// Left out when any of it would fall off the surface or above `clip_top`.
    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, budget: &mut SkinBudget, g: Glyph, x: f32, y: f32, w: f32, h: f32, color: &str, clip_top: f32) -> bool {
        let k = self.k;
        let (x0, y0) = ((x * k).round(), (y * k).round());
        let (x1, y1) = (((x + w) * k).round(), ((y + h) * k).round());
        if x0 < 0.0 || y0 < (clip_top * k).floor() || x1 > f32::from(self.s.width) || y1 > f32::from(self.s.height) || x1 - x0 < 2.0 || y1 - y0 < 2.0 || !self.room() {
            return false;
        }
        let (pw, ph) = ((x1 - x0) as u16, (y1 - y0) as u16);
        let Some(skin) = crate::glyph::skin(g, pw, ph) else {
            return false;
        };
        if !budget.admit(skin) {
            return false;
        }
        self.s.assets.insert(skin.asset.clone(), Some(skin.png.clone()));
        self.s.nodes.push(Primitive::Sprite {
            rect: PixelRect::new(x0 as u16, y0 as u16, pw, ph),
            asset: skin.asset.clone(),
            source: PixelRect::new(0, 0, pw, ph),
            insets: None,
            tint: Some(color.into()),
        });
        true
    }
    /// A round avatar: a true circle where it fits whole, else the
    /// renderer's rounded square.
    #[allow(clippy::too_many_arguments)]
    fn disc(&mut self, budget: &mut SkinBudget, x: f32, y: f32, d: f32, color: &str, clip_top: f32) {
        if !self.glyph(budget, Glyph::Disc, x, y, d, d, color, clip_top) {
            self.circle(x, y, d, color);
        }
    }
    fn circle(&mut self, x: f32, y: f32, d: f32, color: &str) {
        self.shape(x, y, d, d, color, d / 2.0);
    }
    fn border(&mut self, x: f32, y: f32, w: f32, h: f32, color: &str, radius: f32) {
        if let (Some(r), true) = (self.full(x, y, w, h), self.room()) {
            self.s.nodes.push(Primitive::Border {
                rect: r,
                color: color.into(),
                radius: if self.rigid { 0 } else { (radius * self.k).round() as u16 },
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
    if app.dock { return dock::chats(app, size); }
    app.scale = (f32::from(size[0]) / (f32::from(app.sidebar_cols) * 8.0)).max(0.5);
    app.sidebar_px = size;
    let mut p = Paint::new(size, app.scale, pal().frame);
    let (w, h) = (p.w(), p.h());
    p.pane(pal().sidebar, [true, false, false, true]);
    // The hairline where the list meets the thread.
    p.fill(w - 1.0, 0.0, 1.0, h, pal().line, 0.0);
    p.cursor(0.0, 0.0, w, h, Cursor::Default);
    p.cursor(w - COMPOSE_W, 0.0, COMPOSE_W, SEARCH_BOTTOM, Cursor::Pointer);
    p.cursor(12.0, 14.0, w - 12.0 - COMPOSE_W, 30.0, Cursor::Text);
    // Resize handle on the right edge, shown while it is dragged.
    if app.dragging {
        p.fill(w - 5.0, h / 2.0 - 22.0, 3.0, 44.0, pal().accent, 1.5);
    }

    // Search, and the compose button beside it.
    let search_on = app.searching && app.focused == "chats";
    let (sx, sy, sw, sh) = (12.0, 14.0, w - 12.0 - COMPOSE_W, 30.0);
    p.fill(sx, sy, sw, sh, pal().line, 8.0);
    if search_on {
        p.border(sx, sy, sw, sh, pal().accent, 8.0);
    }
    p.glyph(&mut app.budget, Glyph::Search, sx + 9.0, sy + 8.0, 14.0, 14.0, pal().dim, 0.0);
    let label = if app.query.is_empty() && !search_on {
        "Search".to_string()
    } else {
        app.query.clone()
    };
    let color = if app.query.is_empty() && !search_on { pal().dim } else { pal().ink };
    let shown = p.fit(&label, sw - 40.0, 13.0);
    p.text(sx + 28.0, sy + 5.0, sw - 34.0, 20.0, &shown, color, 13.0, false);
    if search_on {
        let cx = sx + 28.0 + p.tw(&shown, 13.0) + 1.0;
        p.fill(cx, sy + 6.0, 2.0, 18.0, pal().accent, 0.0);
    }
    p.glyph(&mut app.budget, Glyph::Compose, w - COMPOSE_W + 14.5, sy + 5.5, 19.0, 19.0, pal().dim, 0.0);

    // Conversations.
    let pins = app.pins_shown();
    let list_y = list_top(pins);
    let rows = (((h - list_y) / ROW_H).floor().max(1.0)) as usize;
    app.list_rows = rows;
    if !app.connected && app.convos.is_empty() {
        for i in 0..rows.min(12) {
            let y = LIST_TOP + i as f32 * ROW_H;
            let a = [70.0, 55.0, 82.0, 48.0, 64.0, 76.0, 52.0, 60.0, 72.0, 44.0, 68.0, 58.0][i];
            p.circle(36.0, y + 11.0, 42.0, pal().surface);
            p.fill(88.0, y + 14.0, (w - 110.0) * a / 100.0 * 0.6, 9.0, pal().surface, 4.0);
            p.fill(88.0, y + 32.0, (w - 110.0) * a / 100.0, 8.0, pal().skeleton, 4.0);
            p.fill(88.0, y + 46.0, (w - 110.0) * a / 100.0 * 0.7, 8.0, pal().skeleton, 4.0);
        }
        return with_grip(p);
    }
    if app.visible.is_empty() {
        p.centered(0.0, LIST_TOP + 20.0, w, 20.0, "No matches", pal().dim, 12.0, false);
        return with_grip(p);
    }
    let selected = app.selected_index();
    let focused = app.focused == "chats";
    // Pinned: a photo and first name each, three to a row.
    for n in 0..pins {
        let c: &Convo = &app.convos[app.visible[n]].clone();
        let [cx, cy, cw, ch] = pin_cell(n, w);
        p.cursor(cx, cy, cw, ch, Cursor::Pointer);
        let sel = Some(n) == selected;
        let solid = sel && pal().selected == pal().accent;
        if sel {
            p.fill(cx, cy, cw, ch, pal().selected, 10.0);
        }
        let (ax, ay) = (cx + (cw - PIN_AV) / 2.0, cy + 6.0);
        let photo = (!c.group).then(|| c.members.first().cloned()).flatten();
        if !photo.is_some_and(|hd| face(&mut p, app, &hd, ax, ay, PIN_AV, 0.0)) {
            p.disc(&mut app.budget, ax, ay, PIN_AV, tone(c.tone), 0.0);
            p.centered(ax, ay + 16.0, PIN_AV, 28.0, &c.initials, pal().on_accent, 21.0, true);
        }
        if app.unread(c) > 0 && !sel {
            p.circle(ax - 4.0, ay, 18.0, pal().sidebar);
            p.circle(ax - 2.0, ay + 2.0, 14.0, pal().accent);
        }
        let name = if c.group { c.title.clone() } else { c.title.split_whitespace().next().unwrap_or(&c.title).to_string() };
        let name = p.fit(&name, cw - 8.0, 11.0);
        let ink = if solid { pal().sel_ink } else { pal().dim };
        p.centered(cx, ay + PIN_AV + 5.0, cw, 15.0, &name, ink, 11.0, false);
    }
    let top = pins + app.list_top;
    let shown: Vec<(usize, usize)> = app.visible.iter().copied().enumerate().skip(top).take(rows + 1).collect();
    for (row, ci) in shown {
        let c: &Convo = &app.convos[ci].clone();
        let y = list_y + (row - top) as f32 * ROW_H;
        let (rx, rw) = (8.0, w - 17.0);
        p.cursor(rx, y, rw, ROW_H - 1.0, Cursor::Pointer);
        // On a selection in the accent colour (Messages' blue row) all the
        // row's ink turns to `sel_ink`.
        let sel = Some(row) == selected;
        let solid = sel && pal().selected == pal().accent;
        let ink = |normal: &'static str| if solid { pal().sel_ink } else { normal };
        if sel {
            p.fill(rx, y, rw, ROW_H - 1.0, pal().selected, 8.0);
            if focused && !solid {
                p.fill(rx, y + 12.0, 3.0, ROW_H - 25.0, pal().accent, 1.5);
            }
        }
        // Unread: a blue dot in the margin.
        let unread = app.unread(c);
        if unread > 0 && !solid {
            p.circle(rx + 13.0, y + ROW_H / 2.0 - 5.0, 9.0, pal().accent);
        }
        let (ax, ad) = (rx + 28.0, 42.0);
        let ay = y + (ROW_H - 1.0 - ad) / 2.0;
        let photo = (!c.group).then(|| c.members.first().cloned()).flatten();
        if !photo.is_some_and(|h| face(&mut p, app, &h, ax, ay, ad, 0.0)) {
            p.disc(&mut app.budget, ax, ay, ad, tone(c.tone), 0.0);
            p.centered(ax, ay + 11.0, ad, 20.0, &c.initials, pal().on_accent, 15.0, true);
        }
        let tx = ax + ad + 10.0;
        let right = rx + rw - 10.0;
        let time = list_time(c.date);
        let time_w = p.tw(&time, 12.0) + 4.0;
        let name_w = (right - tx - time_w - 6.0).max(10.0);
        p.text(tx, y + 8.0, name_w, 20.0, &p.fit(&c.title, name_w, 13.0), ink(pal().high), 13.0, true);
        p.right(right - time_w, y + 9.0, time_w, 18.0, &time, ink(pal().dim), 12.0, false);
        // The preview, over two lines.
        let pw = right - tx;
        let lines = p.wrap_ranges(&c.preview, pw, 12.0, false);
        for (i, r) in lines.iter().take(2).enumerate() {
            let t = if i == 1 && lines.len() > 2 { p.fit(&c.preview[r.start..], pw, 12.0) } else { c.preview[r.clone()].to_string() };
            p.text(tx, y + 28.0 + i as f32 * 16.0, pw + 4.0, 16.0, &t, ink(pal().dim), 12.0, false);
        }
    }
    let (w, h) = (p.w(), p.h());
    draw_menu(&mut p, app, crate::menu::Pane::Chats, w, h);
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

/// An audio player in its bubble.
const AUDIO_W: f32 = 280.0;
const AUDIO_H: f32 = 52.0;

pub fn native_thread(app: &mut App, size: [u16; 2]) -> Option<Surface> {
    app.hits.clear();
    app.bubbles.clear();
    app.texts.clear();
    app.link_hits.clear();
    app.cards.clear();
    app.audio_hits.clear();
    app.tap_slots.clear();
    app.pick_slots.clear();
    app.picker_rect = [0.0; 4];
    let k = app.scale;
    let mut p = Paint::new(size, k, pal().frame);
    p.pane(pal().bg, [false, !app.new_mode, false, false]);
    if app.dock && (app.new_mode || !app.connected || app.open_convo().is_none()) {
        dock::header(&mut p, app, None);
    }
    let (w, h) = (p.w(), p.h());
    p.cursor(0.0, 0.0, w, h, Cursor::Default);
    // The list's drag handle reaches a little way into the thread.
    if !app.dock { p.cursor(0.0, 0.0, GRIP_OUT, h, Cursor::ColumnResize); }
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
    let max_bubble = ((w - 2.0 * pad) * 0.66).clamp(120.0, 400.0);
    let line_h = 19.0;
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
                let lines = p.wrap_ranges(text, avail - 24.0, 14.0, bubble_bold(*mine));
                let gap = if !reactions.is_empty() { 14.0 } else if *first { 6.0 } else { 2.0 };
                (gap, lines.len() as f32 * line_h + 14.0, lines)
            }
            Block::Attachment { image: true, size, .. } => (4.0, size.1, vec![]),
            Block::Attachment { audio: true, .. } => (4.0, AUDIO_H, vec![]),
            Block::Attachment { .. } => (4.0, 40.0, vec![]),
            Block::Note(..) => (3.0, 15.0, vec![]),
            Block::Link { size, reactions, .. } => (if reactions.is_empty() { 4.0 } else { 14.0 }, size.1 + CARD_FOOT, vec![]),
            Block::Quote { .. } => (8.0, 24.0, vec![]),
        };
        y += gap;
        placed.push(Placed { y, h: height, lines });
        y += height;
    }
    let content = y + 10.0;
    let area_top = if app.dock { 88.0 } else { HEADER_H };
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
                let text_w = pl.lines.iter().map(|l| p.twb(&text[l.clone()], 14.0, bold)).fold(0.0, f32::max);
                let bw = (text_w + 25.0).max(36.0);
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
                    p.shape(bx, top, bw, pl.h, &bg, 18.0);
                    if *last {
                        let tx = if *mine { bx + bw - 13.0 } else { bx - 7.0 };
                        p.glyph(&mut app.budget, Glyph::Tail { mine: *mine }, tx, top + pl.h - 20.0, 20.0, 20.0, &bg, area_top);
                    }
                    let hit = crate::select::TextHit {
                        guid: guid.clone(),
                        text: text.clone(),
                        lines: pl.lines.iter().enumerate().map(|(i, r)| ([bx + 12.0, top + 7.0 + i as f32 * line_h, bw - 18.0, line_h], r.clone())).collect(),
                        px: p.px(14.0),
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
                        p.text(lx, ly, bw - 18.0, lh, &text[r.clone()], ink, 14.0, bold);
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
                    if !reactions.is_empty() && top - 12.0 >= area_top {
                        reaction_pill(&mut p, &mut app.budget, reactions, bx, bw, top, *mine);
                    }
                    if let Some((initials, t, handle)) = avatar {
                        if !face(&mut p, app, handle, pad, top + pl.h - 22.0, 22.0, area_top) {
                            p.disc(&mut app.budget, pad, top + pl.h - 22.0, 22.0, tone(*t), area_top);
                            p.centered(pad, top + pl.h - 19.0, 22.0, 16.0, initials, pal().on_accent, 9.0, true);
                        }
                    }
                }
            }
            Block::Attachment { id, label, audio: true, mine, indent, .. } => {
                let aw = AUDIO_W.min(max_bubble);
                let ah = pl.h;
                let ax = if *mine { w - pad - aw } else { pad + if *indent { 30.0 } else { 0.0 } };
                if top + ah <= area_top {
                    continue;
                }
                let y0 = top.max(area_top);
                let (bx, by, bw) = (ax + 56.0, top + 34.0, aw - 56.0 - 86.0);
                app.audio_hits.push((*id, [ax, y0, aw, top + ah - y0], [bx, by, bw, 4.0]));
                p.cursor(ax, y0, aw, top + ah - y0, Cursor::Pointer);
                p.shape(ax, top, aw, ah, pal().surface, 18.0);
                let player = app.audio.as_ref().filter(|a| a.id == *id && !a.ended);
                p.circle(ax + 10.0, top + 8.0, 36.0, pal().accent);
                if player.is_some_and(|a| !a.paused) {
                    p.fill(ax + 22.0, top + 19.0, 4.0, 14.0, pal().on_accent, 1.0);
                    p.fill(ax + 30.0, top + 19.0, 4.0, 14.0, pal().on_accent, 1.0);
                } else {
                    p.centered(ax + 12.0, top + 16.0, 36.0, 20.0, "▶", pal().on_accent, 15.0, false);
                }
                p.text(bx, top + 9.0, aw - 56.0 - 14.0, 18.0, &p.fit(label, aw - 56.0 - 14.0, 12.0), pal().ink, 12.0, false);
                let done = player.map_or(0.0, |a| if a.duration > 0.0 { (a.pos / a.duration).clamp(0.0, 1.0) } else { 0.0 });
                p.fill(bx, by, bw, 4.0, pal().line, 2.0);
                if done > 0.0 {
                    p.fill(bx, by, (bw * done as f32).max(4.0), 4.0, pal().accent, 2.0);
                }
                let time = match player {
                    Some(a) => format!("{} / {}", crate::audio::clock(a.pos), crate::audio::clock(a.duration)),
                    None if app.audio_wanted == Some(*id) => "Loading…".into(),
                    None => "Play".into(),
                };
                p.text(bx + bw + 10.0, top + 27.0, 76.0, 16.0, &time, pal().muted, 11.0, false);
            }
            Block::Attachment { id, label, image, video, mine, indent, size, .. } => {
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
                    p.shape(ax, top, aw, ah, pal().surface, 18.0);
                    if *image {
                        p.border(ax + aw / 2.0 - 11.0, top + 40.0, 22.0, 18.0, pal().muted, 4.0);
                        p.circle(ax + aw / 2.0 - 5.0, top + 45.0, 5.0, pal().muted);
                        p.centered(ax + 8.0, top + 72.0, aw - 16.0, 18.0, &p.fit(label, aw - 16.0, 11.0), pal().muted, 11.0, false);
                    } else {
                        p.text(ax + 14.0, top + 11.0, aw - 20.0, 18.0, &p.fit(label, aw - 24.0, 12.0), pal().muted, 12.0, false);
                    }
                }
            }
            Block::Quote { who, text, mine, indent } => {
                if top >= area_top {
                    let label = if who.is_empty() { text.clone() } else { format!("{who}: {text}") };
                    let label = p.fit(&label, max_bubble - 40.0, 12.0);
                    let qw = p.tw(&label, 12.0) + 24.0;
                    let qx = if *mine { w - pad - qw } else { pad + if *indent { 30.0 } else { 0.0 } };
                    p.border(qx, top, qw, pl.h, pal().line, 12.0);
                    p.text(qx + 12.0, top + 4.0, qw - 16.0, 16.0, &label, pal().dim, 12.0, false);
                    // The thread line down to the reply.
                    let lx = if *mine { qx + qw - 18.0 } else { qx + 18.0 };
                    p.fill(lx, top + pl.h, 1.5, 8.0, pal().line, 0.0);
                }
            }
            Block::Link { guid, link, mine, indent, reactions, size } => {
                let (cw, ih) = *size;
                let ch = pl.h;
                let cx = if *mine { w - pad - cw } else { pad + if *indent { 30.0 } else { 0.0 } };
                let y0 = top.max(area_top);
                if top + ch <= area_top {
                    continue;
                }
                let play = link.video.then_some(link.image).flatten();
                app.cards.push((guid.clone(), [cx, y0, cw, top + ch - y0], link.url.clone(), play));
                app.bubbles.push(crate::react::BubbleHit { guid: guid.clone(), rect: [cx, y0, cw, top + ch - y0] });
                if app.tapbar.as_ref().is_some_and(|t| t.guid == *guid) {
                    tapbar_at = Some((cx, top, cw, ch, *mine));
                }
                p.cursor(cx, y0, cw, top + ch - y0, Cursor::Pointer);
                p.shape(cx, top, cw, ch, pal().surface, 18.0);
                if let Some(id) = link.image.filter(|_| ih > 0.0) {
                    app.want_image(id, false);
                    let ready = match app.images.get(&id) {
                        Some(Img::Ready(img)) => Some(img.clone()),
                        _ => None,
                    };
                    if let Some(img) = ready {
                        draw_photo_corners(&mut p, app, id, &img, [cx, top, cw, ih], area_top, false);
                    }
                    if link.video && top + ih / 2.0 - 22.0 >= area_top {
                        p.circle(cx + cw / 2.0 - 22.0, top + ih / 2.0 - 22.0, 44.0, pal().scrim);
                        p.centered(cx + cw / 2.0 - 20.0, top + ih / 2.0 - 12.0, 44.0, 24.0, "▶", pal().scrim_ink, 18.0, false);
                    }
                }
                let fy = top + ih;
                if fy + 8.0 >= area_top {
                    let title = if link.title.is_empty() { &link.url } else { &link.title };
                    p.text(cx + 12.0, fy + 8.0, cw - 24.0, 18.0, &p.fit(title, cw - 24.0, 13.0), pal().high, 13.0, true);
                    p.text(cx + 12.0, fy + 27.0, cw - 24.0, 16.0, &p.fit(&link.site, cw - 24.0, 11.0), pal().dim, 11.0, false);
                }
                if !reactions.is_empty() && top - 12.0 >= area_top {
                    reaction_pill(&mut p, &mut app.budget, reactions, cx, cw, top, *mine);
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
    if app.dock { dock::header(&mut p, app, Some(&convo)); } else { thread_header(&mut p, app, &convo, w); }
    if let Some(at) = tapbar_at {
        draw_tapbar(&mut p, app, at, w, h);
    }
    if app.picker.is_some() {
        draw_picker(&mut p, app, w, h);
    }
    if app.files.is_some() {
        draw_files(&mut p, app, w, h);
    }
    draw_menu(&mut p, app, crate::menu::Pane::Thread, w, h);
    p.finish()
}

/// The right-click menu over this pane, if it opened here: beside the
/// pointer, turned back from the pane's edges.
fn draw_menu(p: &mut Paint, app: &mut App, pane: crate::menu::Pane, w: f32, h: f32) {
    use crate::menu::{GAP, PAD, ROW, WIDTH};
    if app.menu.as_ref().is_none_or(|m| m.pane != pane) {
        return;
    }
    let mw = WIDTH.min(w - 8.0);
    let (mh, (ax, ay)) = app.menu.as_ref().map_or((0.0, (0.0, 0.0)), |m| (m.height(), m.at));
    let mx = if ax + 2.0 + mw <= w - 4.0 { ax + 2.0 } else { (ax - mw - 2.0).max(4.0) };
    let mut my = if ay + 2.0 + mh <= h - 4.0 { ay + 2.0 } else { (ay - mh - 2.0).max(4.0) };
    // Clear of the tapback bar: under it, or over it when there is no room.
    if pane == crate::menu::Pane::Thread {
        let bar = app.tap_slots.iter().map(|s| s.1).fold(None, |acc: Option<[f32; 4]>, r| {
            Some(acc.map_or(r, |a| {
                let (x0, y0) = (a[0].min(r[0]), a[1].min(r[1]));
                [x0, y0, (a[0] + a[2]).max(r[0] + r[2]) - x0, (a[1] + a[3]).max(r[1] + r[3]) - y0]
            }))
        });
        if let Some([bx, by, bw, bh]) = bar {
            let (by, bh) = (by - 8.0, bh + 16.0);
            if mx < bx + bw && mx + mw > bx && my < by + bh && my + mh > by {
                my = if by + bh + mh <= h - 4.0 { by + bh } else { (by - mh).max(4.0) };
            }
        }
    }
    let Some(menu) = app.menu.as_mut() else {
        return;
    };
    menu.rect = [mx, my, mw, mh];
    menu.rows.clear();
    p.cursor(mx, my, mw, mh, Cursor::Default);
    p.fill(mx - 1.0, my - 1.0, mw + 2.0, mh + 2.0, pal().bg, 10.0);
    p.fill(mx, my, mw, mh, pal().popover, 9.0);
    p.border(mx, my, mw, mh, pal().line, 9.0);
    let mut y = my + PAD;
    for (i, e) in menu.entries.iter().enumerate() {
        if e.act.is_none() {
            p.fill(mx + 10.0, y + GAP / 2.0 - 0.5, mw - 20.0, 1.0, pal().line, 0.0);
            y += GAP;
            continue;
        }
        let hover = menu.hover == Some(i);
        if hover {
            p.fill(mx + PAD, y, mw - 2.0 * PAD, ROW, pal().accent, 5.0);
        }
        p.text(mx + 14.0, y + 4.0, mw - 28.0, 18.0, e.label, if hover { pal().on_accent } else { pal().ink }, 13.0, false);
        p.cursor(mx, y, mw, ROW, Cursor::Pointer);
        menu.rows.push((i, [mx, y, mw, ROW]));
        y += ROW;
    }
}

/// Add files: a sheet over the thread listing a folder STAR/FOLD read.
/// Click files to choose them, folders to open them; Add sends the choice.
fn draw_files(p: &mut Paint, app: &mut App, w: f32, h: f32) {
    let Some(f) = app.files.as_mut() else {
        return;
    };
    // The sheet takes the thread's pointer; a soft edge lifts it off.
    p.cursor(0.0, 0.0, w, h, Cursor::Default);
    let cw = (w - 48.0).min(560.0).max(200.0);
    let ch = (h - HEADER_H - 32.0).min(520.0).max(160.0);
    let (cx, cy) = ((w - cw) / 2.0, (HEADER_H + (h - HEADER_H - ch) / 2.0).max(8.0));
    f.sheet_at = [cx, cy, cw, ch];
    for (grow, t) in [(6.0, 0.25), (3.0, 0.5)] {
        p.fill(cx - grow, cy - grow + 2.0, cw + 2.0 * grow, ch + 2.0 * grow, &mix(pal().bg, pal().frame, t), 14.0 + grow);
    }
    p.fill(cx, cy, cw, ch, pal().raised, 14.0);
    p.border(cx, cy, cw, ch, pal().line, 14.0);
    let pad = 20.0;
    p.text(cx + pad, cy + 16.0, cw - 2.0 * pad, 22.0, "Add files", pal().high, 15.0, true);
    let place = p.fit(&f.place(), cw - 2.0 * pad, 12.0);
    p.text(cx + pad, cy + 40.0, cw - 2.0 * pad, 18.0, &place, pal().dim, 12.0, false);
    p.fill(cx, cy + 66.0, cw, 1.0, pal().line, 0.0);

    // The rows.
    let (lx, ly, lw) = (cx + 8.0, cy + 72.0, cw - 16.0);
    let foot = 60.0;
    let rh = 34.0;
    let shown = ((ch - 72.0 - foot) / rh).floor().max(1.0);
    f.rows_at = [lx, ly, lw, rh, shown];
    let rows = f.rows();
    f.top = f.top.min(rows.len().saturating_sub(shown as usize));
    if f.cursor < f.top {
        f.top = f.cursor;
    } else if f.cursor >= f.top + shown as usize {
        f.top = f.cursor + 1 - shown as usize;
    }
    let solid = pal().selected == pal().accent;
    for (i, row) in rows.iter().enumerate().skip(f.top).take(shown as usize) {
        let y = ly + (i - f.top) as f32 * rh;
        let on = i == f.cursor;
        let ink = |c: &'static str| if on && solid { pal().sel_ink } else { c };
        if on {
            p.fill(lx, y, lw, rh - 2.0, pal().selected, 8.0);
        }
        p.cursor(lx, y, lw, rh - 2.0, Cursor::Pointer);
        let ty = y + (rh - 2.0 - 18.0) / 2.0;
        let ix = lx + 12.0;
        let Some(e) = f.entry(*row) else {
            p.text(ix, ty - 1.0, 18.0, 20.0, "‹", ink(pal().dim), 16.0, true);
            p.text(ix + 28.0, ty, lw - 60.0, 18.0, "Enclosing folder", ink(pal().ink), 13.0, false);
            continue;
        };
        if e.is_dir {
            // A folder: tab and body.
            p.fill(ix, ty + 3.0, 8.0, 4.0, ink(pal().accent), 1.5);
            p.fill(ix, ty + 5.0, 18.0, 12.0, ink(pal().accent), 2.5);
        } else if f.is_marked(*row) {
            p.fill(ix, ty, 18.0, 18.0, if on && solid { pal().sel_ink } else { pal().accent }, 9.0);
            p.centered(ix, ty, 18.0, 18.0, "✓", if on && solid { pal().accent } else { pal().on_accent }, 12.0, true);
        } else {
            p.border(ix, ty, 18.0, 18.0, ink(pal().dim), 9.0);
        }
        let size = if e.is_dir { "›".to_string() } else { crate::attach::size(e.bytes) };
        let sw = p.tw(&size, 12.0) + 4.0;
        let nx = ix + 28.0;
        let name = p.fit(&e.name, lx + lw - 16.0 - sw - 12.0 - nx, 13.0);
        let color = if e.selectable { ink(pal().ink) } else { ink(pal().dim) };
        p.text(nx, ty, lx + lw - nx - sw - 16.0, 18.0, &name, color, 13.0, false);
        p.right(lx + lw - 12.0 - sw, ty, sw, 18.0, &size, ink(pal().dim), 12.0, false);
    }
    if rows.is_empty() && !f.loading && f.error.is_none() {
        p.centered(cx, ly + 20.0, cw, 18.0, "This folder is empty", pal().dim, 12.0, false);
    }

    // Footer: what is chosen, Cancel and Add.
    let fy = cy + ch - foot + 12.0;
    p.fill(cx, cy + ch - foot, cw, 1.0, pal().line, 0.0);
    let bh = 30.0;
    let add_w = 72.0;
    let cancel_w = 80.0;
    let ax = cx + cw - pad - add_w;
    let kx = ax - 10.0 - cancel_w;
    let ready = !f.chosen().is_empty();
    p.fill(kx, fy, cancel_w, bh, pal().surface, 8.0);
    p.centered(kx, fy + 6.0, cancel_w, 18.0, "Cancel", pal().ink, 13.0, false);
    p.fill(ax, fy, add_w, bh, if ready { pal().accent } else { pal().surface }, 8.0);
    p.centered(ax, fy + 6.0, add_w, 18.0, "Add", if ready { pal().on_accent } else { pal().dim }, 13.0, true);
    p.cursor(kx, fy, cancel_w, bh, Cursor::Pointer);
    p.cursor(ax, fy, add_w, bh, if ready { Cursor::Pointer } else { Cursor::Default });
    f.add_at = [ax, fy, add_w, bh];
    f.cancel_at = [kx, fy, cancel_w, bh];
    let note = f.note();
    let note_color = if f.error.is_some() { pal().red } else { pal().dim };
    let note = p.fit(&note, kx - cx - pad - 10.0, 12.0);
    p.text(cx + pad, fy + 6.0, kx - cx - pad - 10.0, 18.0, &note, note_color, 12.0, false);
}

/// The conversation header, painted last on an opaque band so bubbles
/// Reactions sit on the bubble's top corner, blue when one is mine.
fn reaction_pill(p: &mut Paint, budget: &mut SkinBudget, reactions: &[(String, bool)], bx: f32, bw: f32, top: f32, mine: bool) {
    // Messages' badge: a 26-wide disc ringed in the pane's colour, over the
    // bubble's top corner away from the sender; several widen it to a pill.
    let shown: Vec<&str> = reactions.iter().rev().take(3).map(|(e, _)| e.as_str()).collect();
    let d = 26.0;
    let rw = (shown.len() as f32 * 17.0 + 9.0).max(d);
    let rx = if mine { bx - 12.0 } else { bx + bw - rw + 14.0 };
    let ry = top - 12.0;
    let my = reactions.iter().any(|(_, m)| *m);
    let (tint, ink) = if my { (pal().accent, pal().on_accent) } else { (pal().surface, pal().dim) };
    p.shape(rx - 2.0, ry - 2.0, rw + 4.0, d + 4.0, pal().bg, d / 2.0 + 2.0);
    p.shape(rx, ry, rw, d, tint, d / 2.0);
    let hearts = shown.iter().all(|e| e.trim_end_matches('\u{fe0f}') == "❤");
    if hearts && shown.len() == 1 {
        p.glyph(budget, Glyph::Heart, rx + 6.5, ry + 6.5, 13.0, 13.0, ink, 0.0);
    } else {
        p.centered(rx, ry + 3.0, rw, 20.0, &shown.join(""), pal().ink, 13.0, false);
    }
}

/// The tapback bar over (or, near the top, under) a bubble.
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
            p.fill(sx + 2.0, ty + 6.0, cell - 4.0, cell - 4.0, pal().accent, (cell - 4.0) / 2.0);
        }
        let (label, size) = match &slot {
            crate::react::Slot::React(r) => (r.shown().to_string(), 17.0),
            crate::react::Slot::More => ("+".to_string(), 17.0),
        };
        p.centered(sx, ty + 10.0, cell, 24.0, &label, if chosen { pal().high } else { pal().ink }, size, false);
        p.cursor(sx, ty, cell, th, Cursor::Pointer);
        app.tap_slots.push((slot, [sx, ty, cell, th]));
    }
    // A custom emoji reaction of mine shows on the "+".
    if let Some(crate::model::React::Emoji(e)) = &current {
        let sx = tx + pad + 6.0 * cell;
        p.fill(sx + 2.0, ty + 6.0, cell - 4.0, cell - 4.0, pal().bg, (cell - 4.0) / 2.0);
        p.fill(sx + 2.0, ty + 6.0, cell - 4.0, cell - 4.0, pal().accent, (cell - 4.0) / 2.0);
        p.centered(sx, ty + 10.0, cell, 24.0, e, pal().high, 17.0, false);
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
    let [fx, fw] = field_span(w);
    [fx + fw - 34.0, 0.0, 32.0, 200.0]
}
/// The composer's field, left edge and width, beside the + button.
fn field_span(w: f32) -> [f32; 2] {
    let fx = COMPOSER_PAD + PLUS_D + 10.0;
    [fx, (w - fx - COMPOSER_PAD).max(60.0)]
}
pub const SEND_W: f32 = 36.0;
const COMPOSER_PAD: f32 = 16.0;
const PLUS_D: f32 = 30.0;
/// The + button's right edge: clicks left of it are on the button.
pub const PLUS_RIGHT: f32 = COMPOSER_PAD + PLUS_D + 5.0;

/// scrolled up behind it never show over it.
fn thread_header(p: &mut Paint, app: &mut App, convo: &model::Convo, w: f32) {
    // Opaque, leaving the pane's rounded top-right corner alone.
    let r = if app.new_mode { 0.0 } else { PANE_RADIUS + 1.0 };
    p.fill(0.0, r, w, HEADER_H - r, pal().bg, 0.0);
    p.fill(0.0, 0.0, w - r, r, pal().bg, 0.0);
    let (x, y) = (18.0, (HEADER_H - 20.0) / 2.0);
    let to_w = p.tw("To:", 13.0) + 6.0;
    p.text(x, y, to_w, 20.0, "To:", pal().dim, 13.0, false);
    let name_x = x + to_w;
    let name = p.fit(&convo.title, (w - name_x - 18.0).max(10.0), 13.0);
    p.text(name_x, y, w - name_x - 14.0, 20.0, &name, pal().high, 13.0, true);
    p.fill(0.0, HEADER_H - 1.0, w, 1.0, pal().line, 0.0);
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
    let kind = if shot.link.is_some() { p.fit(&shot.name, w * 0.3, 12.0) } else if shot.video { "Video".into() } else { "Photo".into() };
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
    let y = (h / 2.0 - 120.0).max(if app.dock { 44.0 } else { 20.0 });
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
    let mut y = if app.dock { 42.0 } else { 10.0 };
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
    let k = (f32::from(size[1]) / 40.0).max(0.5);
    let mut p = Paint::new(size, k, pal().frame);
    let (w, h) = (p.w(), p.h());
    if app.dock { return dock::footer(p, app); }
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
    let mut p = Paint::new(size, k, pal().frame);
    p.pane(if app.dock { pal().sidebar } else { pal().bg }, [false, false, true, false]);
    if app.dock { p.fill(0.0, 0.0, p.w(), 1.0, pal().line, 0.0); }
    let (w, h) = (p.w(), p.h());
    app.composer_width = size[0];
    let w = if app.dock { w - SEND_W } else { w };
    let focused = app.focused == "composer";
    let (enabled, sms, placeholder) = composer_state(app);
    let _ = sms;
    let chips = if app.draft.attachments.is_empty() { 0.0 } else { 30.0 };
    let [fx, fw] = field_span(w);
    let lines = app.composer_rows().len().clamp(1, 6) as f32;
    let fh = (lines * 18.0 + 16.0 + chips).min(h - 8.0);
    // A little nearer the thread than the window's edge, as in Messages.
    let fy = ((h - fh) / 2.0 - 3.0).max(4.0);
    let radius = 17.0_f32.min(fh / 2.0);
    p.fill(fx, fy, fw, fh, if focused || app.drop_hover { pal().field_focus } else { pal().field }, radius);
    p.border(fx, fy, fw, fh, if focused || app.drop_hover { pal().accent } else { pal().line }, radius);

    // Files to send, as chips across the top of the field.
    app.chip_hits.clear();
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

    let inner = fw - 54.0;
    app.composer_fit = Some((inner * k, p.px(13.0)));
    let rows = app.composer_rows();
    let text = &app.draft.editor.text;
    let (row, byte) = edit::caret(&rows, text, app.draft.editor.cursor);
    let line_h = 18.0;
    let visible = rows.len().clamp(1, 6);
    let first = row.saturating_sub(visible - 1);
    let top = fy + chips + (fh - chips - visible as f32 * line_h) / 2.0;
    let tx = fx + 14.0;
    let prompt = app.open_convo().filter(|_| app.dock && enabled)
        .map(|c| format!("Message {}", c.title.split_whitespace().next().unwrap_or("")));
    let placeholder = if app.drop_hover {
        "Drop to add to the message"
    } else if !app.draft.attachments.is_empty() {
        "Add a message or send"
    } else {
        prompt.as_deref().unwrap_or(placeholder)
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

    p.cursor(PLUS_RIGHT, fy + chips, w - PLUS_RIGHT, h - fy - chips, if enabled { Cursor::Text } else { Cursor::NotAllowed });
    // Emoji: the picker opens over the thread.
    let [ex, _, ew, _] = smiley_box(w);
    let open = app.picker.as_ref().is_some_and(|p| p.target == crate::react::Target::Composer);
    // Centered on one line; on several it stays by the last.
    let mid = fy + fh - (fh / 2.0).min(18.0);
    if app.dock {
        let rect = [w - 10.0, mid - 16.0, 32.0, 32.0];
        let ready = app.dock_send_button(rect);
        let [x, y, bw, bh] = rect;
        p.centered(x, y + 5.0, bw, 22.0, "↑", if ready { pal().accent } else { pal().dim }, 18.0, true);
        p.cursor(x, y, bw, bh, if ready { Cursor::Pointer } else { Cursor::NotAllowed });
    }
    if open {
        p.fill(ex + 3.0, mid - 14.0, 28.0, 28.0, pal().selected, 14.0);
    }
    p.glyph(&mut app.budget, Glyph::Smiley, ex + (ew - 18.0) / 2.0, mid - 9.0, 18.0, 18.0, pal().dim, 0.0);
    p.cursor(ex, 0.0, ew, h, Cursor::Pointer);
    // +: choose files to send (STAR/FOLD lists the folders).
    let py = fy + fh - (fh / 2.0).min(17.0) - PLUS_D / 2.0;
    p.fill(COMPOSER_PAD, py, PLUS_D, PLUS_D, pal().line, PLUS_D / 2.0);
    p.glyph(&mut app.budget, Glyph::Plus, COMPOSER_PAD + 7.0, py + 7.0, 16.0, 16.0, pal().dim, 0.0);
    p.cursor(0.0, 0.0, PLUS_RIGHT, h, if enabled { Cursor::Pointer } else { Cursor::Default });
    if !app.dock { p.cursor(0.0, 0.0, GRIP_OUT, h, Cursor::ColumnResize); }
    p.finish()
}

/// "📎 name · size" for each file waiting to be sent.
fn chip_labels(app: &App) -> Vec<String> {
    app.draft.attachments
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
    let text = &app.draft.editor.text;
    let (row, byte) = edit::caret(&rows, text, app.draft.editor.cursor);
    let off = u16::from(!app.draft.attachments.is_empty());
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
    if app.files.is_some() {
        return vec![("↑↓", "move"), ("⏎", "open or send"), ("space", "choose"), ("⌫", "up"), ("esc", "cancel")];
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
    app.cards.clear();
    app.audio_hits.clear();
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
            Block::Attachment { label, audio: true, id, .. } => {
                let time = match app.audio.as_ref().filter(|a| a.id == *id && !a.ended) {
                    Some(a) => format!("{} / {}", crate::audio::clock(a.pos), crate::audio::clock(a.duration)),
                    None if app.audio_wanted == Some(*id) => "Loading…".into(),
                    None => "Play".into(),
                };
                (0, vec![format!("{label} · {time}")])
            }
            Block::Attachment { label, .. } => (0, vec![label.clone()]),
            Block::Note(t, ..) => (0, vec![t.clone()]),
            Block::Link { link, .. } => {
                let title = if link.title.is_empty() { link.url.clone() } else { link.title.clone() };
                (0, vec![format!("{} {title} · {}", if link.video { "▶" } else { "🔗" }, link.site)])
            }
            Block::Quote { who, text, .. } => {
                (0, vec![if who.is_empty() { format!("↪ {text}") } else { format!("↪ {who}: {text}") }])
            }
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
                Block::Attachment { id, mine, indent, image, video, audio, .. } => {
                    let playing = app.audio.as_ref().is_some_and(|a| a.id == *id && !a.ended && !a.paused);
                    let icon = if *audio { if playing { "❚❚" } else { "♪" } } else if *video { "▶" } else if *image { "▣" } else { "▤" };
                    let label = format!("{icon} {line}");
                    let label = truncate(&label, max_bubble as usize);
                    let lw = width(&label) as u16 + 2;
                    let ax = if *mine { w.saturating_sub(lw + 4) } else { 2 + if *indent { 3 } else { 0 } };
                    if *image && *id > 0 {
                        app.hits.push((*id, *video, [f32::from(ax), f32::from(row), f32::from(lw + 2), 1.0]));
                    }
                    if *audio {
                        let r = [f32::from(ax), f32::from(row), f32::from(lw + 2), 1.0];
                        app.audio_hits.push((*id, r, [0.0; 4]));
                    }
                    c.put(ax, row, "▐", pal().surface, None, false);
                    c.bg(ax + 1, row, lw, pal().surface);
                    c.put(ax + 2, row, &label, pal().muted, None, false);
                    c.put(ax + 1 + lw, row, "▌", pal().surface, None, false);
                }
                Block::Link { guid, link, mine, indent, .. } => {
                    let label = truncate(line, max_bubble as usize);
                    let lw = width(&label) as u16 + 2;
                    let ax = if *mine { w.saturating_sub(lw + 4) } else { 2 + if *indent { 3 } else { 0 } };
                    let play = link.video.then_some(link.image).flatten();
                    app.cards.push((guid.clone(), [f32::from(ax), f32::from(row), f32::from(lw + 2), 1.0], link.url.clone(), play));
                    c.put(ax, row, "▐", pal().surface, None, false);
                    c.bg(ax + 1, row, lw, pal().surface);
                    c.put(ax + 2, row, &label, pal().ink, None, false);
                    c.put(ax + 1 + lw, row, "▌", pal().surface, None, false);
                }
                Block::Quote { mine, indent, .. } => {
                    let label = truncate(line, max_bubble as usize);
                    if *mine {
                        c.right(w.saturating_sub(4), row, &label, pal().dim, None, false);
                    } else {
                        c.put(3 + if *indent { 3 } else { 0 }, row, &label, pal().dim, None, false);
                    }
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
