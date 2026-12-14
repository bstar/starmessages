//! Reactions and emoji, the way Messages offers them: double-click a bubble
//! for the tapback bar, right-click for the bar and a menu, and the composer's
//! smiley for the emoji picker, which also picks a custom reaction.
use crate::model::{React, Tapback};
use emojis::{Emoji, Group, SkinTone};

/// A bubble as drawn, in the thread's logical coordinates.
#[derive(Clone, Debug)]
pub struct BubbleHit {
    pub guid: String,
    pub rect: [f32; 4],
}

/// The tapback bar is open over one message.
#[derive(Clone, Debug)]
pub struct Tapbar {
    pub guid: String,
    /// Opened with a right-click: a menu shows under the bubble too.
    pub menu: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    React(React),
    /// The bar's "+": pick any emoji as the reaction.
    More,
    Copy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Composer,
    React(String),
}

#[derive(Clone, Debug)]
pub struct Picker {
    pub target: Target,
    pub query: String,
    pub group: usize,
    /// First visible row of the grid.
    pub scroll: usize,
}

impl Picker {
    pub fn new(target: Target) -> Self {
        Self { target, query: String::new(), group: 0, scroll: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Group(usize),
    Emoji(&'static str),
}

/// Picker tabs: each group and the emoji that stands for it.
pub const GROUPS: [(Group, &str, &str); 9] = [
    (Group::SmileysAndEmotion, "😀", "Smileys & Emotion"),
    (Group::PeopleAndBody, "👋", "People & Body"),
    (Group::AnimalsAndNature, "🐻", "Animals & Nature"),
    (Group::FoodAndDrink, "🍔", "Food & Drink"),
    (Group::TravelAndPlaces, "🚗", "Travel & Places"),
    (Group::Activities, "⚽", "Activities"),
    (Group::Objects, "💡", "Objects"),
    (Group::Symbols, "🔣", "Symbols"),
    (Group::Flags, "🏁", "Flags"),
];

/// Newer emoji than the installed color font draws show as boxes.
fn drawable(e: &Emoji) -> bool {
    let v = e.unicode_version();
    (v.major(), v.minor()) <= (16, 0) && e.skin_tone().is_none_or(|t| t == SkinTone::Default)
}

/// What the picker shows: a search across every name and shortcode, or one
/// group.
pub fn listed(p: &Picker) -> Vec<&'static Emoji> {
    let q = p.query.trim().to_lowercase();
    if q.is_empty() {
        let group = GROUPS[p.group.min(GROUPS.len() - 1)].0;
        return group.emojis().filter(|e| drawable(e)).collect();
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut hits: Vec<(usize, &'static Emoji)> = emojis::iter()
        .filter(|e| drawable(e))
        .filter_map(|e| {
            let name = e.name().to_lowercase();
            let codes: Vec<&str> = e.shortcodes().collect();
            let all = words.iter().all(|w| name.contains(w) || codes.iter().any(|c| c.contains(w)));
            if !all {
                return None;
            }
            // Whole-word and prefix matches first.
            let rank = if name == q || codes.contains(&q.as_str()) {
                0
            } else if name.split_whitespace().any(|n| n.starts_with(words[0])) {
                1
            } else {
                2
            };
            Some((rank, e))
        })
        .collect();
    hits.sort_by_key(|(r, _)| *r);
    hits.into_iter().map(|(_, e)| e).collect()
}

/// The bar's choices in order.
pub fn bar() -> Vec<Slot> {
    let mut v: Vec<Slot> = Tapback::CLASSIC.iter().map(|t| Slot::React(React::Tap(*t))).collect();
    v.push(Slot::More);
    v
}


use crate::app::App;
use crate::model::Message;
use starcore::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::time::{Duration, Instant};

const DOUBLE_CLICK: Duration = Duration::from_millis(450);

fn inside(r: &[f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

impl App {
    /// A frame point in an area's logical coordinates, if it is inside.
    fn local(&self, area: Option<[u16; 4]>, x: u16, y: u16) -> Option<(f32, f32)> {
        let [ax, ay, aw, ah] = area?;
        if x < ax || y < ay || x >= ax + aw || y >= ay + ah {
            return None;
        }
        let k = if self.graphical { self.scale.max(0.1) } else { 1.0 };
        Some((f32::from(x - ax) / k, f32::from(y - ay) / k))
    }

    fn bubble_at(&self, x: f32, y: f32) -> Option<String> {
        self.bubbles.iter().rev().find(|b| inside(&b.rect, x, y)).map(|b| b.guid.clone())
    }

    /// Clicks for the tapback bar, its menu and the emoji picker, and the
    /// double- and right-clicks that open them. True when handled.
    pub fn reaction_mouse(&mut self, ev: MouseEvent) -> bool {
        if !self.graphical || self.viewer.is_some() {
            return false;
        }
        let in_thread = self.local(self.thread_area, ev.column, ev.row);
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if self.picker.is_some() {
                    if let Some((x, y)) = in_thread {
                        if let Some(slot) = self.pick_slots.iter().find(|(_, r)| inside(r, x, y)).map(|s| s.0.clone()) {
                            self.pick(slot);
                            return true;
                        }
                        if inside(&self.picker_rect, x, y) {
                            return true;
                        }
                    }
                    // Anywhere else closes it; the smiley's own click would reopen it.
                    self.picker = None;
                    self.touch();
                    return true;
                }
                if self.tapbar.is_some() {
                    if let Some((x, y)) = in_thread {
                        if let Some(slot) = self.tap_slots.iter().find(|(_, r)| inside(r, x, y)).map(|s| s.0.clone()) {
                            self.choose(slot);
                            return true;
                        }
                    }
                    self.tapbar = None;
                    self.touch();
                    return true;
                }
                let Some((x, y)) = in_thread else {
                    return false;
                };
                let Some(guid) = self.bubble_at(x, y) else {
                    self.last_click = None;
                    return false;
                };
                let now = Instant::now();
                match self.last_click.take() {
                    Some((at, g)) if g == guid && now.duration_since(at) < DOUBLE_CLICK => {
                        self.open_tapbar(guid, false);
                        true
                    }
                    _ => {
                        self.last_click = Some((now, guid));
                        false
                    }
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                let Some((x, y)) = in_thread else {
                    return false;
                };
                self.picker = None;
                match self.bubble_at(x, y) {
                    Some(guid) => self.open_tapbar(guid, true),
                    None => {
                        self.tapbar = None;
                        self.touch();
                    }
                }
                true
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown if self.picker.is_some() => {
                let Some((x, y)) = in_thread else {
                    return false;
                };
                if !inside(&self.picker_rect, x, y) {
                    return false;
                }
                let (rows, visible) = self.picker_rows;
                if let Some(p) = self.picker.as_mut() {
                    p.scroll = if ev.kind == MouseEventKind::ScrollUp {
                        p.scroll.saturating_sub(1)
                    } else {
                        (p.scroll + 1).min(rows.saturating_sub(visible))
                    };
                }
                self.touch();
                true
            }
            _ => false,
        }
    }

    /// Typing searches the open picker; Esc closes; 1-6 pick a tapback.
    pub fn reaction_key(&mut self, key: KeyEvent) -> bool {
        let plain = !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if let Some(p) = self.picker.as_mut() {
            match key.code {
                KeyCode::Esc => self.picker = None,
                KeyCode::Backspace => {
                    p.query.pop();
                    p.scroll = 0;
                }
                KeyCode::Enter => {
                    if let Some(e) = listed(p).first() {
                        self.pick(Pick::Emoji(e.as_str()));
                    }
                }
                KeyCode::Up => p.scroll = p.scroll.saturating_sub(1),
                KeyCode::Down => p.scroll = (p.scroll + 1).min(self.picker_rows.0.saturating_sub(self.picker_rows.1)),
                KeyCode::Tab => {
                    p.group = (p.group + 1) % GROUPS.len();
                    p.query.clear();
                    p.scroll = 0;
                }
                KeyCode::Char(c) if plain => {
                    p.query.push(c);
                    p.scroll = 0;
                }
                _ => return false,
            }
            self.touch();
            return true;
        }
        if self.tapbar.is_some() {
            match key.code {
                KeyCode::Esc => self.tapbar = None,
                KeyCode::Char(c @ '1'..='6') if plain => {
                    let t = Tapback::CLASSIC[c as usize - '1' as usize];
                    self.choose(Slot::React(React::Tap(t)));
                    return true;
                }
                KeyCode::Char('+') if plain => {
                    self.choose(Slot::More);
                    return true;
                }
                _ => return false,
            }
            self.touch();
            return true;
        }
        false
    }

    pub fn open_tapbar(&mut self, guid: String, menu: bool) {
        self.last_click = None;
        self.picker = None;
        self.tapbar = Some(Tapbar { guid, menu });
        self.touch();
    }

    pub fn toggle_picker(&mut self, target: Target) {
        if self.picker.as_ref().is_some_and(|p| p.target == target) {
            self.picker = None;
        } else {
            self.tapbar = None;
            self.picker = Some(Picker::new(target));
        }
        self.touch();
    }

    fn choose(&mut self, slot: Slot) {
        let Some(bar) = self.tapbar.take() else {
            return;
        };
        match slot {
            Slot::React(r) => self.react(bar.guid, r),
            Slot::More => self.picker = Some(Picker::new(Target::React(bar.guid))),
            Slot::Copy => {
                // The selected part of this bubble, or all of it.
                let selected = self.selection.as_ref().filter(|s| s.guid == bar.guid).and_then(|_| self.selected_text());
                if let Some(text) = selected.or_else(|| self.message(&bar.guid).map(|m| m.text().to_string())) {
                    self.outbox.push(text);
                    self.status = "Copied".into();
                }
            }
        }
        self.touch();
    }

    fn pick(&mut self, pick: Pick) {
        let Some(p) = self.picker.as_mut() else {
            return;
        };
        match pick {
            Pick::Group(g) => {
                p.group = g;
                p.query.clear();
                p.scroll = 0;
            }
            Pick::Emoji(e) => match p.target.clone() {
                Target::Composer => {
                    self.composer.insert(e);
                    self.focus("composer");
                }
                Target::React(guid) => {
                    self.picker = None;
                    self.react(guid, React::Emoji(e.to_string()));
                }
            },
        }
        self.touch();
    }

    pub fn message(&self, guid: &str) -> Option<&Message> {
        self.thread.iter().find(|m| m.guid == guid)
    }

    /// My reaction on a message as it should show now.
    pub fn my_reaction(&self, guid: &str) -> Option<React> {
        if let Some(r) = self.my_reacts.get(guid) {
            return r.clone();
        }
        self.message(guid)?.reactions.iter().find(|r| r.from_me).map(React::of)
    }

    /// Choosing the reaction already there takes it away, as in Messages.
    pub fn react(&mut self, guid: String, r: React) {
        let Some(convo) = self.open_convo() else {
            return;
        };
        let target = crate::mac::Target::Chat(convo.send_guid.clone());
        let text = self.message(&guid).map(|m| m.text().to_string()).unwrap_or_default();
        let current = self.my_reaction(&guid);
        let remove = current.as_ref() == Some(&r);
        self.my_reacts.insert(guid.clone(), (!remove).then(|| r.clone()));
        self.send_request(crate::worker::Request::React { target, guid, text, react: r, remove });
        self.touch();
    }

    /// Forget optimistic reactions once chat.db agrees.
    pub fn settle_reactions(&mut self) {
        let real: Vec<(String, Option<React>)> = self
            .my_reacts
            .keys()
            .map(|g| (g.clone(), self.message(g).and_then(|m| m.reactions.iter().find(|r| r.from_me).map(React::of))))
            .collect();
        for (g, now) in real {
            if self.my_reacts.get(&g) == Some(&now) {
                self.my_reacts.remove(&g);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_by_name_and_shortcode() {
        let mut p = Picker::new(Target::Composer);
        p.query = "thumbs up".into();
        assert_eq!(listed(&p).first().map(|e| e.as_str()), Some("👍"));
        p.query = "tada".into();
        assert!(listed(&p).iter().any(|e| e.as_str() == "🎉"));
        p.query = String::new();
        assert!(listed(&p).len() > 50);
        assert_eq!(bar().len(), 7);
    }
}

#[cfg(test)]
mod flow {
    use super::*;
    use crate::model::Tapback;
    use starcore::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    fn wait(app: &mut App, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(app) && Instant::now() < deadline {
            app.tick();
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn click(app: &mut App, kind: MouseEventKind, x: u16, y: u16) -> bool {
        app.reaction_mouse(MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE })
    }

    #[test]
    fn double_click_tapback_then_take_it_back() {
        let mut app = App::new(None);
        app.settle();
        app.open_first();
        app.graphical = true;
        app.scale = 1.0;
        let m = app.thread.iter().rev().find(|m| !m.from_me && !m.text().is_empty()).unwrap().clone();
        // As drawing would leave them: the thread at (300, 0), one bubble.
        app.thread_area = Some([300, 0, 800, 600]);
        app.bubbles = vec![BubbleHit { guid: m.guid.clone(), rect: [20.0, 100.0, 200.0, 30.0] }];
        assert!(!click(&mut app, MouseEventKind::Down(MouseButton::Left), 350, 110));
        assert!(click(&mut app, MouseEventKind::Down(MouseButton::Left), 351, 111));
        assert!(app.tapbar.as_ref().is_some_and(|t| !t.menu && t.guid == m.guid));

        app.intercept(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert!(app.tapbar.is_none());
        assert_eq!(app.my_reaction(&m.guid), Some(React::Tap(Tapback::Love)));
        let mine = |app: &App| app.message(&m.guid).is_some_and(|x| x.reactions.iter().any(|r| r.from_me));
        wait(&mut app, |a| mine(a) && a.my_reacts.is_empty());
        assert!(mine(&app), "the demo wrote the tapback row");

        // Right-click opens the bar and menu; the same tapback takes it back.
        assert!(click(&mut app, MouseEventKind::Down(MouseButton::Right), 360, 115));
        assert!(app.tapbar.as_ref().is_some_and(|t| t.menu));
        app.intercept(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE));
        assert_eq!(app.my_reaction(&m.guid), None);
        wait(&mut app, |a| !mine(a) && a.my_reacts.is_empty());
        assert!(!mine(&app));

        // "+" then a picked emoji reacts with it.
        app.open_tapbar(m.guid.clone(), false);
        app.intercept(KeyEvent::new(KeyCode::Char('+'), KeyModifiers::NONE));
        assert!(app.picker.as_ref().is_some_and(|p| p.target == Target::React(m.guid.clone())));
        for c in "tada".chars() {
            app.intercept(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        app.intercept(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(app.picker.is_none());
        wait(&mut app, |a| a.my_reacts.is_empty());
        assert_eq!(app.my_reaction(&m.guid), Some(React::Emoji("🎉".into())));
    }

    #[test]
    fn picker_inserts_into_the_composer() {
        let mut app = App::new(None);
        app.settle();
        app.open_first();
        app.toggle_picker(Target::Composer);
        for c in "thumbs up".chars() {
            app.intercept(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
        }
        app.intercept(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert_eq!(app.composer.text, "👍");
        assert!(app.picker.is_some(), "stays open for more");
        app.intercept(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.picker.is_none());
    }
}
