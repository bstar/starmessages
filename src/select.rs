//! Selecting text in a bubble and clicking its links. Drag across a bubble's
//! text to select it, as in Messages (one bubble at a time); letting go copies
//! the selection. A click on a link opens it in this computer's browser, or
//! copies it where the terminal cannot open links.
use crate::app::App;
use starcore::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use starcore::terminal_graphics::text::ui_sans_width;
use std::ops::Range;

/// A bubble's text as drawn, in the thread's logical coordinates.
#[derive(Clone, Debug)]
pub struct TextHit {
    pub guid: String,
    pub text: String,
    /// Each drawn line: where its text starts (x, y, width, height) and the
    /// bytes of `text` it shows.
    pub lines: Vec<([f32; 4], Range<usize>)>,
    /// Font size in physical pixels, the surface scale and weight, to measure
    /// the text as it is drawn.
    pub px: f32,
    pub k: f32,
    pub bold: bool,
    /// Lines above this sit under the header and take no clicks.
    pub clip_top: f32,
}

impl TextHit {
    /// The logical width of `text[range]`.
    pub fn width(&self, range: Range<usize>) -> f32 {
        ui_sans_width(&self.text[range], self.px, self.bold) / self.k.max(0.1)
    }
    fn on_text(&self, x: f32, y: f32) -> bool {
        y >= self.clip_top
            && self.lines.iter().any(|([lx, ly, _, lh], r)| {
                y >= *ly && y < ly + lh && x >= lx - 4.0 && x < lx + self.width(r.clone()) + 4.0
            })
    }
    /// The byte offset nearest a point; above or below the text, its start or
    /// end.
    pub fn offset(&self, x: f32, y: f32) -> usize {
        let (Some(first), Some(last)) = (self.lines.first(), self.lines.last()) else {
            return 0;
        };
        if y < first.0[1] {
            return first.1.start;
        }
        if y >= last.0[1] + last.0[3] {
            return last.1.end;
        }
        let ([lx, ..], range) = self
            .lines
            .iter()
            .find(|([_, ly, _, lh], _)| y < ly + lh)
            .unwrap_or(last);
        let mut best = range.start;
        let mut prev = 0.0;
        for (i, c) in self.text[range.clone()].char_indices() {
            let end = range.start + i + c.len_utf8();
            let w = self.width(range.start..end);
            if x - lx < (prev + w) / 2.0 {
                return best;
            }
            best = end;
            prev = w;
        }
        best
    }
}

/// A selection in one bubble: byte offsets into its text.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub guid: String,
    pub anchor: usize,
    pub head: usize,
    /// The button is down and the selection follows the pointer.
    pub pressed: bool,
    /// The link under the press, opened if the button comes up on it unmoved.
    pub link: Option<String>,
}

impl Selection {
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
}

/// Web links in `text`: their bytes and the URL each opens.
pub fn links(text: &str) -> Vec<(Range<usize>, String)> {
    let mut out = vec![];
    let mut at = 0;
    for word in text.split(|c: char| c.is_whitespace()) {
        let start = at;
        at += word.len() + text[start + word.len()..].chars().next().map_or(0, char::len_utf8);
        // Leading brackets and quotes are not part of a link.
        let lead = word.len() - word.trim_start_matches(['(', '[', '<', '"', '\'']).len();
        let body = &word[lead..];
        let lower = body.to_ascii_lowercase();
        let www = lower.starts_with("www.");
        if !(lower.starts_with("http://") || lower.starts_with("https://") || www) {
            continue;
        }
        let mut end = body.len();
        loop {
            let s = &body[..end];
            let Some(c) = s.chars().last() else { break };
            let unbalanced = |open: char, close: char| c == close && s.matches(open).count() < s.matches(close).count();
            if matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\'' | '>')
                || unbalanced('(', ')')
                || unbalanced('[', ']')
            {
                end -= c.len_utf8();
            } else {
                break;
            }
        }
        let shown = &body[..end];
        let url = if www { format!("https://{shown}") } else { shown.to_string() };
        if let Some(url) = starcore::terminal_graphics::frontend_actions::web_url(&url) {
            out.push((start + lead..start + lead + end, url));
        }
    }
    out
}

fn inside(r: &[f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

impl App {
    /// Presses, drags and releases over bubble text. True when handled; a
    /// press passes through so the thread still takes focus.
    pub fn select_mouse(&mut self, ev: MouseEvent) -> bool {
        if !self.graphical || self.viewer.is_some() {
            return false;
        }
        let at = self.thread_point(ev.column, ev.row);
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let hit = at.and_then(|(x, y)| {
                    let t = self.texts.iter().rev().find(|t| t.on_text(x, y))?;
                    let offset = t.offset(x, y);
                    let link = self.link_hits.iter().find(|(g, r, _)| *g == t.guid && inside(r, x, y)).map(|l| l.2.clone());
                    Some((t.guid.clone(), offset, link))
                });
                let had = self.selection.take().is_some_and(|s| !s.range().is_empty());
                if let Some((guid, offset, link)) = hit {
                    self.selection = Some(Selection { guid, anchor: offset, head: offset, pressed: true, link });
                }
                if had {
                    self.touch();
                }
                false
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                let Some(sel) = self.selection.as_ref().filter(|s| s.pressed) else {
                    return false;
                };
                // Past the thread's edges the selection runs to its ends.
                let (x, y) = self.thread_point_clamped(ev.column, ev.row);
                let Some(head) = self.texts.iter().find(|t| t.guid == sel.guid).map(|t| t.offset(x, y)) else {
                    return true;
                };
                if let Some(sel) = self.selection.as_mut() {
                    if head != sel.head {
                        sel.head = head;
                        sel.link = None;
                        self.touch();
                    }
                }
                true
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let Some(sel) = self.selection.as_mut().filter(|s| s.pressed) else {
                    return false;
                };
                sel.pressed = false;
                let sel = sel.clone();
                if !sel.range().is_empty() {
                    if let Some(text) = self.selected_text() {
                        self.outbox.push(text);
                        self.status = "Copied".into();
                    }
                } else {
                    self.selection = None;
                    let released_on = at.and_then(|(x, y)| {
                        self.link_hits.iter().find(|(g, r, _)| *g == sel.guid && inside(r, x, y)).map(|l| l.2.clone())
                    });
                    if let Some(url) = sel.link.filter(|u| released_on.as_ref() == Some(u)) {
                        self.open_link(&url);
                    }
                }
                self.touch();
                true
            }
            _ => false,
        }
    }

    /// The selected text, if any.
    pub fn selected_text(&self) -> Option<String> {
        let sel = self.selection.as_ref()?;
        let t = self.texts.iter().find(|t| t.guid == sel.guid)?;
        let text = t.text.get(sel.range())?;
        (!text.is_empty()).then(|| text.to_string())
    }

    /// Open a link on this computer, or copy it when the terminal cannot.
    pub fn open_link(&mut self, url: &str) {
        match self.browser.open_url(url) {
            Ok(_) => self.status = "Opening link…".into(),
            Err(e) => {
                self.outbox.push(url.to_string());
                self.status = format!("{e}; link copied");
            }
        }
    }

    /// The terminal's answer to a link request: only failures are shown.
    pub fn link_opened(&mut self, reply: starcore::terminal_graphics::frontend_actions::ToHost) -> bool {
        match self.browser.receive(reply) {
            Some(Err(e)) => self.status = e.to_string(),
            Some(Ok(())) => self.status.clear(),
            None => return false,
        }
        self.touch();
        true
    }

    /// A frame point in the thread's logical coordinates.
    fn thread_point(&self, x: u16, y: u16) -> Option<(f32, f32)> {
        let [ax, ay, aw, ah] = self.thread_area?;
        (x >= ax && y >= ay && x < ax + aw && y < ay + ah).then(|| self.thread_point_clamped(x, y))
    }
    fn thread_point_clamped(&self, x: u16, y: u16) -> (f32, f32) {
        let [ax, ay, ..] = self.thread_area.unwrap_or_default();
        let k = self.scale.max(0.1);
        ((f32::from(x) - f32::from(ax)) / k, (f32::from(y) - f32::from(ay)) / k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(text: &str) -> Vec<(&str, String)> {
        links(text).into_iter().map(|(r, u)| (&text[r], u)).collect()
    }

    #[test]
    fn finds_links_without_their_punctuation() {
        assert_eq!(
            urls("see https://example.org/a?b=1. and (www.example.com/x_(y)) ok"),
            vec![
                ("https://example.org/a?b=1", "https://example.org/a?b=1".to_string()),
                ("www.example.com/x_(y)", "https://www.example.com/x_(y)".to_string()),
            ]
        );
        assert!(urls("ftp://example.org file:///etc/passwd http:// plain.words").is_empty());
    }

    #[test]
    fn link_offsets_survive_wide_characters() {
        let text = "café 👋\nhttps://x.example/é";
        let found = links(text);
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].0.clone()], "https://x.example/é");
    }

    fn hit(text: &str, lines: Vec<Range<usize>>) -> TextHit {
        TextHit {
            guid: "g".into(),
            text: text.into(),
            lines: lines.into_iter().enumerate().map(|(i, r)| ([10.0, 10.0 + i as f32 * 18.0, 200.0, 18.0], r)).collect(),
            px: 13.0,
            k: 1.0,
            bold: false,
            clip_top: 0.0,
        }
    }

    #[test]
    fn offsets_follow_the_drawn_text() {
        let t = hit("hello world again", vec![0..11, 12..17]);
        assert_eq!(t.offset(0.0, 12.0), 0);
        assert_eq!(t.offset(500.0, 12.0), 11);
        assert_eq!(t.offset(0.0, 30.0), 12);
        assert_eq!(t.offset(0.0, 0.0), 0);
        assert_eq!(t.offset(0.0, 100.0), 17);
        let mid = t.offset(10.0 + t.width(0..5), 12.0);
        assert_eq!(mid, 5);
    }

    fn mouse(app: &mut App, kind: MouseEventKind, x: u16, y: u16) -> bool {
        app.mouse(MouseEvent { kind, column: x, row: y, modifiers: starcore::crossterm::event::KeyModifiers::NONE })
    }

    #[test]
    fn drag_copies_and_a_click_opens_the_link() {
        let mut app = App::new(None);
        app.graphical = true;
        app.scale = 1.0;
        // As drawing would leave them: the thread at (300, 0), one bubble.
        app.thread_area = Some([300, 0, 800, 600]);
        let text = "menu at https://ramen.example.com/menu";
        app.texts = vec![hit(text, vec![0..7, 8..text.len()])];
        app.link_hits = vec![("g".into(), [10.0, 28.0, 150.0, 18.0], "https://ramen.example.com/menu".into())];

        // Drag across the first line: letting go copies it.
        assert!(!mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 310, 12));
        assert!(mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 900, 12));
        assert!(mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 900, 12));
        assert_eq!(app.outbox, vec!["menu at".to_string()]);
        assert!(app.selection.is_some());

        // A click elsewhere clears it; a click on the link opens it.
        app.outbox.clear();
        app.browser.set_available(true);
        assert!(!mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 330, 35));
        assert!(app.selection.as_ref().is_some_and(|s| s.range().is_empty()));
        assert!(mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 331, 35));
        assert!(app.selection.is_none() && app.outbox.is_empty());
        let opened = app.take_effects().into_iter().any(|m| {
            matches!(m, starcore::terminal_graphics::protocol::ServerMessage::FrontendAction {
                message: starcore::terminal_graphics::frontend_actions::ToClient::OpenUrl { ref url, .. },
            } if url == "https://ramen.example.com/menu")
        });
        assert!(opened);

        // Where the terminal cannot open links, the click copies it.
        app.browser.set_available(false);
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 330, 35);
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 330, 35);
        assert_eq!(app.outbox, vec!["https://ramen.example.com/menu".to_string()]);
    }
}
