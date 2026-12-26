//! Interface state, commands and the CORE view tree. Drawing lives in
//! `draw`; the Mac connection lives in `worker`.
use crate::edit::{self, Editor};
use crate::mac::Target;
use crate::model::{self, Body, Contacts, Convo, Message};
use crate::worker::{self, Full, Media, Request, Update, STEPS};
use starcore::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use starcore::ui::{
    command::{self, Command},
    Column, Event, Heading, Id, Item, Node, Size, View, Widget,
};
use starcore::image::RgbaImage;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;

#[derive(Clone, Debug, Default)]
pub struct Step {
    pub done: bool,
    pub active: bool,
    pub detail: String,
}

pub enum Img {
    Loading,
    Ready(Arc<RgbaImage>),
    Failed(String),
}

/// A preview encoded as an immutable CORE skin asset.
pub struct Skin {
    pub asset: String,
    pub png: String,
    pub size: [u16; 2],
}

/// Skin assets live for a whole frontend connection and the frontend drops
/// the connection if they exceed its budget, so the app keeps well inside it.
#[derive(Default)]
pub struct SkinBudget {
    sent: HashSet<String>,
    encoded: usize,
    retained: usize,
}
impl SkinBudget {
    const COUNT: usize = 400;
    const ENCODED: usize = 6_500_000;
    const RETAINED: usize = 26_000_000;
    pub fn admit(&mut self, skin: &Skin) -> bool {
        if self.sent.contains(&skin.asset) {
            return true;
        }
        let retained = skin.png.len() + usize::from(skin.size[0]) * usize::from(skin.size[1]) * 4;
        if self.sent.len() >= Self::COUNT
            || self.encoded + skin.png.len() > Self::ENCODED
            || self.retained + retained > Self::RETAINED
        {
            return false;
        }
        self.sent.insert(skin.asset.clone());
        self.encoded += skin.png.len();
        self.retained += retained;
        true
    }
}

pub enum FullImg {
    Loading,
    Ready(Full),
    Failed(String),
}

/// One photo or video in the open conversation, for the viewer.
#[derive(Clone)]
pub struct Shot {
    pub id: i64,
    pub video: bool,
    /// A link's video: `id` is its preview picture, the video comes from here.
    pub link: Option<String>,
    pub name: String,
    pub from: String,
    pub date: i64,
}

/// A video playing in the viewer, through CORE's media host: the frontend
/// decodes it and fills the scene image `image()` names.
pub struct Playing {
    pub id: i64,
    pub host: starcore::terminal_graphics::media::Host,
}
impl Playing {
    pub fn image(&self) -> String {
        format!("video-{}-{}", self.host.session, self.host.generation)
    }
}

pub struct Viewer {
    pub items: Vec<Shot>,
    pub index: usize,
}
impl Viewer {
    pub fn current(&self) -> &Shot {
        &self.items[self.index]
    }
}

/// Conversation list width, in layout columns.
pub const SIDEBAR_DEFAULT: u16 = 38;
const SIDEBAR_MIN: u16 = 26;

pub struct Pending {
    pub local: u64,
    pub key: String,
    pub text: String,
    pub date: i64,
    pub failed: bool,
    /// Names of the files sent with it.
    pub files: Vec<String>,
}

/// How long a note stays in the footer.
const STATUS_FOR: std::time::Duration = std::time::Duration::from_secs(8);

#[derive(PartialEq, Eq, Hash)]
enum DraftKey {
    Chat(String),
    // Keep the exact address until Messages creates a conversation.
    New(String),
}

#[derive(Default)]
pub struct Draft {
    pub editor: Editor,
    pub attachments: Vec<crate::attach::Outgoing>,
    // A fresh identity after send/cancel, even for the same recipient.
    id: u64,
}

type PasteResult = Result<Vec<(String, Vec<u8>)>, String>;

struct PasteTarget {
    draft: u64,
    field: String,
    files: bool,
}

pub struct App {
    tx: Sender<Request>,
    previews: Sender<Media>,
    media: Sender<Media>,
    rx: Receiver<Update>,
    /// Large pictures for the viewer, by attachment.
    pub full: HashMap<i64, FullImg>,
    /// Clickable photos and videos in the thread: id, video, node-relative box.
    pub hits: Vec<(i64, bool, [f32; 4])>,
    /// Text bubbles as drawn, for double- and right-clicks.
    pub bubbles: Vec<crate::react::BubbleHit>,
    /// Bubble text and links as drawn, and the text selected in one bubble.
    pub texts: Vec<crate::select::TextHit>,
    pub link_hits: Vec<(String, [f32; 4], String)>,
    /// Link preview cards as drawn: message guid, rect, URL, and the
    /// preview picture when the link has a video to play.
    pub cards: Vec<(String, [f32; 4], String, Option<i64>)>,
    pub selection: Option<crate::select::Selection>,
    /// Links opened in this computer's browser, when the terminal can.
    pub browser: starcore::terminal_graphics::frontend_actions::Requests,
    /// The tapback bar, its choices as drawn, and the emoji picker.
    pub tapbar: Option<crate::react::Tapbar>,
    pub tap_slots: Vec<(crate::react::Slot, [f32; 4])>,
    pub picker: Option<crate::react::Picker>,
    pub pick_slots: Vec<(crate::react::Pick, [f32; 4])>,
    pub picker_rect: [f32; 4],
    /// Grid rows the picker shows, so scrolling stops at the end.
    pub picker_rows: (usize, usize),
    /// My reactions sent but not yet in chat.db: None is a removal.
    pub my_reacts: HashMap<String, Option<crate::model::React>>,
    pub last_click: Option<(Instant, String)>,
    /// The thread and composer placements, in frame units.
    pub thread_area: Option<[u16; 4]>,
    pub composer_area: Option<[u16; 4]>,
    /// Frontend effects waiting to go out, such as copying to the clipboard.
    pub outbox: Vec<String>,
    pub viewer: Option<Viewer>,
    /// Where the viewer's picture goes, in its surface's physical pixels.
    pub viewer_box: [f32; 4],
    /// The video playing in the viewer, and the one being downloaded for it.
    pub video: Option<Playing>,
    video_wanted: Option<i64>,
    /// The audio attachment playing in its bubble, and one being fetched.
    pub audio: Option<crate::audio::Player>,
    pub audio_wanted: Option<i64>,
    /// Audio players as drawn: attachment, the whole player, its bar.
    pub audio_hits: Vec<(i64, [f32; 4], [f32; 4])>,
    video_seq: u64,
    /// The frontend can decode video, and reads this machine's files itself.
    pub can_video: bool,
    local_media: bool,
    media_out: Vec<starcore::terminal_graphics::protocol::ServerMessage>,
    pub dock: bool,
    dock_scroll: HashMap<String, u32>,
    dock_send: Option<(u64, [f32; 4])>,
    pub folded: bool,
    pub unread_only: bool,
    pub sidebar_cols: u16,
    /// Light, dark or Kanagawa, kept between runs.
    pub look: crate::draw::Look,
    /// The conversation list's placement (x, y, width, height) and the whole
    /// frame's width, in the frame's own units (pixels or cells).
    pub chats_area: Option<[u16; 4]>,
    /// Where the pane right of the list begins, past the gap between them.
    pub thread_left: u16,
    pub frame_width: u16,
    pub dragging: bool,
    pub images: HashMap<i64, Img>,
    pub skins: HashMap<(i64, u16, u16), Option<Skin>>,
    /// Contact photos by handle key, and their round skins by size.
    pub photos: HashMap<String, Arc<RgbaImage>>,
    pub face_skins: HashMap<(String, u16), Option<Skin>>,
    /// Contact photos have been asked for and not yet arrived.
    pub photos_pending: bool,
    pub budget: SkinBudget,
    pub host: String,
    pub demo: bool,
    pub steps: Vec<Step>,
    /// Whether reactions may drive Messages on the Mac; None until checked.
    pub access: Option<crate::mac::Access>,
    pub connected: bool,
    pub problem: Option<String>,
    pub last_sync: Option<Instant>,
    pub contacts: Contacts,
    pub convos: Vec<Convo>,
    pub visible: Vec<usize>,
    pub selected: Option<String>,
    pub list_top: usize,
    pub list_rows: usize,
    /// The conversations pinned in Messages, as its settings name them.
    pub pins: Vec<String>,
    pub thread_key: Option<String>,
    pub thread: Vec<Message>,
    pub thread_loading: bool,
    pub scroll: u32,
    pub searching: bool,
    pub query: String,
    pub draft: Draft,
    drafts: HashMap<DraftKey, Draft>,
    next_draft: u64,
    resume_new: Option<(String, String)>,
    /// Characters per composer row, from the last draw (sizes the box).
    pub composer_cols: usize,
    /// Native composer: text width and font size, in physical pixels.
    pub composer_fit: Option<(f32, f32)>,
    pub composer_width: u16,
    pub new_mode: bool,
    pub to_field: String,
    pub recipient: Option<(String, String)>,
    pub sugg_sel: usize,
    pub pending: Vec<Pending>,
    /// The Add files picker, while it is open, and where it was last.
    pub files: Option<crate::files::Picker>,
    pub files_dir: Option<PathBuf>,
    pub chip_hits: Vec<[f32; 4]>,
    /// Files dragged over the window, and paste events with their reads.
    pub drops: starcore::terminal_graphics::drop_target::DropTarget,
    pub drop_hover: bool,
    drop_target: Option<u64>,
    paste_offer: Option<PasteTarget>,
    paste_target: Option<PasteTarget>,
    clipboard: starcore::terminal_graphics::clipboard::Paste,
    /// Pasted text read through a paste event, to hand back as a paste.
    pub reinject: Option<String>,
    /// The open right-click menu.
    pub menu: Option<crate::menu::Menu>,
    /// Pins changed in this app, saved in pins.json.
    pin_edits: model::PinEdits,
    local_pastes: Vec<(PasteTarget, Receiver<PasteResult>)>,
    next_local: u64,
    awaiting_new: Option<String>,
    pub status: String,
    /// The status line as last seen, and since when: notes fade after a while.
    status_seen: (String, Instant),
    pub focused: String,
    focus_target: Cell<Option<Id>>,
    pub graphical: bool,
    pub scale: f32,
    pub sidebar_px: [u16; 2],
    pub rev: u64,
    panel_unread: Option<(PathBuf, u64, Option<u32>)>,
    pub help: bool,
    quit: bool,
    seen: HashMap<String, i64>,
    minute: i64,
}

impl App {
    pub fn new(host: Option<String>) -> Self {
        let channels = worker::spawn(host.clone());
        Self::with_channels(host, channels)
    }

    fn with_channels(host: Option<String>, channels: worker::Channels) -> Self {
        let demo = host.is_none();
        let label = host.unwrap_or_else(|| "demo".into());
        Self {
            tx: channels.requests,
            previews: channels.previews,
            media: channels.media,
            rx: channels.updates,
            full: HashMap::new(),
            hits: vec![],
            bubbles: vec![],
            texts: vec![],
            link_hits: vec![],
            cards: vec![],
            selection: None,
            browser: Default::default(),
            tapbar: None,
            tap_slots: vec![],
            picker: None,
            pick_slots: vec![],
            picker_rect: [0.0; 4],
            picker_rows: (0, 0),
            my_reacts: HashMap::new(),
            last_click: None,
            thread_area: None,
            composer_area: None,
            files: None,
            files_dir: None,
            chip_hits: vec![],
            drops: Default::default(),
            drop_hover: false,
            clipboard: Default::default(),
            reinject: None,
            local_pastes: vec![],
            paste_offer: None,
            paste_target: None,
            drop_target: None,
            menu: None,
            pin_edits: if demo { model::PinEdits::default() } else { load_state("pins.json") },
            outbox: vec![],
            viewer: None,
            viewer_box: [0.0; 4],
            video: None,
            video_wanted: None,
            audio: None,
            audio_wanted: None,
            audio_hits: vec![],
            video_seq: 0,
            can_video: false,
            local_media: false,
            media_out: vec![],
            dock: false,
            dock_scroll: HashMap::new(),
            dock_send: None,
            folded: false,
            unread_only: false,
            sidebar_cols: if demo { SIDEBAR_DEFAULT } else { load_sidebar() },
            look: {
                let look = if demo { crate::draw::look() } else { load_look() };
                crate::draw::set_look(look);
                look
            },
            chats_area: None,
            thread_left: 0,
            frame_width: 0,
            dragging: false,
            images: HashMap::new(),
            skins: HashMap::new(),
            photos: HashMap::new(),
            face_skins: HashMap::new(),
            photos_pending: false,
            budget: SkinBudget::default(),
            host: label,
            demo,
            steps: vec![Step::default(); STEPS.len()],
            access: None,
            connected: false,
            problem: None,
            last_sync: None,
            contacts: Contacts::default(),
            convos: vec![],
            visible: vec![],
            selected: None,
            list_top: 0,
            list_rows: 12,
            pins: vec![],
            thread_key: None,
            thread: vec![],
            thread_loading: false,
            scroll: 0,
            searching: false,
            query: String::new(),
            draft: Draft::default(),
            drafts: HashMap::new(),
            next_draft: 1,
            resume_new: None,
            composer_cols: 60,
            composer_fit: None,
            composer_width: 0,
            new_mode: false,
            to_field: String::new(),
            recipient: None,
            sugg_sel: 0,
            pending: vec![],
            next_local: 1,
            awaiting_new: None,
            status: String::new(),
            status_seen: (String::new(), Instant::now()),
            focused: "chats".into(),
            focus_target: Cell::new(Some("chats".into())),
            graphical: false,
            scale: 1.0,
            sidebar_px: [0, 0],
            rev: 1,
            panel_unread: None,
            help: false,
            quit: false,
            seen: if demo { HashMap::new() } else { load_seen() },
            minute: 0,
        }
    }

    /// Block until the demo backend has delivered its fixtures (screenshots).
    pub fn settle(&mut self) {
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !self.connected && Instant::now() < deadline {
            self.tick();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    pub fn with_dock(mut self, dock: bool) -> Self {
        if dock {
            self.dock = true;
            self.panel_unread = std::env::var_os("STARWM_PANEL_DIR")
                .map(|dir| (PathBuf::from(dir).join("starmessages.unread"), 0, None));
            self.look = crate::draw::Look::Dock;
            crate::draw::set_look(self.look);
        }
        self
    }

    fn toggle_list(&mut self) {
        self.folded = !self.folded;
        self.searching = false;
        self.touch();
    }

    fn toggle_unread(&mut self) {
        self.folded = false;
        self.unread_only = !self.unread_only;
        self.list_top = 0;
        self.refilter();
        self.touch();
    }

    pub fn open_first(&mut self) {
        if let Some(c) = self.convos.iter().max_by_key(|c| c.date).cloned() {
            self.open(&c.key);
        }
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        while self.thread_loading && Instant::now() < deadline {
            self.tick();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    pub fn open_key(&mut self, key: &str) {
        self.open(key);
        let deadline = Instant::now() + std::time::Duration::from_secs(2);
        while self.thread_loading && Instant::now() < deadline {
            self.tick();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Ask for an attachment preview once; drawing calls this for what is on screen.
    pub fn want_image(&mut self, id: i64, video: bool) {
        if id > 0 && !self.images.contains_key(&id) {
            if self.images.len() > 300 {
                self.images.retain(|_, i| matches!(i, Img::Loading));
                self.skins.clear();
            }
            self.images.insert(id, Img::Loading);
            self.previews.send(Media::Preview { id, video }).ok();
        }
    }

    /// Photos and videos of the open conversation, oldest first.
    fn shots(&self) -> Vec<Shot> {
        self.thread
            .iter()
            .flat_map(|m| {
                m.attachments
                    .iter()
                    .filter(|a| a.id > 0 && (a.is_image() || a.is_video()))
                    .map(move |a| Shot {
                        id: a.id,
                        video: a.is_video(),
                        link: None,
                        name: a.name.clone(),
                        from: if m.from_me { String::new() } else { m.sender.clone() },
                        date: m.date,
                    })
                    .chain(m.link.iter().filter(|l| l.video).filter_map(move |l| {
                        Some(Shot {
                            id: l.image?,
                            video: true,
                            link: Some(l.url.clone()),
                            name: if l.title.is_empty() { l.site.clone() } else { l.title.clone() },
                            from: if m.from_me { String::new() } else { m.sender.clone() },
                            date: m.date,
                        })
                    }))
            })
            .collect()
    }
    /// Expand an attachment. Graphics show it in the viewer; cells hand it to mpv.
    pub fn expand(&mut self, id: i64) {
        let items = self.shots();
        let Some(index) = items.iter().position(|s| s.id == id) else {
            return;
        };
        if !self.graphical {
            self.play(&items[index]);
            return;
        }
        self.viewer = Some(Viewer { items, index });
        self.want_full();
        self.touch();
    }
    fn want_full(&mut self) {
        let Some(shot) = self.viewer.as_ref().map(|v| v.current().clone()) else {
            return;
        };
        if !self.full.contains_key(&shot.id) {
            if self.full.len() >= 4 {
                self.full.retain(|_, f| matches!(f, FullImg::Loading));
            }
            self.full.insert(shot.id, FullImg::Loading);
            // A link's picture is a still, whatever it previews.
            self.media.send(Media::Full { id: shot.id, video: shot.video && shot.link.is_none() }).ok();
        }
    }
    fn play(&mut self, shot: &Shot) {
        self.status = if shot.video { "Opening video in mpv…" } else { "Opening photo in mpv…" }.into();
        match &shot.link {
            Some(url) => self.media.send(Media::PlayLink { url: url.clone() }).ok(),
            None => self.media.send(Media::Play { id: shot.id, video: shot.video }).ok(),
        };
        self.touch();
    }
    pub fn close_viewer(&mut self) {
        self.stop_video();
        self.viewer = None;
        self.full.retain(|_, f| matches!(f, FullImg::Loading));
        self.touch();
    }
    fn browse(&mut self, delta: isize) {
        self.stop_video();
        if let Some(v) = &mut self.viewer {
            let n = v.items.len() as isize;
            v.index = (v.index as isize + delta).clamp(0, n - 1) as usize;
        }
        self.want_full();
        self.touch();
    }
    pub fn play_current(&mut self) {
        let Some(shot) = self.viewer.as_ref().map(|v| v.current().clone()) else {
            return;
        };
        if !(shot.video && self.graphical && self.can_video) {
            self.play(&shot);
            return;
        }
        match &mut self.video {
            Some(v) if v.id == shot.id => {
                let (paused, volume) = (v.host.paused, v.host.volume);
                if v.host.finished {
                    v.host.restart(0.0);
                    v.host.set_control(false, volume);
                } else {
                    v.host.set_control(!paused, volume);
                }
            }
            _ if self.video_wanted == Some(shot.id) => {}
            _ => {
                self.stop_video();
                self.video_wanted = Some(shot.id);
                self.status = "Preparing video…".into();
                match shot.link {
                    Some(url) => self.media.send(Media::LinkVideo { id: shot.id, url }).ok(),
                    None => self.media.send(Media::Video { id: shot.id }).ok(),
                };
            }
        }
        self.touch();
    }
    /// Start the downloaded video, if the viewer still shows it.
    fn start_video(&mut self, id: i64, path: std::path::PathBuf) {
        let current = self.viewer.as_ref().map(|v| v.current().id);
        if self.video_wanted != Some(id) || current != Some(id) {
            return;
        }
        self.video_wanted = None;
        self.video_seq += 1;
        let seq = self.video_seq;
        let mut host = starcore::terminal_graphics::media::Host::new(path, format!("video-{seq}-1"), seq, self.local_media);
        host.set_control(false, 80);
        let [_, _, bw, bh] = self.viewer_box;
        host.set_bounds(bw as u32, bh as u32);
        self.video = Some(Playing { id, host });
        self.status.clear();
        self.touch();
    }
    pub fn stop_video(&mut self) {
        self.video_wanted = None;
        if let Some(v) = self.video.take() {
            self.media_out.push(v.host.close());
            self.touch();
        }
    }
    /// The frontend's player reports progress, asks for data or grants credit.
    pub fn media_input(&mut self, message: starcore::terminal_graphics::media::ToHost) -> bool {
        let Some(v) = &mut self.video else {
            return false;
        };
        // Whole seconds too, for the caption's clock.
        let state = |h: &starcore::terminal_graphics::media::Host| (h.paused, h.finished, h.buffering, h.warning.clone(), h.position as u64);
        let before = state(&v.host);
        v.host.receive(message);
        let changed = state(&v.host) != before;
        if changed {
            if let Some(w) = v.host.warning.clone().filter(|_| v.host.finished) {
                self.status = format!("Could not play it: {w}");
            }
            self.touch();
        }
        changed
    }
    pub fn media_chunks(&mut self) -> Vec<starcore::terminal_graphics::protocol::ServerMessage> {
        self.video.as_mut().map(|v| v.host.chunks()).unwrap_or_default()
    }
    pub fn media_capabilities(&mut self, video: bool, local: bool) {
        self.can_video = video;
        self.local_media = local;
    }
    /// The picture the viewer shows now: its id, PNG and pixel size.
    pub fn viewer_picture(&self) -> Option<(i64, &Full)> {
        let id = self.viewer.as_ref()?.current().id;
        match self.full.get(&id)? {
            FullImg::Ready(f) => Some((id, f)),
            _ => None,
        }
    }

    fn viewer_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return false;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Backspace => self.close_viewer(),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Up | KeyCode::Char('k') => self.browse(-1),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Down | KeyCode::Char('j') => self.browse(1),
            KeyCode::Home => self.browse(-100_000),
            KeyCode::End => self.browse(100_000),
            KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('o') => self.play_current(),
            KeyCode::F(_) => return false,
            _ => {}
        }
        true
    }
    fn viewer_pointer(&mut self, x: u16, y: u16) {
        let k = self.scale.max(0.1);
        let (px, py) = (f32::from(x), f32::from(y));
        let [bx, by, bw, bh] = self.viewer_box;
        let w = bx * 2.0 + bw;
        if py < 50.0 * k && px > w - 60.0 * k {
            self.close_viewer();
        } else if px < bx && py > by {
            self.browse(-1);
        } else if px > bx + bw && py > by {
            self.browse(1);
        } else if px >= bx && py >= by && py <= by + bh {
            if self.viewer.as_ref().is_some_and(|v| v.current().video) {
                self.play_current();
            }
        } else if py > by + bh {
            self.close_viewer();
        }
    }
    /// Play an audio attachment, or pause or go on with the one playing.
    pub fn toggle_audio(&mut self, id: i64) {
        match &mut self.audio {
            Some(a) if a.id == id && !a.ended => a.toggle(),
            _ if self.audio_wanted == Some(id) => {}
            _ => {
                self.audio = None;
                self.audio_wanted = Some(id);
                self.status = "Loading audio…".into();
                self.media.send(Media::Audio { id }).ok();
            }
        }
        self.touch();
    }
    fn thread_pointer(&mut self, x: u16, y: u16) {
        let k = if self.graphical { self.scale.max(0.1) } else { 1.0 };
        let (px, py) = (f32::from(x) / k, f32::from(y) / k);
        let width = self.thread_area.map_or(0.0, |area| f32::from(area[2]) / k);
        if self.dock && self.graphical && !self.new_mode && self.open_convo().is_some()
            && (32.0..88.0).contains(&py) && px >= width - 80.0 {
            self.move_selection(if px < width - 40.0 { -1 } else { 1 });
            return;
        }
        let inside = |[hx, hy, hw, hh]: [f32; 4]| px >= hx && px < hx + hw && py >= hy && py < hy + hh;
        if let Some((id, _, bar)) = self.audio_hits.iter().find(|h| inside(h.1)).copied() {
            match &mut self.audio {
                // The bar of the one playing seeks; anywhere else plays or pauses.
                Some(a) if a.id == id && !a.ended && inside([bar[0], bar[1] - 8.0, bar[2], bar[3] + 16.0]) => {
                    a.seek(f64::from((px - bar[0]) / bar[2].max(1.0)));
                    self.touch();
                }
                _ => self.toggle_audio(id),
            }
            return;
        }
        let hit = self
            .hits
            .iter()
            .find(|(_, _, [hx, hy, hw, hh])| px >= *hx && px < hx + hw && py >= *hy && py < hy + hh)
            .map(|h| h.0);
        if let Some(id) = hit {
            self.expand(id);
            return;
        }
        let card = self.cards.iter().find(|(_, [hx, hy, hw, hh], ..)| px >= *hx && px < hx + hw && py >= *hy && py < hy + hh);
        match card.map(|c| (c.2.clone(), c.3)) {
            Some((_, Some(id))) => self.expand(id),
            Some((url, None)) => self.open_link(&url),
            None => {}
        }
    }

    /// Geometry from the resolved layout, for dragging the list's edge.
    pub fn layout(&mut self, frame: &starcore::ui::Frame) {
        self.frame_width = frame.viewport.width;
        self.chats_area = frame
            .get(&Id::from("chats"))
            .map(|p| [p.area.x, p.area.y, p.area.width, p.area.height]);
        let area = |id: &str| frame.get(&Id::from(id)).map(|p| [p.area.x, p.area.y, p.area.width, p.area.height]);
        self.thread_area = area("thread");
        self.composer_area = area("composer");
        self.thread_left = ["thread", "composer"]
            .iter()
            .find_map(|id| frame.get(&Id::from(*id)))
            .map_or(0, |p| p.area.x);
    }
    /// The list's drag handle in frame units: its last few pixels, the gap
    /// beside it and the first few of the next pane. Drawing declares the
    /// same strip, inside each view, so the pointer agrees with the drag.
    pub fn handle_zone(&self) -> Option<[u16; 4]> {
        let [ax, ay, aw, ah] = self.chats_area?;
        if self.dock || self.viewer.is_some() || aw == 0 {
            return None;
        }
        let right = ax + aw;
        let (start, end) = if self.graphical {
            let k = self.scale.max(0.1);
            (
                right.saturating_sub((crate::draw::GRIP_IN * k).ceil() as u16),
                self.thread_left.max(right) + (crate::draw::GRIP_OUT * k).ceil() as u16,
            )
        } else {
            (right, right + 1)
        };
        Some([start, ay, end - start, ah])
    }
    /// The list's right edge is a handle: drag it to resize the list.
    pub fn mouse(&mut self, event: starcore::crossterm::event::MouseEvent) -> bool {
        use starcore::crossterm::event::{MouseButton, MouseEventKind};
        // Bubbles under the Add files sheet take no presses.
        if self.files.is_some() {
            return false;
        }
        if !self.dragging && (self.menu_mouse(event) || self.reaction_mouse(event) || self.select_mouse(event)) {
            return true;
        }
        // Folding the rack should not move keyboard focus out of a draft.
        if self.dock && self.graphical && !self.help && event.kind == MouseEventKind::Down(MouseButton::Left) {
            if let Some([x, y, w, h]) = self.chats_area {
                if event.column.wrapping_sub(x) < w && event.row.wrapping_sub(y) < h.min(32) {
                    self.toggle_list();
                    return true;
                }
            }
        }
        let (Some([ax, _, aw, _]), Some([hx, hy, hw, hh])) = (self.chats_area, self.handle_zone()) else {
            return false;
        };
        let (x, y) = (i32::from(event.column), i32::from(event.row));
        // Pixels per layout column, so the handle tracks the pointer exactly.
        let per = f32::from(aw) / f32::from(self.sidebar_cols.max(1));
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let on_edge = x >= i32::from(hx)
                    && x < i32::from(hx) + i32::from(hw)
                    && y >= i32::from(hy)
                    && y < i32::from(hy) + i32::from(hh);
                if on_edge {
                    self.dragging = true;
                    self.touch();
                }
                on_edge
            }
            MouseEventKind::Drag(MouseButton::Left) if self.dragging => {
                let total = (f32::from(self.frame_width) / per) as i32;
                let max = (total * 3 / 5).max(i32::from(SIDEBAR_MIN));
                let cols = ((x - i32::from(ax)) as f32 / per).round() as i32;
                let cols = cols.clamp(i32::from(SIDEBAR_MIN), max) as u16;
                if cols != self.sidebar_cols {
                    self.sidebar_cols = cols;
                    self.skins.clear();
                    self.touch();
                }
                true
            }
            MouseEventKind::Up(_) if self.dragging => {
                self.dragging = false;
                if !self.demo {
                    save_sidebar(self.sidebar_cols);
                }
                self.touch();
                true
            }
            _ => false,
        }
    }
    /// Draw in `look` and remember it.
    pub fn set_look(&mut self, look: crate::draw::Look) {
        self.look = look;
        crate::draw::set_look(look);
        if !self.demo {
            if let Some(path) = look_path() {
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir).ok();
                }
                std::fs::write(path, look.name()).ok();
            }
        }
        // Skins carry the pane colour at their corners.
        self.skins.clear();
        self.face_skins.clear();
        self.touch();
    }
    fn resize_sidebar(&mut self, delta: i32) {
        let cols = (i32::from(self.sidebar_cols) + delta).clamp(i32::from(SIDEBAR_MIN), 120) as u16;
        self.sidebar_cols = cols;
        if !self.demo {
            save_sidebar(cols);
        }
        self.touch();
    }
    /// A new frontend connection starts with an empty asset cache.
    pub fn frontend_attached(&mut self) {
        self.budget = SkinBudget::default();
        self.touch();
    }

    pub fn focus(&mut self, id: &str) {
        self.focused = id.into();
        self.focus_target.set(Some(id.into()));
        self.touch();
    }
    pub fn send_request(&self, r: Request) {
        self.tx.send(r).ok();
    }
    pub fn touch(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    pub fn convo(&self, key: &str) -> Option<&Convo> {
        self.convos.iter().find(|c| c.key == key)
    }
    pub fn open_convo(&self) -> Option<&Convo> {
        self.thread_key.as_deref().and_then(|k| self.convo(k))
    }
    pub fn unread(&self, c: &Convo) -> u32 {
        if self.seen.get(&c.key) == Some(&MARKED_UNREAD) {
            return c.unread.max(1);
        }
        if self.seen.get(&c.key).is_some_and(|&s| s >= c.last_id) {
            0
        } else {
            c.unread
        }
    }
    pub fn total_unread(&self) -> u32 {
        self.convos.iter().map(|c| self.unread(c)).sum()
    }
    pub fn suggestions(&self) -> Vec<(String, String)> {
        self.contacts.search(&self.to_field, 6)
    }
    /// Pending local echoes for the open conversation, as messages.
    pub fn pending_messages(&self) -> Vec<Message> {
        let Some(key) = &self.thread_key else {
            return vec![];
        };
        self.pending
            .iter()
            .filter(|p| &p.key == key)
            .map(|p| Message {
                id: -(p.local as i64),
                guid: String::new(),
                date: p.date,
                from_me: true,
                sender: String::new(),
                service: self
                    .open_convo()
                    .map(|c| c.service.clone())
                    .unwrap_or_default(),
                body: Body::Text(echo(p)),
                attachments: vec![],
                reactions: vec![],
                read_at: 0,
                delivered: false,
                failed: p.failed,
                edited: false,
                pending: !p.failed,
                link: None,
                reply: None,
            })
            .collect()
    }

    fn refilter(&mut self) {
        let q = self.query.trim().to_lowercase();
        self.visible = self
            .convos
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                if self.unread_only && self.unread(c) == 0 { return false; }
                q.is_empty()
                    || c.title.to_lowercase().contains(&q)
                    || c.preview.to_lowercase().contains(&q)
                    || c.members.iter().any(|m| m.contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
        self.keep_selection_visible();
    }
    pub fn selected_index(&self) -> Option<usize> {
        let key = self.selected.as_ref()?;
        self.visible
            .iter()
            .position(|&i| &self.convos[i].key == key)
    }
    /// How many of `visible` show as large photos above the list: the
    /// pins, in graphics and while not searching. `list_top` counts from
    /// the first row after them.
    pub fn pins_shown(&self) -> usize {
        if self.dock || !self.graphical || !self.query.trim().is_empty() {
            return 0;
        }
        self.visible.iter().take(crate::draw::MAX_PINS).take_while(|&&i| self.convos[i].pinned).count()
    }
    pub(crate) fn keep_selection_visible(&mut self) {
        let rows = self.list_rows.max(1);
        let start = self.pins_shown();
        if let Some(i) = self.selected_index().and_then(|i| i.checked_sub(start)) {
            if i < self.list_top {
                self.list_top = i;
            } else if i >= self.list_top + rows {
                self.list_top = i + 1 - rows;
            }
        }
        self.list_top = self
            .list_top
            .min((self.visible.len() - start).saturating_sub(rows));
    }
    fn move_selection(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let current = self.selected_index().map(|i| i as isize).unwrap_or(-1);
        let next = (current + delta).clamp(0, self.visible.len() as isize - 1) as usize;
        let key = self.convos[self.visible[next]].key.clone();
        self.open(&key);
    }
    fn draft_key(&self) -> Option<DraftKey> {
        if self.new_mode {
            self.recipient.as_ref().map(|(_, handle)| DraftKey::New(handle.clone()))
        } else {
            self.thread_key.clone().map(DraftKey::Chat)
        }
    }

    fn take_draft(&mut self) -> Draft {
        let id = self.next_draft;
        self.next_draft += 1;
        self.chip_hits.clear();
        self.dock_send = None;
        self.drop_hover = false;
        self.files = None;
        self.picker = None;
        self.menu = None;
        self.reinject = None;
        self.status.clear();
        std::mem::replace(&mut self.draft, Draft { id, ..Draft::default() })
    }

    fn has_draft(&self) -> bool {
        let id = self.draft.id;
        !self.draft.editor.text.is_empty() || !self.draft.attachments.is_empty()
            || self.drop_target == Some(id)
            || self.paste_offer.iter().chain(&self.paste_target).any(|t| t.draft == id)
            || self.local_pastes.iter().any(|(t, _)| t.draft == id)
    }

    fn switch_draft(&mut self, next: Option<DraftKey>) {
        let current = self.draft_key();
        if current == next {
            return;
        }
        if self.dock {
            if let Some(DraftKey::Chat(key)) = &current {
                if self.scroll > 0 { self.dock_scroll.insert(key.clone(), self.scroll); }
            }
        }
        let keep = self.has_draft();
        let old = self.take_draft();
        if let Some(key) = current.filter(|_| keep) {
            self.drafts.insert(key, old);
        }
        if let Some(saved) = next.and_then(|key| self.drafts.remove(&key)) {
            self.draft = saved;
        }
    }

    fn draft_mut(&mut self, id: u64) -> Option<&mut Draft> {
        if self.draft.id == id {
            Some(&mut self.draft)
        } else {
            self.drafts.values_mut().find(|d| d.id == id)
        }
    }

    pub fn open(&mut self, key: &str) {
        let Some(c) = self.convo(key).cloned() else {
            return;
        };
        if self.awaiting_new.as_deref() == Some(key) {
            // The handle became a chat. Keep the follow-up draft and its reads.
            self.to_field.clear();
            self.thread_key = None;
        } else {
            if self.new_mode {
                self.resume_new = self.recipient.clone().filter(|_| self.has_draft());
                if self.recipient.is_some() && self.resume_new.is_none() {
                    self.to_field.clear();
                }
            }
            self.switch_draft(Some(DraftKey::Chat(key.into())));
        }
        self.awaiting_new = None;
        self.selected = Some(key.into());
        self.new_mode = false;
        self.recipient = None;
        if self.thread_key.as_deref() != Some(key) {
            self.thread_key = Some(key.into());
            self.thread.clear();
            // Its player goes with the conversation, as in Messages.
            self.audio = None;
            self.audio_wanted = None;
            self.thread_loading = true;
            self.scroll = self.dock_scroll.remove(key).unwrap_or(0);
            self.tx.send(Request::Open(key.into(), c.chat_ids.clone())).ok();
        }
        self.mark_seen(&c);
        if self.unread_only { self.refilter(); } else { self.keep_selection_visible(); }
        self.touch();
    }
    fn mark_seen(&mut self, c: &Convo) {
        let forced = self.seen.get(&c.key) == Some(&MARKED_UNREAD);
        if (c.unread > 0 || forced) && self.seen.get(&c.key) != Some(&c.last_id) {
            self.seen.insert(c.key.clone(), c.last_id);
            if !self.demo {
                save_seen(&self.seen);
            }
        }
    }

    fn start_new(&mut self) {
        if self.new_mode {
            if self.awaiting_new.is_none() {
                self.focus("to");
                return;
            }
            // New again while the previous send is awaiting its first chat.
            self.to_field.clear();
            self.awaiting_new = None;
        }
        let recipient = self.resume_new.take();
        self.switch_draft(recipient.as_ref().map(|(_, handle)| DraftKey::New(handle.clone())));
        self.new_mode = true;
        self.recipient = recipient;
        self.sugg_sel = 0;
        self.selected = None;
        self.thread_key = None;
        self.thread.clear();
        self.audio = None;
        self.audio_wanted = None;
        self.focus("to");
    }
    fn cancel_new(&mut self) {
        self.take_draft();
        self.awaiting_new = None;
        self.thread_key = None;
        self.to_field.clear();
        self.new_mode = false;
        self.recipient = None;
        if let Some(c) = self.convos.first().map(|c| c.key.clone()) {
            self.open(&c);
        }
        self.focus("chats");
    }
    fn edit_recipient(&mut self, value: String) {
        self.switch_draft(None);
        self.awaiting_new = None;
        self.thread_key = None;
        self.thread.clear();
        self.to_field = value;
        self.recipient = None;
        self.sugg_sel = 0;
        self.touch();
    }

    fn choose_recipient(&mut self) {
        let suggestions = self.suggestions();
        let (name, handle) = match suggestions.get(self.sugg_sel) {
            Some(pick) => pick.clone(),
            None => {
                let raw = self.to_field.trim().to_string();
                let digits = raw.chars().filter(char::is_ascii_digit).count();
                if !(raw.contains('@') || digits >= 7) {
                    self.status = "Type a contact name, phone number or email".into();
                    self.touch();
                    return;
                }
                (model::pretty_handle(&raw), raw)
            }
        };
        let key = format!("h:{}", model::handle_key(&handle));
        if self.convo(&key).is_some() {
            // Choosing an existing chat completes the address entry.
            if self.recipient.is_none() {
                self.to_field.clear();
            }
            self.open(&key);
            self.focus("composer");
            return;
        }
        if self.recipient.as_ref().is_some_and(|(_, old)| *old != handle) {
            self.edit_recipient(name.clone());
        }
        self.switch_draft(Some(DraftKey::New(handle.clone())));
        self.to_field = name.clone();
        self.recipient = Some((name, handle));
        self.focus("composer");
    }

    fn send(&mut self) {
        let text = self.draft.editor.text.trim_end().to_string();
        let text = if text.trim().is_empty() { String::new() } else { text };
        if text.is_empty() && self.draft.attachments.is_empty() {
            return;
        }
        let (target, key) = if self.new_mode {
            let Some((_, handle)) = self.recipient.clone() else {
                self.status = "Choose a recipient first".into();
                self.focus("to");
                return;
            };
            let key = format!("h:{}", model::handle_key(&handle));
            (Target::Handle(handle), key)
        } else {
            let Some(c) = self.open_convo() else {
                return;
            };
            (Target::Chat(c.send_guid.clone()), c.key.clone())
        };
        let local = self.next_local;
        let files = self.draft.attachments.iter().map(|a| a.name.clone()).collect();
        let request = Request::Send {
            local,
            target,
            text: text.clone(),
            files: self.draft.attachments.clone(),
        };
        if self.tx.send(request).is_err() {
            self.status = "Not sent: worker unavailable".into();
            self.touch();
            return;
        }
        self.next_local += 1;
        self.pending.push(Pending {
            local,
            key: key.clone(),
            text,
            date: jiff::Timestamp::now().as_second(),
            failed: false,
            files,
        });
        if self.new_mode {
            self.awaiting_new = Some(key.clone());
            self.thread_key = Some(key);
            self.thread.clear();
        }
        self.take_draft();
        self.scroll = 0;
        self.touch();
    }

    fn apply(&mut self, update: Update) {
        match update {
            Update::Step {
                index,
                done,
                detail,
            } => {
                if let Some(step) = self.steps.get_mut(index) {
                    step.done = done;
                    step.active = !done;
                    if !detail.is_empty() {
                        step.detail = detail;
                    }
                }
                if done && index + 1 == STEPS.len() {
                    self.connected = true;
                    self.problem = None;
                }
            }
            Update::Contacts(c) => {
                self.contacts = c;
                self.photos_pending = self.previews.send(Media::Photos).is_ok();
            }
            Update::Photos(photos) => {
                self.photos.clear();
                self.face_skins.clear();
                for (handles, img) in photos {
                    for h in handles {
                        self.photos.insert(model::handle_key(&h), img.clone());
                    }
                }
                self.photos_pending = false;
            }
            Update::Chats(rows) => {
                self.convos = model::merge(rows, &self.contacts);
                model::order_pins(&mut self.convos, &self.pins, &self.pin_edits);
                if let Some(key) = self.awaiting_new.clone() {
                    if self.convo(&key).is_some() {
                        self.open(&key);
                    }
                }
                if self.selected.is_none() && !self.new_mode {
                    // The newest, as Messages opens, not the first pin.
                    if let Some(first) = self.convos.iter().max_by_key(|c| c.date).map(|c| c.key.clone()) {
                        self.open(&first);
                    }
                }
                if let Some(c) = self.open_convo().cloned() {
                    self.mark_seen(&c);
                }
                self.refilter();
            }
            Update::Pins(pins) => {
                if pins != self.pins {
                    self.pins = pins;
                    model::order_pins(&mut self.convos, &self.pins, &self.pin_edits);
                    self.refilter();
                }
            }
            Update::Thread(key, rows) => {
                if self.thread_key.as_deref() == Some(key.as_str()) {
                    self.thread = model::build_thread(rows, &self.contacts);
                    self.thread_loading = false;
                    self.settle_reactions();
                    // A local echo is done once the real row has arrived.
                    let thread = &self.thread;
                    self.pending.retain(|p| {
                        if p.key != key {
                            return true;
                        }
                        let mine = || thread.iter().filter(|m| m.from_me && m.date >= p.date - 5);
                        let text = p.text.is_empty() || mine().any(|m| m.text() == p.text);
                        let files = mine().filter(|m| !m.attachments.is_empty()).count() >= p.files.len();
                        p.failed || !(text && files)
                    });
                }
            }
            Update::Sent { local, error } => {
                if let Some(e) = error {
                    if let Some(p) = self.pending.iter_mut().find(|p| p.local == local) {
                        p.failed = true;
                        if self.thread_key.as_ref() == Some(&p.key) {
                            self.status = format!("Not sent: {e}");
                        }
                    }
                }
            }
            Update::Synced => {
                self.last_sync = Some(Instant::now());
                self.problem = None;
            }
            Update::Failed(e) => self.problem = Some(e),
            Update::Full(id, result) => {
                if self.full.contains_key(&id) {
                    self.full.insert(
                        id,
                        match result {
                            Ok(full) => FullImg::Ready(full),
                            Err(e) => FullImg::Failed(e),
                        },
                    );
                }
            }
            Update::Note(text) => self.status = text,
            Update::Audio(id, result) => {
                if self.audio_wanted == Some(id) {
                    self.audio_wanted = None;
                    match result.and_then(|path| crate::audio::Player::start(id, &path)) {
                        Ok(player) => {
                            self.audio = Some(player);
                            self.status.clear();
                        }
                        Err(e) => self.status = format!("Could not play it: {e}"),
                    }
                }
            }
            Update::Video(id, result) => match result {
                Ok(path) => self.start_video(id, path),
                Err(e) if self.video_wanted == Some(id) => {
                    self.video_wanted = None;
                    self.status = format!("Could not play it: {e}");
                }
                Err(_) => {}
            },
            Update::Reacted { guid, error } => {
                if let Some(e) = error {
                    self.my_reacts.remove(&guid);
                    self.status = format!("Reaction not sent: {e}");
                }
                self.touch();
            }
            Update::Access(access) => {
                if access != crate::mac::Access::Allowed {
                    self.status = format!("Reactions are off: {}", access.advice());
                }
                self.access = Some(access);
            }
            Update::Image(id, result) => {
                self.images.insert(
                    id,
                    match result {
                        Ok(image) => Img::Ready(image),
                        Err(e) => Img::Failed(e),
                    },
                );
            }
        }
        self.touch();
    }

    fn chats_key(&mut self, key: KeyEvent) {
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if self.dock && self.graphical && self.folded && key.code == KeyCode::Enter {
            self.toggle_list();
            return;
        }
        if self.searching {
            match key.code {
                KeyCode::Esc => {
                    self.searching = false;
                    self.query.clear();
                    self.refilter();
                }
                KeyCode::Backspace => {
                    if self.query.pop().is_none() {
                        self.searching = false;
                    }
                    self.refilter();
                }
                KeyCode::Enter => {
                    self.searching = false;
                    if let Some(&first) = self.visible.first() {
                        if self.selected_index().is_none() {
                            let key = self.convos[first].key.clone();
                            self.open(&key);
                        }
                    }
                }
                KeyCode::Up => self.move_selection(-1),
                KeyCode::Down => self.move_selection(1),
                KeyCode::Char(c) if plain => {
                    self.query.push(c);
                    self.refilter();
                    if self.dock {
                        self.list_top = 0;
                        self.touch();
                        return;
                    }
                    if let Some(&first) = self.visible.first() {
                        let key = self.convos[first].key.clone();
                        self.open(&key);
                    }
                }
                _ => {}
            }
            self.touch();
            return;
        }
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-(self.list_rows.max(2) as isize - 1)),
            KeyCode::PageDown => self.move_selection(self.list_rows.max(2) as isize - 1),
            KeyCode::Home | KeyCode::Char('g') => self.move_selection(-100_000),
            KeyCode::End | KeyCode::Char('G') => self.move_selection(100_000),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('i') => {
                if self.thread_key.is_some() {
                    self.focus("composer");
                }
            }
            KeyCode::Char('/') => {
                self.folded = false;
                self.searching = true;
                self.touch();
            }
            KeyCode::Char('n') if plain => self.start_new(),
            KeyCode::Esc if !self.query.is_empty() => {
                self.query.clear();
                self.refilter();
                self.touch();
            }
            _ => {}
        }
    }
    fn thread_key_event(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.scroll_by(1),
            KeyCode::Down | KeyCode::Char('j') => self.scroll_by(-1),
            KeyCode::PageUp => self.scroll_by(8),
            KeyCode::PageDown => self.scroll_by(-8),
            KeyCode::End | KeyCode::Char('G') => {
                self.scroll = 0;
                self.touch();
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => self.focus("chats"),
            KeyCode::Enter | KeyCode::Char('i') => self.focus("composer"),
            KeyCode::Char('o') => {
                if let Some(last) = self.shots().last() {
                    self.expand(last.id);
                }
            }
            _ => {}
        }
    }
    pub fn scroll_by(&mut self, steps: i32) {
        self.scroll = (self.scroll as i64 + i64::from(steps)).clamp(0, 100_000) as u32;
        self.touch();
    }
    /// The renderer clamps scrolling once it knows how tall the thread is.
    pub fn clamp_scroll(&mut self, max: u32) {
        if self.dock && self.thread_loading { return; }
        if self.scroll > max {
            self.scroll = max;
        }
    }

    /// The conversation under a point in the list's logical pixels.
    pub fn convo_at(&self, px: f32, py: f32) -> Option<String> {
        if self.dock && self.graphical {
            if self.folded || py < crate::draw::DOCK_TOP { return None; }
            let row = ((py - crate::draw::DOCK_TOP) / crate::draw::DOCK_ROW) as usize;
            if row >= self.list_rows { return None; }
            return self.visible.get(self.list_top + row).map(|&i| self.convos[i].key.clone());
        }
        let width = f32::from(self.sidebar_px[0]) / self.scale.max(0.1);
        let pins = self.pins_shown();
        let top = crate::draw::list_top(pins);
        let index = if pins > 0 && py >= crate::draw::LIST_TOP && py < top {
            crate::draw::pin_at(px, py, width, pins)?
        } else if py >= top {
            pins + self.list_top + ((py - top) / crate::draw::ROW_H) as usize
        } else {
            return None;
        };
        self.visible.get(index).map(|&i| self.convos[i].key.clone())
    }
    /// Pin or unpin here; the Mac's list is left alone.
    pub fn set_pin(&mut self, key: &str, pin: bool) {
        self.pin_edits.set(key, pin);
        if !self.demo {
            save_state("pins.json", &self.pin_edits);
        }
        model::order_pins(&mut self.convos, &self.pins, &self.pin_edits);
        self.refilter();
        self.touch();
    }
    /// Mark read, or unread until it is next opened.
    pub fn set_read(&mut self, key: &str, read: bool) {
        let Some(last) = self.convo(key).map(|c| c.last_id) else {
            return;
        };
        self.seen.insert(key.to_string(), if read { last } else { MARKED_UNREAD });
        if !self.demo {
            save_seen(&self.seen);
        }
        if self.unread_only { self.refilter(); }
        self.touch();
    }
    /// A job for the media worker.
    pub fn media_job(&mut self, job: Media) {
        self.media.send(job).ok();
    }

    fn chats_pointer(&mut self, x: u16, y: u16) {
        let (px, py) = if self.graphical {
            let s = self.scale.max(0.1);
            (f32::from(x) / s, f32::from(y) / s)
        } else {
            (f32::from(x), f32::from(y))
        };
        let width = if self.graphical {
            f32::from(self.sidebar_px[0]) / self.scale.max(0.1)
        } else {
            f32::from(self.sidebar_px[0])
        };
        if self.dock && self.graphical {
            if self.folded || py < 32.0 {
                self.toggle_list();
            } else if py < crate::draw::DOCK_TOP {
                if px >= width - 36.0 {
                    self.start_new();
                } else if px >= width - 104.0 {
                    self.toggle_unread();
                } else {
                    self.searching = true;
                    self.focus("chats");
                }
            } else if let Some(key) = self.convo_at(px, py) {
                self.searching = false;
                self.open(&key);
                self.focus("chats");
            }
            return;
        }
        let pins = self.pins_shown();
        let (search, top, row) = if self.graphical {
            (crate::draw::SEARCH_BOTTOM, crate::draw::list_top(pins), crate::draw::ROW_H)
        } else {
            (2.0, 3.0, 2.0)
        };
        if !self.graphical && py < 1.0 {
            if px > width - 6.0 {
                self.start_new();
            }
            return;
        }
        if py < search {
            if self.graphical && px > width - crate::draw::COMPOSE_W {
                self.start_new();
            } else {
                self.searching = true;
                self.focus("chats");
            }
            return;
        }
        if pins > 0 && py < top {
            if let Some(n) = crate::draw::pin_at(px, py, width, pins) {
                let key = self.convos[self.visible[n]].key.clone();
                self.open(&key);
                self.focus("chats");
            }
            return;
        }
        if py >= top {
            let index = pins + self.list_top + ((py - top) / row) as usize;
            if let Some(&i) = self.visible.get(index) {
                let key = self.convos[i].key.clone();
                self.open(&key);
                self.focus("chats");
            }
        }
    }

    pub fn view(&self) -> View {
        let custom = |id: &str| {
            Node::new(
                id,
                Widget::Custom {
                    fallback: String::new(),
                    revision: self.rev,
                },
            )
        };
        if self.viewer.is_some() {
            let root = Node::column(
                "app",
                vec![
                    custom("viewer").height(Size::fill(6)),
                    custom("footer").footer(),
                ],
            )
            .gap(0);
            return View::new(root);
        }
        let sidebar = custom("chats")
            .width(Size::fixed(self.sidebar_cols))
            .height(Size::fill(4));
        let mut main = vec![];
        if self.new_mode {
            main.push(
                Node::new(
                    "to",
                    Widget::Field {
                        value: self.to_field.clone(),
                        placeholder: "To: name, phone number or email".into(),
                        secret: false,
                        multiline: false,
                    },
                )
                .height(Size::fixed(1))
                .padding_pixels(10),
            );
        }
        let thread = if self.dock && self.graphical { Size::fill(6).grow(3) } else { Size::fill(3) };
        main.push(custom("thread").height(thread));
        let lines = self.composer_rows().len().clamp(1, 6) as u16;
        // Graphics rows are 24 px: room for 18 px lines inside a padded pill.
        let chips = !self.draft.attachments.is_empty();
        let height = if self.graphical {
            (u32::from(lines) * 18 + 42 + if chips { 30 } else { 0 }).div_ceil(24) as u16
        } else {
            lines + 2 + u16::from(chips)
        };
        main.push(
            custom("composer")
            .height(Size::fixed(height))
            .enabled(self.connected && (self.thread_key.is_some() || self.recipient.is_some())),
        );
        let workspace = if self.dock {
            // Keep the composer and a usable thread on short panels.
            let list = if !self.graphical {
                Size::fixed(9)
            } else if self.folded {
                Size::fixed(2)
            } else {
                Size::bounded(5, 5, 11).grow(2)
            };
            main.push(custom("chats").height(list));
            Node::column("workspace", main).gap(0).height(Size::fill(6))
        } else {
            let workspace = Node::row(
                "workspace",
                vec![
                    sidebar,
                    Node::column("main", main)
                        .width(Size::fill(30))
                        .gap(0),
                ],
            )
            // One window: the list and the thread meet at a hairline.
            .gap(if self.graphical { 0 } else { 1 })
            .height(Size::fill(6));
            // The panes keep clear of the rounded corners; the footer runs below
            // them in the window's bottom margin, with room above its text.
            if self.graphical { workspace.padding_pixels(crate::draw::WINDOW_PADDING) } else { workspace }
        };
        let root = Node::column("app", vec![workspace, custom("footer").footer()]).gap(0);
        let view = View::new(root);
        // Graphics draw the picker as a sheet over the thread.
        if let Some(files) = self.files.as_ref().filter(|_| !self.graphical) {
            return view.modal(files.view());
        }
        if self.help {
            let rows = [
                ("↑ ↓  j k", "Move through conversations"),
                ("Enter  Tab", "Write a reply"),
                ("Esc", "Back to the conversation list"),
                ("/  Ctrl+F", "Search conversations"),
                ("n  Ctrl+N", "New message"),
                ("PgUp PgDn", "Scroll the conversation"),
                ("Alt+↑ ↓", "Previous / next conversation"),
                ("Alt+Enter", "New line in a message"),
                ("Ctrl+R", "Refresh now"),
                ("F9", "Switch cells / graphics"),
                ("Ctrl+Q", "Quit"),
            ];
            return view.modal(
                Node::pane(
                    "help",
                    Heading::new("Keys"),
                    Node::column(
                        "help-content",
                        vec![
                            Node::table_with_columns(
                                "help-keys",
                                vec![Column::new("Key").width(Size::fixed(14)), Column::new("Action")],
                                rows.iter()
                                    .enumerate()
                                    .map(|(i, (k, a))| Item {
                                        columns: vec![(*k).into(), (*a).into()],
                                        ..Item::new(format!("k{i}"), "")
                                    })
                                    .collect(),
                                None,
                            ),
                            Node::button("help-close", "close"),
                        ],
                    ),
                )
                .width(Size::fixed(52))
                .height(Size::fixed(17)),
            );
        }
        view
    }

    pub fn commands(&self) -> Vec<Command> {
        let mut commands = command::standard();
        commands.retain(|c| c.id.0 != "core.theme");
        commands.extend([
            Command::new("new", "New message").shortcut("ctrl+n"),
            Command::new("attach", "Add files…").shortcut("ctrl+o"),
            Command::new("files-add", "Add"),
            Command::new("files-cancel", "Cancel"),
            Command::new("search", "Search").shortcut("ctrl+f"),
            Command::new("refresh", "Refresh").shortcut("ctrl+r"),
            Command::new("prev", "Previous conversation").shortcut("alt+up"),
            Command::new("next", "Next conversation").shortcut("alt+down"),
            Command::new("close", "Close"),
            Command::new("wider", "Widen the conversation list"),
            Command::new("narrower", "Narrow the conversation list"),
            Command::new("open-media", "Open the latest photo or video"),
            Command::new("theme", "Switch theme: light, dark, Kanagawa").shortcut("alt+t"),
        ]);
        if self.dock {
            commands.retain(|c| !matches!(c.id.0.as_str(), "wider" | "narrower" | "theme"));
            if self.graphical {
                commands.push(Command::new("fold", "Toggle conversations").shortcut("alt+l"));
                commands.push(Command::new("unread", "Filter unread").shortcut("alt+u"));
            }
        }
        commands
    }

    pub fn handle(&mut self, event: Event) {
        match event {
            Event::Command(id) => match id.0.as_str() {
                "new" => self.start_new(),
                "attach" => self.open_files(),
                "files-add" => {
                    let outcome = self.files.as_ref().map(|f| f.add_now());
                    self.files_outcome(outcome);
                }
                "files-cancel" => self.close_files(),
                "fold" if self.dock => self.toggle_list(),
                "unread" if self.dock => self.toggle_unread(),
                "search" => {
                    self.folded = false;
                    self.searching = true;
                    self.focus("chats");
                }
                "refresh" => {
                    self.tx.send(Request::Refresh).ok();
                    self.status = "Refreshing…".into();
                    self.touch();
                }
                "prev" => self.move_selection(-1),
                "next" => self.move_selection(1),
                "core.help" => {
                    self.help = true;
                    self.touch();
                }
                "close" => {
                    self.help = false;
                    self.touch();
                }
                "wider" if !self.dock => self.resize_sidebar(4),
                "narrower" if !self.dock => self.resize_sidebar(-4),
                "theme" if !self.dock => {
                    self.set_look(self.look.next());
                    self.status = format!("{} theme", self.look.label());
                }
                "open-media" => {
                    if let Some(last) = self.shots().last() {
                        self.expand(last.id);
                    }
                }
                "core.quit" => self.quit = true,
                _ => {}
            },
            Event::CancelModal => {
                if self.files.is_some() {
                    self.close_files();
                    return;
                }
                if self.viewer.is_some() {
                    self.close_viewer();
                }
                self.help = false;
                self.touch();
            }
            Event::Selected { id, item } if id.0 == "files-table" => {
                if let (Some(f), Some(i)) = (&mut self.files, crate::files::Picker::row_index(&item.0)) {
                    f.cursor = i;
                }
                self.touch();
            }
            Event::Activated { id, item } if id.0 == "files-table" => {
                let outcome = match (&mut self.files, crate::files::Picker::row_index(&item.0)) {
                    (Some(f), Some(i)) => Some(f.activate_index(i)),
                    _ => None,
                };
                self.files_outcome(outcome);
            }
            Event::Focused(id) => {
                self.focused = id.0;
                self.touch();
            }
            Event::CustomKey { id, key } => match id.0.as_str() {
                "chats" => self.chats_key(key),
                "thread" => self.thread_key_event(key),
                _ => {}
            },
            Event::CustomPointer {
                id,
                x,
                y,
                pressed: true,
            } => {
                if self.files.is_some() && self.graphical {
                    // The sheet is modal: a press in it acts, outside closes.
                    let k = self.scale.max(0.1);
                    let outcome = if id.0 == "thread" {
                        self.files.as_mut().map(|f| f.click(f32::from(x) / k, f32::from(y) / k))
                    } else {
                        Some(crate::files::Outcome::Close)
                    };
                    self.files_outcome(outcome);
                } else if id.0 == "chats" {
                    self.chats_pointer(x, y);
                } else if id.0 == "composer" {
                    self.focus("composer");
                    self.composer_pointer(x, y);
                } else if id.0 == "viewer" {
                    self.viewer_pointer(x, y);
                } else if id.0 == "thread" {
                    self.focused = id.0;
                    self.thread_pointer(x, y);
                    self.touch();
                } else {
                    self.focused = id.0;
                    self.touch();
                }
            }
            Event::CustomScroll { id, lines, .. } => match id.0.as_str() {
                "chats" if self.dock && self.folded => {}
                "chats" => {
                    let max = (self.visible.len() - self.pins_shown()).saturating_sub(self.list_rows);
                    self.list_top =
                        (self.list_top as i64 + i64::from(lines)).clamp(0, max as i64) as usize;
                    self.touch();
                }
                "thread" if self.files.is_some() => {
                    if let Some(f) = &mut self.files {
                        f.scroll(i32::from(lines));
                    }
                    self.touch();
                }
                "thread" => self.scroll_by(-i32::from(lines)),
                _ => {}
            },
            Event::Changed { id, value } => match id.0.as_str() {
                "to" if self.new_mode => self.edit_recipient(value),
                _ => {}
            },
            Event::Submitted { id, value } => match id.0.as_str() {
                "to" if self.new_mode => {
                    if value != self.to_field {
                        self.edit_recipient(value);
                    }
                    self.choose_recipient();
                }
                _ => {}
            },
            Event::Cancelled { id } => match id.0.as_str() {
                "to" if self.new_mode => self.cancel_new(),
                _ => {}
            },
            _ => {}
        }
    }

    pub fn intercept(&mut self, key: KeyEvent) -> bool {
        if let Some(f) = &mut self.files {
            let outcome = f.key(key, self.graphical);
            if outcome == crate::files::Outcome::Ignored {
                // Cells: the CORE modal moves and activates; the app keeps
                // its other keys out of the way.
                return self.graphical && !matches!(key.code, KeyCode::Tab | KeyCode::BackTab | KeyCode::F(_));
            }
            self.files_outcome(Some(outcome));
            return true;
        }
        if self.viewer.is_some() {
            return self.viewer_key(key);
        }
        if self.menu_key(key) {
            return true;
        }
        if self.reaction_key(key) {
            return true;
        }
        if self.dock && self.graphical && key.modifiers == KeyModifiers::CONTROL && key.code == KeyCode::Char('f') {
            self.handle(Event::Command("search".into()));
            return true;
        }
        let ctrl_v = key.code == KeyCode::Char('v') && key.modifiers == starcore::crossterm::event::KeyModifiers::CONTROL;
        if ctrl_v && matches!(self.focused.as_str(), "composer" | "thread") {
            if self.focused == "thread" {
                self.focus("composer");
            }
            self.paste_local();
            return true;
        }
        if self.focused == "composer" {
            match key.code {
                KeyCode::PageUp => self.scroll_by(8),
                KeyCode::PageDown => self.scroll_by(-8),
                KeyCode::Tab | KeyCode::BackTab | KeyCode::F(_) => return false,
                // Backspace in an empty field takes back the last file.
                KeyCode::Backspace if self.draft.editor.text.is_empty() && !self.draft.attachments.is_empty() => {
                    self.draft.attachments.pop();
                    self.touch();
                }
                _ => match self.draft.editor.key(key) {
                    edit::Action::Pass => return false,
                    edit::Action::Send => self.send(),
                    edit::Action::Cancel => self.focus(if self.new_mode { "to" } else { "chats" }),
                    edit::Action::Handled => self.touch(),
                },
            }
            return true;
        }
        match (self.focused.as_str(), key.code) {
            ("to", KeyCode::Up) => {
                self.sugg_sel = self.sugg_sel.saturating_sub(1);
                self.touch();
                true
            }
            ("to", KeyCode::Down) => {
                let n = self.suggestions().len();
                if n > 0 {
                    self.sugg_sel = (self.sugg_sel + 1).min(n - 1);
                }
                self.touch();
                true
            }
            _ => false,
        }
    }

    /// Pasted text goes into the composer when it has focus.
    pub fn paste(&mut self, text: &str) -> bool {
        if self.focused != "composer" {
            return false;
        }
        if let Some(paths) = crate::attach::paths_in(text).filter(|_| self.can_attach()) {
            self.attach_paths(self.draft.id, &paths, None);
            return true;
        }
        self.draft.editor.insert(text);
        self.touch();
        true
    }
    /// Open the Add files picker where it was last left.
    pub fn open_files(&mut self) {
        if !self.can_attach() {
            self.status = "Open a conversation to add files".into();
            self.touch();
            return;
        }
        let dir = self.files_dir.clone().filter(|d| d.is_dir()).unwrap_or_else(crate::files::start_dir);
        self.files = Some(crate::files::Picker::open(dir));
        self.picker = None;
        self.tapbar = None;
        self.focus(if self.graphical { "thread" } else { "files-table" });
    }
    pub fn close_files(&mut self) {
        if let Some(f) = self.files.take() {
            self.files_dir = Some(f.dir);
        }
        self.focus("composer");
    }
    fn files_outcome(&mut self, outcome: Option<crate::files::Outcome>) {
        use crate::files::Outcome;
        match outcome {
            Some(Outcome::Send(paths)) => {
                self.close_files();
                self.attach_paths(self.draft.id, &paths, None);
            }
            Some(Outcome::Close) => self.close_files(),
            _ => self.touch(),
        }
    }
    /// Whether files can be added now: a conversation or recipient is open.
    pub fn can_attach(&self) -> bool {
        self.connected && self.viewer.is_none() && (self.thread_key.is_some() || self.recipient.is_some())
    }

    /// Add files to the composer, reporting any that cannot be sent.
    fn attach_paths(&mut self, id: u64, paths: &[PathBuf], hold: Option<Arc<dyn std::any::Any + Send + Sync>>) {
        let Some(draft) = self.draft_mut(id) else {
            return;
        };
        let mut problems = vec![];
        for path in paths {
            match crate::attach::Outgoing::open(path, hold.clone()) {
                Ok(file) => draft.attachments.push(file),
                Err(e) => problems.push(e),
            }
        }
        if id != self.draft.id {
            return;
        }
        self.status = match problems.len() {
            0 => String::new(),
            1 => problems.remove(0),
            n => format!("{n} files cannot be sent: {}", problems.join("; ")),
        };
        self.focus("composer");
        self.touch();
    }

    /// One drag-and-drop message from the terminal.
    pub fn drop_input(&mut self, text: &str) -> bool {
        use starcore::terminal_graphics::drop_target::DropEvent;
        // A switch clears our highlight, even if CORE still holds the
        // preceding drag position. Reject release over a different draft.
        let can = self.can_attach() && (self.drops.hover().is_none() || self.drop_hover);
        let Some(event) = self.drops.input(text, |_, _| can) else {
            return false;
        };
        match event {
            DropEvent::Hover(at) => self.drop_hover = at.is_some(),
            DropEvent::Started => {
                self.drop_target = Some(self.draft.id);
                self.drop_hover = false;
                self.status = "Reading the dropped files…".into();
            }
            DropEvent::Receiving { files } => {
                if self.drop_target == Some(self.draft.id) {
                    self.status = format!("Receiving {files} file{}…", if files == 1 { "" } else { "s" });
                }
            }
            DropEvent::Files(files) => {
                let paths = files.paths.clone();
                let hold: Option<Arc<dyn std::any::Any + Send + Sync>> =
                    files.staged().then(|| Arc::new(files) as Arc<dyn std::any::Any + Send + Sync>);
                if let Some(id) = self.drop_target.take() {
                    self.attach_paths(id, &paths, hold);
                }
            }
            DropEvent::Failed(e) => {
                self.drop_hover = false;
                if self.drop_target.take() == Some(self.draft.id) {
                    self.status = format!("Drop failed: {e}");
                }
            }
        }
        self.touch();
        true
    }

    fn paste_destination(&self) -> PasteTarget {
        PasteTarget { draft: self.draft.id, field: self.focused.clone(), files: self.can_attach() }
    }

    /// Complete against the initiating draft, even when it is now offscreen.
    fn pasted(&mut self, target: PasteTarget, items: Vec<(String, Vec<u8>)>) {
        use crate::attach;
        let id = target.draft;
        if self.draft_mut(id).is_none() {
            return;
        }
        const URIS: &str = "text/uri-list";
        let get = |pred: &dyn Fn(&str) -> bool| items.iter().find(|(m, d)| pred(m) && !d.is_empty()).map(|(m, d)| (m.as_str(), d.as_slice()));
        let uris = get(&|m| m == URIS);
        let image = get(&|m| m.starts_with("image/"));
        let plain = get(&|m| !m.starts_with("image/") && m != URIS)
            .map(|(_, d)| String::from_utf8_lossy(d).into_owned());
        // Files copied on another computer name paths only it has.
        let remote_files = uris.is_some_and(|(_, d)| {
            let list = String::from_utf8_lossy(d);
            let mut lines = list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).peekable();
            lines.peek().is_some() && lines.all(|l| l.starts_with("file://"))
        });
        if target.files {
            if let Some(paths) = uris.and_then(|(_, d)| attach::paths_in(&String::from_utf8_lossy(d))) {
                self.attach_paths(id, &paths, None);
                return;
            }
        }
        if let Some(text) = plain.filter(|t| !remote_files && !t.is_empty()) {
            // A delayed paste must never be replayed into a different field.
            if target.field == "composer" {
                if let Some(paths) = attach::paths_in(&text).filter(|_| target.files) {
                    self.attach_paths(id, &paths, None);
                } else if let Some(draft) = self.draft_mut(id) {
                    draft.editor.insert(&text);
                }
            } else if id == self.draft.id && self.focused == target.field {
                self.reinject = Some(text);
            }
        } else if let Some((mime, bytes)) = image.filter(|_| target.files) {
            let name = format!("Pasted image.{}", attach::image_extension(mime));
            match attach::stage(bytes, &name) {
                Ok(file) => {
                    if let Some(draft) = self.draft_mut(id) {
                        draft.attachments.push(file);
                    }
                    if id == self.draft.id {
                        self.status.clear();
                        self.focus("composer");
                    }
                }
                Err(e) if id == self.draft.id => self.status = e,
                Err(_) => {}
            }
        } else if remote_files && id == self.draft.id {
            self.status = "Those files are on another computer: drag them into the window instead".into();
        }
    }

    /// ctrl+v. Kitty pastes on ctrl+shift+v, with paste events that read
    /// pictures too; ctrl+v reaches the app as a key, so on this computer's
    /// own Wayland desktop it reads the clipboard with wl-paste instead.
    pub fn paste_local(&mut self) {
        if std::env::var_os("WAYLAND_DISPLAY").is_none() || std::env::var_os("SSH_CONNECTION").is_some() {
            self.status = "Paste with ctrl+shift+v".into();
            self.touch();
            return;
        }
        let files = self.can_attach();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(crate::attach::wl_clipboard(files)).ok());
        let target = PasteTarget { field: "composer".into(), ..self.paste_destination() };
        self.local_pastes.push((target, rx));
    }

    /// A clipboard read spans both a MIME offer and its data response.
    /// Only non-composer fields still need text reinjected through CORE.
    pub fn clipboard_input(&mut self, text: &str) -> bool {
        use crate::attach;
        use starcore::terminal_graphics::clipboard::PasteEvent;
        const URIS: &str = "text/uri-list";
        // CORE reports Offered only at DONE. Bind the destination at the
        // first frame, before focus or recipient can change mid-offer.
        let header = text.split(';').next().unwrap_or_default();
        let has = |field| header.split(':').any(|part| part == field);
        if has("type=read") && !has("id=starpaste")
            && (has("status=OK") || (has("status=DATA") && self.paste_offer.is_none()))
        {
            self.paste_offer = Some(self.paste_destination());
        }
        let Some(event) = self.clipboard.input(text) else {
            return false;
        };
        match event {
            PasteEvent::Offered(types) => {
                let Some(target) = self.paste_offer.take() else {
                    return true;
                };
                // CORE uses a single read ID. Never overwrite a pending read.
                if self.clipboard.busy() || self.draft_mut(target.draft).is_none() {
                    return true;
                }
                let mut want = vec![];
                if target.files {
                    if types.iter().any(|t| t == URIS) {
                        want.push(URIS);
                    }
                    want.extend(attach::best_image(&types));
                }
                want.extend(attach::text_type(&types));
                if want.is_empty() {
                    if target.draft == self.draft.id {
                        self.status = "Nothing on the clipboard can be pasted here".into();
                    }
                } else {
                    self.paste_target = Some(target);
                    self.clipboard.read(&want);
                }
            }
            PasteEvent::Data(items) => {
                if let Some(target) = self.paste_target.take() {
                    self.pasted(target, items);
                }
            }
            PasteEvent::Failed(e) => {
                let target = if has("id=starpaste") {
                    self.paste_target.take()
                } else {
                    self.paste_offer.take()
                };
                if target.is_some_and(|t| t.draft == self.draft.id) {
                    self.status = format!("Paste failed: {e}");
                }
            }
        }
        self.touch();
        true
    }

    /// Terminal messages for the frontend: clipboard copies, drop answers and
    /// clipboard reads.
    pub fn take_effects(&mut self) -> Vec<starcore::terminal_graphics::protocol::ServerMessage> {
        let mut out: Vec<_> = self
            .outbox
            .drain(..)
            .map(|text| starcore::terminal_graphics::protocol::ServerMessage::Clipboard { text })
            .collect();
        out.extend(self.browser.drain().map(|message| starcore::terminal_graphics::protocol::ServerMessage::FrontendAction { message }));
        out.extend(self.drops.effects());
        out.extend(self.clipboard.effects());
        out.append(&mut self.media_out);
        if let Some(v) = &mut self.video {
            out.extend(v.host.effects());
        }
        out
    }

    /// The composer's text wrapped as it is drawn.
    pub fn composer_rows(&self) -> Vec<(usize, usize)> {
        match self.composer_fit {
            Some((width, size)) => edit::rows_fit(&self.draft.editor.text, |t| {
                starcore::terminal_graphics::text::ui_sans_width(t, size, false) <= width
            }),
            None => edit::rows(&self.draft.editor.text, self.composer_cols),
        }
    }
    // A stale frame must never submit the newly selected recipient's draft.
    pub fn dock_send_button(&mut self, rect: [f32; 4]) -> bool {
        let ready = self.connected && (!self.draft.editor.text.trim().is_empty() || !self.draft.attachments.is_empty())
            && (self.recipient.is_some() || self.open_convo().is_some());
        self.dock_send = ready.then_some((self.draft.id, rect));
        ready
    }

    fn composer_pointer(&mut self, x: u16, y: u16) {
        // The send button sits at the right end.
        let k = if self.graphical { self.scale.max(0.1) } else { 1.0 };
        let right = f32::from(self.composer_width) / k;
        let (lx, ly) = (f32::from(x) / k, f32::from(y) / k);
        if let Some(i) = self.chip_hits.iter().position(|&[cx, cy, cw, ch]| lx >= cx && lx < cx + cw && ly >= cy && ly < cy + ch) {
            if i < self.draft.attachments.len() {
                self.draft.attachments.remove(i);
                self.touch();
            }
            return;
        }
        if self.graphical {
            let right = if self.dock {
                if let Some((id, [x, y, w, h])) = self.dock_send {
                    if lx >= x && lx < x + w && ly >= y && ly < y + h {
                        if self.connected && id == self.draft.id { self.send(); }
                        return;
                    }
                }
                right - crate::draw::SEND_W
            } else { right };
            let [sx, _, sw, _] = crate::draw::smiley_box(right);
            if lx >= sx && lx < sx + sw {
                self.toggle_picker(crate::react::Target::Composer);
                return;
            }
        }
        if self.graphical {
            // The + button: choose files to send.
            if lx < crate::draw::PLUS_RIGHT {
                self.open_files();
            }
        } else if f32::from(x) > right - 4.0 {
            self.send();
        }
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if self.audio.as_mut().is_some_and(|a| a.poll()) {
            self.touch();
            changed = true;
        }
        if self.files.as_mut().is_some_and(|f| f.poll()) {
            if let Some(f) = &self.files {
                self.files_dir = Some(f.dir.clone());
            }
            self.touch();
            changed = true;
        }
        if let Some(v) = &mut self.video {
            let [_, _, bw, bh] = self.viewer_box;
            v.host.set_bounds(bw as u32, bh as u32);
        }
        let mut i = 0;
        while i < self.local_pastes.len() {
            let read = match self.local_pastes[i].1.try_recv() {
                Ok(read) => read,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    i += 1;
                    continue;
                }
                Err(_) => Err("Clipboard read cancelled".into()),
            };
            let (target, _) = self.local_pastes.remove(i);
            match read {
                Ok(items) => self.pasted(target, items),
                Err(e) if target.draft == self.draft.id => self.status = e,
                Err(_) => {}
            }
            self.touch();
            changed = true;
        }
        while let Ok(update) = self.rx.try_recv() {
            self.apply(update);
            changed = true;
        }
        if self.status != self.status_seen.0 {
            self.status_seen = (self.status.clone(), Instant::now());
        } else if !self.status.is_empty() && self.status_seen.1.elapsed() > STATUS_FOR {
            self.status.clear();
            self.status_seen.0.clear();
            self.touch();
            changed = true;
        }
        let minute = jiff::Timestamp::now().as_second() / 60;
        if minute != self.minute {
            self.minute = minute;
            self.touch();
            changed = true;
        }
        // Track local read changes as well as incoming updates, independently
        // of whether the hidden viewer is currently requesting frames.
        if self.panel_unread.as_ref().is_some_and(|(_, rev, _)| *rev != self.rev) {
            let count = self.total_unread();
            if let Some((path, rev, last)) = &mut self.panel_unread {
                *rev = self.rev;
                if *last != Some(count) {
                    *last = Some(count);
                    let _ = starcore::fs::write_private(path, count.to_string().as_bytes());
                }
            }
        }
        changed
    }

    pub fn closed(&self) -> bool {
        self.quit
    }
    pub fn take_focus(&self) -> Option<Id> {
        self.focus_target.take()
    }
}

fn look_path() -> Option<PathBuf> {
    state_path("theme")
}
fn load_look() -> crate::draw::Look {
    look_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| crate::draw::Look::parse(&s))
        .unwrap_or_default()
}
fn sidebar_path() -> Option<PathBuf> {
    state_path("sidebar")
}
fn load_sidebar() -> u16 {
    sidebar_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse().ok())
        .map(|n: u16| n.clamp(SIDEBAR_MIN, 120))
        .unwrap_or(SIDEBAR_DEFAULT)
}
fn save_sidebar(cols: u16) {
    if let Some(path) = sidebar_path() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        std::fs::write(path, cols.to_string()).ok();
    }
}
/// In seen.json: unread until opened, whatever the Mac says.
const MARKED_UNREAD: i64 = -1;

fn state_path(name: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join("starmessages").join(name))
}
fn load_state<T: serde::de::DeserializeOwned + Default>(name: &str) -> T {
    state_path(name)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn save_state<T: serde::Serialize>(name: &str, value: &T) {
    if let Some(path) = state_path(name) {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        if let Ok(json) = serde_json::to_string(value) {
            std::fs::write(path, json).ok();
        }
    }
}
fn load_seen() -> HashMap<String, i64> {
    load_state("seen.json")
}
fn save_seen(seen: &HashMap<String, i64>) {
    save_state("seen.json", seen);
}

/// A sending message as shown: its text, then its files.
fn echo(p: &Pending) -> String {
    let files = p.files.iter().map(|f| format!("📎 {f}")).collect::<Vec<_>>().join("\n");
    match (p.text.is_empty(), files.is_empty()) {
        (_, true) => p.text.clone(),
        (true, false) => files,
        (false, false) => format!("{files}\n{}", p.text),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use starcore::terminal_graphics::protocol::ServerMessage;

    fn b64(s: &[u8]) -> String {
        crate::mac::base64(s)
    }

    pub fn demo() -> App {
        let mut app = App::new(None);
        app.settle();
        app.open_first();
        app
    }

    fn wait(app: &mut App, done: impl Fn(&App) -> bool) {
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        while !done(app) && Instant::now() < deadline {
            app.tick();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn videos_play_in_the_viewer_when_the_frontend_can_decode_them() {
        use starcore::terminal_graphics::protocol::ServerMessage;
        let shot = Shot { id: 7, video: true, link: None, name: "clip.mov".into(), from: String::new(), date: 0 };
        let mut app = demo();
        app.graphical = true;
        app.viewer = Some(Viewer { items: vec![shot.clone()], index: 0 });
        // Without a decoder the viewer leaves videos to mpv.
        app.play_current();
        assert!(app.video_wanted.is_none());
        app.media_capabilities(true, true);
        app.play_current();
        assert_eq!(app.video_wanted, Some(7));
        let file = std::env::temp_dir().join(format!("starmessages-video-{}.mov", std::process::id()));
        std::fs::write(&file, b"not really a movie").unwrap();
        app.apply(Update::Video(7, Ok(file.clone())));
        let image = app.video.as_ref().map(Playing::image);
        assert_eq!(image.as_deref(), Some("video-1-1"));
        assert!(app.take_effects().iter().any(|e| matches!(e, ServerMessage::Media { .. })));
        app.close_viewer();
        assert!(app.video.is_none());
        let closed = app.take_effects();
        assert!(closed.iter().any(|e| matches!(e, ServerMessage::Media { message } if format!("{message:?}").starts_with("Close"))));
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn the_native_composer_wraps_by_measured_width() {
        use starcore::terminal_graphics::text::ui_sans_width;
        let mut app = demo();
        app.draft.editor.insert("iiiiiiiiii iiiiiiiiii iiiiiiiiii mmmmmmmmmm mmmmmmmmmm");
        app.composer_fit = Some((200.0, 13.0));
        let rows = app.composer_rows();
        assert!(rows.len() > 1);
        for &(a, b) in &rows {
            assert!(ui_sans_width(app.draft.editor.text[a..b].trim_end(), 13.0, false) <= 200.0);
        }
        // Narrow letters share a row that wide ones would not.
        assert!(app.draft.editor.text[rows[0].0..rows[0].1].matches('i').count() > 20);
    }

    #[test]
    fn a_pasted_picture_is_sent_and_its_echo_retires() {
        let mut app = demo();
        let pw = b64(b"pw");
        app.clipboard_input(&format!("type=read:status=OK:pw={pw}"));
        app.clipboard_input(&format!("type=read:status=DATA:mime={}:pw={pw};{}", b64(b"."), b64(b"image/png text/html")));
        app.clipboard_input(&format!("type=read:status=DONE:pw={pw}"));
        let effects = app.take_effects();
        let Some(ServerMessage::Osc5522 { payload: Some(want), .. }) = effects.first() else {
            panic!("no clipboard read: {effects:?}");
        };
        assert_eq!(want, &b64(b"image/png"));
        app.clipboard_input("type=read:status=OK:id=starpaste");
        app.clipboard_input(&format!("type=read:status=DATA:id=starpaste:mime={};{}", b64(b"image/png"), b64(b"\x89PNG")));
        app.clipboard_input("type=read:status=DONE:id=starpaste");
        assert_eq!(app.draft.attachments.len(), 1);
        assert_eq!(app.draft.attachments[0].name, "Pasted image.png");
        let staged = app.draft.attachments[0].path.clone();

        app.draft.editor.insert("look");
        app.send();
        assert!(app.draft.attachments.is_empty());
        assert_eq!(app.pending_messages()[0].text(), "📎 Pasted image.png\nlook");
        wait(&mut app, |app| app.pending.is_empty());
        assert!(app.pending.is_empty(), "echo stayed");
        assert!(app.thread.iter().any(|m| m.from_me && m.attachments.iter().any(|a| a.name == "Pasted image.png")));
        // The worker has let go of the pasted copy.
        wait(&mut app, |_| !staged.exists());
        assert!(!staged.exists());
    }

    #[test]
    fn a_picture_read_off_the_clipboard_is_attached() {
        // What ctrl+v gets from wl-paste after a screenshot.
        let mut app = demo();
        app.focus("composer");
        app.pasted(app.paste_destination(), vec![("image/png".into(), b"\x89PNG\r\n".to_vec())]);
        assert_eq!(app.draft.attachments.len(), 1);
        assert_eq!(app.draft.attachments[0].name, "Pasted image.png");
        assert!(app.reinject.is_none());
    }

    #[test]
    fn pasted_text_goes_on_as_a_paste_and_file_paths_attach() {
        let mut app = demo();
        let pw = b64(b"pw");
        app.clipboard_input(&format!("type=read:status=OK:pw={pw}"));
        app.clipboard_input(&format!("type=read:status=DATA:mime={}:pw={pw};{}", b64(b"."), b64(b"text/plain")));
        app.clipboard_input(&format!("type=read:status=DONE:pw={pw}"));
        app.take_effects();
        app.clipboard_input(&format!("type=read:status=DATA:id=starpaste:mime={};{}", b64(b"text/plain"), b64(b"hi there")));
        app.clipboard_input("type=read:status=DONE:id=starpaste");
        assert_eq!(app.reinject.as_deref(), Some("hi there"));
        assert!(app.draft.attachments.is_empty());

        let file = std::env::temp_dir().join(format!("starmessages-app-test-{}.txt", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        app.focused = "composer".into();
        assert!(app.paste(&format!("file://{}", file.display())));
        assert_eq!(app.draft.attachments.len(), 1);
        assert!(app.draft.editor.text.is_empty());
        // Backspace in the empty field takes it back.
        app.intercept(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert!(app.draft.attachments.is_empty());
        std::fs::remove_file(file).ok();
    }

    #[test]
    fn local_drops_attach_their_files() {
        let mut app = demo();
        app.drop_input("t=q:i=1");
        assert_eq!(app.take_effects().len(), 2);
        app.drop_input("t=m:x=10:y=10:o=1:i=1;text/uri-list");
        assert!(app.drop_hover);
        let file = std::env::temp_dir().join(format!("starmessages-drop-test-{}.pdf", std::process::id()));
        std::fs::write(&file, b"%PDF").unwrap();
        app.drop_input("t=M:x=10:y=10:i=1;text/uri-list");
        app.take_effects();
        let list = format!("file://{}\r\n", file.display());
        app.drop_input(&format!("t=r:x=1:i=1;{}", b64(list.as_bytes())));
        app.drop_input("t=r:x=1:i=1:m=0;");
        assert_eq!(app.draft.attachments.len(), 1, "status: {}", app.status);
        assert_eq!(app.draft.attachments[0].path, file);
        std::fs::remove_file(file).ok();
    }
}

#[cfg(test)]
mod draft_tests;

#[cfg(feature = "native-demo")]
pub(crate) mod native;
