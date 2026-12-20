//! Right-click menus, as Messages has them: on a message (with Copy Link and
//! Open Link over a link), on a photo or file, on a conversation in the
//! list, and in the message field. Graphics only; the menu is drawn in the
//! pane it opened over (the field's in the thread, just above it).
use starcore::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};

use crate::app::App;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Copy this text: a message, or the selected part of it.
    Copy(String),
    CopyLink(String),
    OpenLink(String),
    /// An attachment: open it in the viewer, copy the picture, or save the
    /// original to ~/Downloads under its name.
    Open(i64),
    /// Play or pause an audio attachment in its bubble.
    Audio(i64),
    CopyImage(i64),
    Save(i64, String),
    /// A conversation in the list, by key.
    OpenConvo(String),
    Pin(String),
    Unpin(String),
    MarkRead(String),
    MarkUnread(String),
    /// The message field.
    CopyField,
    ClearField,
    Paste,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Chats,
    Thread,
}

/// One line of a menu; `None` draws a separator.
#[derive(Clone, Debug)]
pub struct Entry {
    pub label: &'static str,
    pub act: Option<Act>,
}

fn item(label: &'static str, act: Act) -> Entry {
    Entry { label, act: Some(act) }
}
fn line() -> Entry {
    Entry { label: "", act: None }
}

#[derive(Clone, Debug)]
pub struct Menu {
    pub pane: Pane,
    /// Where it was opened, in the pane's logical pixels.
    pub at: (f32, f32),
    pub entries: Vec<Entry>,
    pub hover: Option<usize>,
    /// Set by drawing: the menu and each entry's row.
    pub rect: [f32; 4],
    pub rows: Vec<(usize, [f32; 4])>,
}

pub const WIDTH: f32 = 210.0;
pub const ROW: f32 = 26.0;
pub const GAP: f32 = 9.0;
pub const PAD: f32 = 5.0;

impl Menu {
    pub fn height(&self) -> f32 {
        self.entries.iter().map(|e| if e.act.is_some() { ROW } else { GAP }).sum::<f32>() + 2.0 * PAD
    }
    fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        self.rows
            .iter()
            .find(|(_, [rx, ry, rw, rh])| x >= *rx && x < rx + rw && y >= *ry && y < ry + rh)
            .map(|r| r.0)
    }
    fn step(&mut self, delta: isize) {
        let n = self.entries.len() as isize;
        let mut i = self.hover.map_or(if delta > 0 { -1 } else { n }, |h| h as isize);
        for _ in 0..n {
            i = (i + delta).rem_euclid(n);
            if self.entries[i as usize].act.is_some() {
                self.hover = Some(i as usize);
                return;
            }
        }
    }
}

fn inside(r: &[f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

impl App {
    fn pane_local(&self, pane: Pane, x: u16, y: u16) -> Option<(f32, f32)> {
        let [ax, ay, ..] = match pane {
            Pane::Chats => self.chats_area,
            Pane::Thread => self.thread_area,
        }?;
        let k = self.scale.max(0.1);
        Some(((f32::from(x) - f32::from(ax)) / k, (f32::from(y) - f32::from(ay)) / k))
    }

    /// Mouse events while a menu is open, and the right-clicks that open
    /// one. True when handled.
    pub fn menu_mouse(&mut self, ev: MouseEvent) -> bool {
        if !self.graphical || self.viewer.is_some() {
            return false;
        }
        if let Some(menu) = &self.menu {
            let at = self.pane_local(menu.pane, ev.column, ev.row);
            let row = at.and_then(|(x, y)| menu.row_at(x, y));
            let on_menu = at.is_some_and(|(x, y)| inside(&menu.rect, x, y));
            match ev.kind {
                MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                    if self.menu.as_ref().is_some_and(|m| m.hover != row) {
                        if let Some(m) = &mut self.menu {
                            m.hover = row;
                        }
                        self.touch();
                    }
                    return true;
                }
                MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left) => {
                    // Press and release both act, so a press-drag-release works.
                    if let Some(act) = row.and_then(|i| self.menu.as_ref()?.entries[i].act.clone()) {
                        self.close_menu();
                        self.run(act);
                    } else if !on_menu && ev.kind == MouseEventKind::Down(MouseButton::Left) {
                        self.close_menu();
                    }
                    return true;
                }
                MouseEventKind::Down(MouseButton::Right) if on_menu => return true,
                MouseEventKind::Down(_) => self.close_menu(),
                _ => return on_menu,
            }
        }
        if ev.kind != MouseEventKind::Down(MouseButton::Right) {
            return false;
        }
        self.open_menu_at(ev.column, ev.row)
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.touch();
    }

    /// Open the menu for whatever is under this frame point.
    fn open_menu_at(&mut self, x: u16, y: u16) -> bool {
        let within = |a: Option<[u16; 4]>| a.is_some_and(|[ax, ay, aw, ah]| x >= ax && y >= ay && x < ax + aw && y < ay + ah);
        if within(self.chats_area) {
            let Some((lx, ly)) = self.pane_local(Pane::Chats, x, y) else {
                return false;
            };
            let Some(key) = self.convo_at(lx, ly) else {
                return true;
            };
            let entries = self.convo_entries(&key);
            self.show(Pane::Chats, (lx, ly), entries);
            return true;
        }
        if within(self.composer_area) {
            let Some((lx, _)) = self.pane_local(Pane::Thread, x, y) else {
                return false;
            };
            let empty = self.draft.editor.text.is_empty();
            let mut entries = vec![];
            if !empty {
                entries.push(item("Copy Message", Act::CopyField));
                entries.push(item("Clear Message", Act::ClearField));
            }
            entries.push(item("Paste", Act::Paste));
            entries.push(line());
            entries.push(item("Emoji", Act::Emoji));
            // Drawn in the thread, rising from its bottom edge.
            let bottom = self.thread_area.map_or(0.0, |a| f32::from(a[3]) / self.scale.max(0.1));
            self.show(Pane::Thread, (lx, bottom), entries);
            self.focus("composer");
            return true;
        }
        if !within(self.thread_area) {
            return false;
        }
        let Some((lx, ly)) = self.pane_local(Pane::Thread, x, y) else {
            return false;
        };
        if let Some((id, video)) = self.hits.iter().rev().find(|h| inside(&h.2, lx, ly)).map(|h| (h.0, h.1)) {
            let name = self
                .thread
                .iter()
                .flat_map(|m| m.attachments.iter())
                .find(|a| a.id == id)
                .map(|a| a.name.clone())
                .unwrap_or_default();
            let picture = self.thread.iter().flat_map(|m| m.attachments.iter()).any(|a| a.id == id && a.is_image());
            let mut entries = vec![item(if video { "Play" } else { "Open" }, Act::Open(id))];
            let desktop = std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("SSH_CONNECTION").is_none();
            if picture && !video && desktop {
                entries.push(item("Copy Image", Act::CopyImage(id)));
            }
            entries.push(line());
            entries.push(item("Save to Downloads", Act::Save(id, name)));
            self.tapbar = None;
            self.picker = None;
            self.show(Pane::Thread, (lx, ly), entries);
            return true;
        }
        if let Some(id) = self.audio_hits.iter().find(|h| inside(&h.1, lx, ly)).map(|h| h.0) {
            let name = self
                .thread
                .iter()
                .flat_map(|m| m.attachments.iter())
                .find(|a| a.id == id)
                .map(|a| a.name.clone())
                .unwrap_or_default();
            let playing = self.audio.as_ref().is_some_and(|a| a.id == id && !a.ended && !a.paused);
            let entries = vec![
                item(if playing { "Pause" } else { "Play" }, Act::Audio(id)),
                line(),
                item("Save to Downloads", Act::Save(id, name)),
            ];
            self.tapbar = None;
            self.picker = None;
            self.show(Pane::Thread, (lx, ly), entries);
            return true;
        }
        if let Some((guid, url, play)) = self.cards.iter().rev().find(|c| inside(&c.1, lx, ly)).map(|c| (c.0.clone(), c.2.clone(), c.3)) {
            let mut entries = vec![];
            if let Some(id) = play {
                entries.push(item("Play", Act::Open(id)));
            }
            entries.push(item("Open Link", Act::OpenLink(url.clone())));
            entries.push(item("Copy Link", Act::CopyLink(url)));
            self.open_tapbar(guid);
            self.show(Pane::Thread, (lx, ly), entries);
            return true;
        }
        let Some(guid) = self.bubbles.iter().rev().find(|b| inside(&b.rect, lx, ly)).map(|b| b.guid.clone()) else {
            self.tapbar = None;
            self.touch();
            return true;
        };
        // Copy is for a selection only; the bubble itself has the tapback bar.
        let selected = self.selection.as_ref().filter(|s| s.guid == guid).and_then(|_| self.selected_text());
        let link = self.link_hits.iter().find(|(g, r, _)| *g == guid && inside(r, lx, ly)).map(|l| l.2.clone());
        let mut entries = vec![];
        if let Some(text) = selected {
            entries.push(item("Copy", Act::Copy(text)));
        }
        if let Some(url) = link {
            if !entries.is_empty() {
                entries.push(line());
            }
            entries.push(item("Open Link", Act::OpenLink(url.clone())));
            entries.push(item("Copy Link", Act::CopyLink(url)));
        }
        // The tapback bar shows over the bubble, as in Messages; the menu
        // only when there is something to copy or a link.
        self.open_tapbar(guid);
        if entries.is_empty() {
            self.menu = None;
        } else {
            self.show(Pane::Thread, (lx, ly), entries);
        }
        true
    }

    fn show(&mut self, pane: Pane, at: (f32, f32), entries: Vec<Entry>) {
        self.menu = Some(Menu { pane, at, entries, hover: None, rect: [0.0; 4], rows: vec![] });
        self.touch();
    }

    pub fn convo_entries(&self, key: &str) -> Vec<Entry> {
        let Some(c) = self.convo(key) else {
            return vec![];
        };
        let k = key.to_string();
        vec![
            item("Open", Act::OpenConvo(k.clone())),
            line(),
            if c.pinned { item("Unpin", Act::Unpin(k.clone())) } else { item("Pin", Act::Pin(k.clone())) },
            if self.unread(c) > 0 { item("Mark as Read", Act::MarkRead(k)) } else { item("Mark as Unread", Act::MarkUnread(k)) },
        ]
    }

    /// Esc closes, the arrows move, Enter chooses. Any other key closes it
    /// and goes on as usual.
    pub fn menu_key(&mut self, key: KeyEvent) -> bool {
        let Some(menu) = &mut self.menu else {
            return false;
        };
        match key.code {
            KeyCode::Up => menu.step(-1),
            KeyCode::Down => menu.step(1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let act = menu.hover.and_then(|i| menu.entries[i].act.clone());
                self.close_menu();
                if let Some(act) = act {
                    self.run(act);
                }
            }
            KeyCode::Esc => {
                self.close_menu();
                self.tapbar = None;
            }
            _ => {
                self.close_menu();
                return false;
            }
        }
        self.touch();
        true
    }

    pub fn run(&mut self, act: Act) {
        match act {
            Act::Copy(text) | Act::CopyLink(text) => {
                self.outbox.push(text);
                self.status = "Copied".into();
            }
            Act::OpenLink(url) => self.open_link(&url),
            Act::Open(id) => self.expand(id),
            Act::Audio(id) => self.toggle_audio(id),
            Act::CopyImage(id) => self.media_job(crate::worker::Media::CopyImage { id }),
            Act::Save(id, name) => self.media_job(crate::worker::Media::Save { id, name }),
            Act::OpenConvo(key) => {
                self.open(&key);
                self.focus("chats");
            }
            Act::Pin(key) => self.set_pin(&key, true),
            Act::Unpin(key) => self.set_pin(&key, false),
            Act::MarkRead(key) => self.set_read(&key, true),
            Act::MarkUnread(key) => self.set_read(&key, false),
            Act::CopyField => {
                self.outbox.push(self.draft.editor.text.clone());
                self.status = "Copied".into();
            }
            Act::ClearField => self.draft.editor.clear(),
            Act::Paste => {
                self.focus("composer");
                self.paste_local();
            }
            Act::Emoji => self.toggle_picker(crate::react::Target::Composer),
        }
        self.touch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starcore::crossterm::event::KeyModifiers;

    fn press(app: &mut App, button: MouseButton, x: u16, y: u16) -> bool {
        app.menu_mouse(MouseEvent { kind: MouseEventKind::Down(button), column: x, row: y, modifiers: KeyModifiers::NONE })
    }

    #[test]
    fn a_conversation_menu_pins_and_marks_unread() {
        let mut app = crate::app::tests::demo();
        app.graphical = true;
        app.scale = 1.0;
        app.chats_area = Some([0, 0, 300, 800]);
        app.thread_area = Some([300, 0, 800, 700]);
        let key = app.convos.iter().find(|c| !c.pinned).unwrap().key.clone();
        let entries = app.convo_entries(&key);
        assert!(entries.iter().any(|e| e.act == Some(Act::Pin(key.clone()))));
        app.run(Act::Pin(key.clone()));
        assert!(app.convo(&key).unwrap().pinned);
        app.run(Act::Unpin(key.clone()));
        assert!(!app.convo(&key).unwrap().pinned);
        app.run(Act::MarkUnread(key.clone()));
        assert_eq!(app.unread(app.convo(&key).unwrap()), 1);
        app.run(Act::MarkRead(key.clone()));
        assert_eq!(app.unread(app.convo(&key).unwrap()), 0);
        // A right-click on empty list space opens nothing.
        assert!(press(&mut app, MouseButton::Right, 100, 790));
        assert!(app.menu.is_none());
    }

    #[test]
    fn arrows_skip_separators() {
        let mut m = Menu {
            pane: Pane::Chats,
            at: (0.0, 0.0),
            entries: vec![item("Open", Act::Emoji), line(), item("Pin", Act::Paste)],
            hover: None,
            rect: [0.0; 4],
            rows: vec![],
        };
        m.step(1);
        assert_eq!(m.hover, Some(0));
        m.step(1);
        assert_eq!(m.hover, Some(2));
        m.step(1);
        assert_eq!(m.hover, Some(0));
    }
}
