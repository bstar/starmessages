//! Plain data shared by the backend and the interface. Nothing here talks to
//! the Mac; everything here can be built from fixtures.
use std::collections::HashMap;

/// Seconds between the Unix epoch and Apple's 2001-01-01 reference date.
const APPLE_EPOCH: i64 = 978_307_200;

/// Messages stores dates as nanoseconds since 2001 (seconds on old databases).
pub fn apple_to_unix(value: i64) -> i64 {
    if value == 0 {
        return 0;
    }
    let seconds = if value.abs() > 100_000_000_000 {
        value / 1_000_000_000
    } else {
        value
    };
    seconds + APPLE_EPOCH
}

/// A comparable key for a phone number or email address: lowercase email, or
/// the last ten digits of a phone number.
pub fn handle_key(handle: &str) -> String {
    let handle = handle.trim();
    if handle.contains('@') {
        return handle.to_lowercase();
    }
    let digits: String = handle.chars().filter(char::is_ascii_digit).collect();
    if digits.len() > 10 {
        digits[digits.len() - 10..].to_string()
    } else if digits.is_empty() {
        handle.to_lowercase()
    } else {
        digits
    }
}

/// Present a raw handle the way Messages does: +1 (555) 010-2231.
pub fn pretty_handle(handle: &str) -> String {
    let digits: String = handle.chars().filter(char::is_ascii_digit).collect();
    if handle.contains('@') || digits.is_empty() {
        return handle.to_string();
    }
    match digits.len() {
        11 if digits.starts_with('1') => format!(
            "+1 ({}) {}-{}",
            &digits[1..4],
            &digits[4..7],
            &digits[7..]
        ),
        10 => format!("({}) {}-{}", &digits[..3], &digits[3..6], &digits[6..]),
        _ => handle.to_string(),
    }
}

pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|w| w.chars().next().is_some_and(char::is_alphabetic))
        .collect();
    match words.as_slice() {
        [] => "#".into(),
        [one] => one.chars().next().unwrap().to_uppercase().collect(),
        [first, .., last] => first
            .chars()
            .next()
            .into_iter()
            .chain(last.chars().next())
            .flat_map(char::to_uppercase)
            .collect(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct Contacts {
    /// handle_key → display name.
    pub names: HashMap<String, String>,
    /// Every (name, raw handle) pair, for the new-message picker.
    pub entries: Vec<(String, String)>,
}
impl Contacts {
    pub fn insert(&mut self, name: String, handle: String) {
        if name.trim().is_empty() || handle.trim().is_empty() {
            return;
        }
        self.names
            .entry(handle_key(&handle))
            .or_insert_with(|| name.clone());
        self.entries.push((name, handle));
    }
    pub fn name(&self, handle: &str) -> Option<&str> {
        self.names.get(&handle_key(handle)).map(String::as_str)
    }
    pub fn display(&self, handle: &str) -> String {
        self.name(handle)
            .map(str::to_string)
            .unwrap_or_else(|| pretty_handle(handle))
    }
    pub fn first_name(&self, handle: &str) -> String {
        match self.name(handle) {
            Some(name) => name.split_whitespace().next().unwrap_or(name).to_string(),
            None => pretty_handle(handle),
        }
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    /// Contacts matching a typed prefix of any word in the name, or the handle.
    pub fn search(&self, query: &str, limit: usize) -> Vec<(String, String)> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        let mut seen = std::collections::HashSet::new();
        let mut out = vec![];
        for (name, handle) in &self.entries {
            let lower = name.to_lowercase();
            let hit = lower.starts_with(&q)
                || lower.split_whitespace().any(|w| w.starts_with(&q))
                || handle.to_lowercase().contains(&q);
            if hit && seen.insert(handle_key(handle)) {
                out.push((name.clone(), handle.clone()));
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }
}

/// One row of the chat table, before 1:1 chats with the same person merge.
#[derive(Clone, Debug, Default)]
pub struct ChatRow {
    pub id: i64,
    pub guid: String,
    pub identifier: String,
    pub name: String,
    pub service: String,
    pub group: bool,
    pub members: Vec<String>,
    pub date: i64,
    pub last_id: i64,
    pub preview: String,
    pub preview_from_me: bool,
    pub preview_sender: String,
    pub unread: u32,
}

/// What the conversation list shows: one per person, or one per group.
#[derive(Clone, Debug, Default)]
pub struct Convo {
    pub key: String,
    pub chat_ids: Vec<i64>,
    /// The chat GUID messages are sent to: the most recently used chat.
    pub send_guid: String,
    pub title: String,
    pub subtitle: String,
    pub initials: String,
    pub tone: usize,
    pub group: bool,
    pub members: Vec<String>,
    pub service: String,
    pub date: i64,
    pub last_id: i64,
    pub preview: String,
    pub unread: u32,
    /// The chat identifiers of every chat merged in (handles, or chat… for
    /// groups), which is what Messages' pins name.
    pub idents: Vec<String>,
    /// Pinned in Messages on the Mac.
    pub pinned: bool,
}
impl Convo {
    /// Whether a pin from Messages' settings names this conversation.
    pub fn named_by(&self, pin: &str) -> bool {
        let bare = pin.rsplit(';').next().unwrap_or(pin);
        self.send_guid == pin
            || self.idents.iter().any(|i| i == pin || i == bare)
            || (!self.group && self.key == format!("h:{}", handle_key(bare)))
    }
}

/// Mark the pinned conversations and put them first, in the order Messages
/// shows them; the rest stay newest first.
/// Pins made or taken away in this app, by conversation key, over the
/// Mac's own list: Messages offers no way to change that from outside.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PinEdits {
    pub pinned: Vec<String>,
    pub unpinned: Vec<String>,
}
impl PinEdits {
    pub fn set(&mut self, key: &str, pin: bool) {
        self.pinned.retain(|k| k != key);
        self.unpinned.retain(|k| k != key);
        if pin {
            self.pinned.push(key.to_string());
        } else {
            self.unpinned.push(key.to_string());
        }
    }
}

/// The Mac's pins first, in its order, then those pinned here.
pub fn order_pins(convos: &mut [Convo], pins: &[String], edits: &PinEdits) {
    let rank = |c: &Convo| {
        if edits.unpinned.contains(&c.key) {
            return usize::MAX;
        }
        pins.iter()
            .position(|p| c.named_by(p))
            .or_else(|| edits.pinned.iter().position(|k| *k == c.key).map(|i| pins.len() + i))
            .unwrap_or(usize::MAX)
    };
    for c in convos.iter_mut() {
        c.pinned = rank(c) != usize::MAX;
    }
    convos.sort_by(|a, b| rank(a).cmp(&rank(b)).then(b.date.cmp(&a.date)));
}
impl Convo {
    pub fn is_sms(&self) -> bool {
        self.service == "SMS" || self.service == "RCS"
    }
}

pub fn merge(rows: Vec<ChatRow>, contacts: &Contacts) -> Vec<Convo> {
    let mut order: Vec<String> = vec![];
    let mut by_key: HashMap<String, Convo> = HashMap::new();
    for row in rows {
        let key = if row.group {
            format!("g:{}", row.guid)
        } else {
            format!("h:{}", handle_key(&row.identifier))
        };
        let preview = preview_line(&row, contacts);
        let convo = by_key.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            Convo {
                key: key.clone(),
                ..Convo::default()
            }
        });
        convo.chat_ids.push(row.id);
        convo.idents.push(row.identifier.clone());
        convo.unread += row.unread;
        if row.date >= convo.date {
            convo.date = row.date;
            convo.last_id = row.last_id;
            convo.send_guid = row.guid.clone();
            convo.service = row.service.clone();
            convo.preview = preview;
            convo.group = row.group;
            convo.members = row.members.clone();
            convo.title = title_for(&row, contacts);
        }
    }
    let mut convos: Vec<Convo> = order
        .into_iter()
        .filter_map(|k| by_key.remove(&k))
        .collect();
    convos.sort_by(|a, b| b.date.cmp(&a.date));
    for convo in &mut convos {
        convo.initials = initials(&convo.title);
        convo.tone = tone_for(&convo.key);
        convo.subtitle = if convo.group {
            let mut names: Vec<String> = convo
                .members
                .iter()
                .map(|m| contacts.first_name(m))
                .collect();
            names.push("you".into());
            let last = names.pop().unwrap_or_default();
            format!("{} & {last}", names.join(", "))
        } else {
            let handle = convo.key.trim_start_matches("h:");
            let raw = convo
                .members
                .first()
                .cloned()
                .unwrap_or_else(|| handle.to_string());
            format!("{} · {}", service_label(&convo.service), pretty_handle(&raw))
        };
    }
    convos
}

pub fn service_label(service: &str) -> &'static str {
    match service {
        "SMS" => "Text Message",
        "RCS" => "RCS",
        _ => "iMessage",
    }
}

fn title_for(row: &ChatRow, contacts: &Contacts) -> String {
    if !row.name.trim().is_empty() {
        return row.name.trim().to_string();
    }
    if row.group {
        let names: Vec<String> = row.members.iter().map(|m| contacts.first_name(m)).collect();
        return match names.len() {
            0 => "Group".into(),
            1..=3 => names.join(", "),
            n => format!("{} & {} others", names[..2].join(", "), n - 2),
        };
    }
    contacts.display(&row.identifier)
}

fn preview_line(row: &ChatRow, contacts: &Contacts) -> String {
    let text = row.preview.replace(['\n', '\r'], " ");
    let text = text.trim();
    if row.group && !row.preview_from_me && !row.preview_sender.is_empty() {
        format!("{}: {text}", contacts.first_name(&row.preview_sender))
    } else {
        text.to_string()
    }
}

pub fn tone_for(key: &str) -> usize {
    key.bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ u32::from(b)) as usize
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    /// attachment.ROWID on the Mac; 0 when unknown.
    pub id: i64,
    pub name: String,
    pub mime: String,
    pub bytes: u64,
}
impl Attachment {
    pub fn is_image(&self) -> bool {
        self.mime.starts_with("image/")
    }
    pub fn is_video(&self) -> bool {
        self.mime.starts_with("video/")
    }
    /// Music and voice messages; a voice message's .caf has no MIME type.
    pub fn is_audio(&self) -> bool {
        let ext = self.name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        self.mime.starts_with("audio/")
            || (self.mime.is_empty() && ["caf", "amr", "m4a", "mp3", "wav", "aac", "opus", "ogg", "flac", "aiff"].contains(&ext.as_str()))
    }
    pub fn label(&self) -> String {
        let kind = if self.is_image() {
            "Photo"
        } else if self.mime.starts_with("video/") {
            "Video"
        } else if self.is_audio() {
            "Audio"
        } else {
            "File"
        };
        format!("{kind} · {} · {}", self.name, size_label(self.bytes))
    }
}
pub fn size_label(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.0} KB", bytes as f64 / 1e3),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tapback {
    Love,
    Like,
    Dislike,
    Laugh,
    Emphasize,
    Question,
    Emoji,
}
impl Tapback {
    pub fn from_code(code: i64) -> Option<Self> {
        Some(match code % 1000 {
            0 => Self::Love,
            1 => Self::Like,
            2 => Self::Dislike,
            3 => Self::Laugh,
            4 => Self::Emphasize,
            5 => Self::Question,
            6 => Self::Emoji,
            _ => return None,
        })
    }
    /// The six classic tapbacks, in Messages' order.
    pub const CLASSIC: [Tapback; 6] = [Self::Love, Self::Like, Self::Dislike, Self::Laugh, Self::Emphasize, Self::Question];
    /// How Messages shows it.
    pub fn emoji(self) -> &'static str {
        match self {
            Self::Love => "❤️",
            Self::Like => "👍",
            Self::Dislike => "👎",
            Self::Laugh => "😂",
            Self::Emphasize => "‼️",
            Self::Question => "❓",
            Self::Emoji => "🙂",
        }
    }
    pub fn code(self) -> i64 {
        match self {
            Self::Love => 0,
            Self::Like => 1,
            Self::Dislike => 2,
            Self::Laugh => 3,
            Self::Emphasize => 4,
            Self::Question => 5,
            Self::Emoji => 6,
        }
    }
    #[allow(dead_code)]
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Love => "♥",
            Self::Like => "▲",
            Self::Dislike => "▼",
            Self::Laugh => "ha",
            Self::Emphasize => "!!",
            Self::Question => "?",
            Self::Emoji => "☺",
        }
    }
}

/// What a reaction says: a classic tapback or any emoji.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum React {
    Tap(Tapback),
    Emoji(String),
}
impl React {
    pub fn shown(&self) -> &str {
        match self {
            Self::Tap(t) => t.emoji(),
            Self::Emoji(e) => e,
        }
    }
    pub fn of(r: &Reaction) -> Self {
        if !r.emoji.is_empty() {
            Self::Emoji(r.emoji.clone())
        } else {
            Self::Tap(r.kind)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub kind: Tapback,
    pub emoji: String,
    pub from_me: bool,
    pub sender: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Text(String),
    /// Group renames, people joining or leaving, unsent messages.
    Event(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub id: i64,
    pub guid: String,
    pub date: i64,
    pub from_me: bool,
    pub sender: String,
    pub service: String,
    pub body: Body,
    pub attachments: Vec<Attachment>,
    pub reactions: Vec<Reaction>,
    pub read_at: i64,
    pub delivered: bool,
    pub failed: bool,
    pub edited: bool,
    /// Optimistic local echo while osascript runs.
    pub pending: bool,
    pub link: Option<LinkPreview>,
    pub reply: Option<Reply>,
}
impl Message {
    pub fn text(&self) -> &str {
        match &self.body {
            Body::Text(t) | Body::Event(t) => t,
        }
    }
    pub fn is_event(&self) -> bool {
        matches!(self.body, Body::Event(_))
    }
    pub fn is_sms(&self) -> bool {
        self.service == "SMS" || self.service == "RCS"
    }
}

/// Raw message row as the thread query returns it, before reactions fold in.
#[derive(Clone, Debug, Default)]
pub struct RawMessage {
    pub id: i64,
    pub guid: String,
    pub date: i64,
    pub text: String,
    pub from_me: bool,
    pub sender: String,
    pub service: String,
    pub item_type: i64,
    pub group_title: String,
    pub group_action: i64,
    pub assoc_type: i64,
    pub assoc_guid: String,
    pub assoc_emoji: String,
    pub read_at: i64,
    pub delivered: bool,
    pub failed: bool,
    pub retracted: bool,
    pub edited: bool,
    pub attachments: Vec<Attachment>,
    /// A link preview Messages made, with its pictures as hidden attachments.
    pub link: Option<LinkPreview>,
    /// The message this one replies to, inline.
    pub reply: Option<RawReply>,
}

/// The message a reply answers, as the thread query finds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawReply {
    pub guid: String,
    pub text: String,
    pub from_me: bool,
    pub sender: String,
}

/// Who and what a reply answers, ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub guid: String,
    pub who: String,
    pub text: String,
}

/// A rich link: what Messages shows for a URL on its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkPreview {
    pub url: String,
    pub title: String,
    pub site: String,
    /// The preview picture, an attachment ROWID.
    pub image: Option<i64>,
    /// The page has a video to play (YouTube and the like).
    pub video: bool,
}

/// Read a message's `payload_data`: an NSKeyedArchiver plist holding
/// LPLinkMetadata. Its pictures point by index into the message's hidden
/// attachments, `hidden`, in ROWID order.
pub fn parse_rich_link(payload: &[u8], hidden: &[i64]) -> Option<LinkPreview> {
    use plist::Value;
    let root = Value::from_reader(std::io::Cursor::new(payload)).ok()?;
    let root = root.as_dictionary()?;
    let objects = root.get("$objects")?.as_array()?;
    fn deref<'a>(objects: &'a [Value], v: &'a Value) -> Option<&'a Value> {
        match v {
            Value::Uid(u) => objects.get(u.get() as usize).filter(|o| o.as_string() != Some("$null")),
            other => Some(other),
        }
    }
    let get = |v| deref(objects, v);
    let top = get(root.get("$top")?.as_dictionary()?.get("root")?)?.as_dictionary()?;
    let meta = get(top.get("richLinkMetadata")?)?.as_dictionary()?;
    let text = |key: &str| meta.get(key).and_then(get).and_then(Value::as_string).unwrap_or_default().trim().to_string();
    let url = |key: &str| {
        let u = meta.get(key).and_then(get)?.as_dictionary()?;
        u.get("NS.relative").and_then(get)?.as_string().map(str::to_string)
    };
    let url = url("URL").or_else(|| url("originalURL"))?;
    let image = meta
        .get("image")
        .and_then(get)
        .and_then(Value::as_dictionary)
        .and_then(|d| d.get("richLinkImageAttachmentSubstituteIndex")?.as_unsigned_integer())
        .and_then(|i| hidden.get(i as usize).copied());
    let video = ["video", "videos", "videoMetadata"].iter().any(|k| meta.get(k).and_then(get).is_some());
    let mut site = text("siteName");
    if site.is_empty() {
        site = host_of(&url);
    }
    Some(LinkPreview { title: text("title"), site, image, video, url })
}

/// `www.youtube.com` from a URL, without the `www.`.
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

/// Fold tapbacks onto their targets and turn system rows into events. Input
/// is in chronological order.
pub fn build_thread(raw: Vec<RawMessage>, contacts: &Contacts) -> Vec<Message> {
    let mut out: Vec<Message> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    for r in raw {
        if (2000..=2006).contains(&r.assoc_type) || (3000..=3006).contains(&r.assoc_type) {
            let target = r
                .assoc_guid
                .rsplit_once('/')
                .map(|(_, g)| g)
                .or_else(|| r.assoc_guid.strip_prefix("bp:"))
                .unwrap_or(&r.assoc_guid)
                .to_string();
            let Some(&at) = index.get(&target) else {
                continue;
            };
            let Some(kind) = Tapback::from_code(r.assoc_type) else {
                continue;
            };
            let reactions = &mut out[at].reactions;
            reactions.retain(|x| !(x.from_me == r.from_me && x.sender == r.sender));
            if r.assoc_type < 3000 {
                reactions.push(Reaction {
                    kind,
                    emoji: r.assoc_emoji.clone(),
                    from_me: r.from_me,
                    sender: r.sender.clone(),
                });
            }
            continue;
        }
        if r.assoc_type != 0 {
            // Stickers, polls and other associated rows have no bubble of their own.
            continue;
        }
        let who = if r.from_me {
            "You".to_string()
        } else {
            contacts.first_name(&r.sender)
        };
        let body = if r.retracted {
            Body::Event(format!("{who} unsent a message"))
        } else {
            match r.item_type {
                0 => {
                    let text = r.text.replace('\u{fffc}', "").trim().to_string();
                    if text.is_empty() && r.attachments.is_empty() && r.link.is_none() {
                        continue;
                    }
                    Body::Text(text)
                }
                1 => Body::Event(if r.group_action == 1 {
                    format!("{who} removed someone from the conversation")
                } else {
                    format!("{who} added someone to the conversation")
                }),
                2 if !r.group_title.is_empty() => {
                    Body::Event(format!("{who} named the conversation “{}”", r.group_title))
                }
                3 => Body::Event(format!("{who} left the conversation")),
                _ => continue,
            }
        };
        let reply = r.reply.as_ref().map(|o| Reply {
            guid: o.guid.clone(),
            who: if o.from_me {
                "You".into()
            } else if o.sender.is_empty() {
                String::new()
            } else {
                contacts.first_name(&o.sender)
            },
            text: o.text.replace('\u{fffc}', "").trim().to_string(),
        });
        index.insert(r.guid.clone(), out.len());
        out.push(Message {
            id: r.id,
            guid: r.guid,
            date: r.date,
            from_me: r.from_me,
            sender: r.sender,
            service: r.service,
            body,
            attachments: r.attachments,
            reactions: vec![],
            read_at: r.read_at,
            delivered: r.delivered,
            failed: r.failed,
            edited: r.edited,
            pending: false,
            link: r.link,
            reply,
        });
    }
    out
}

/// Extract the string from an NSAttributedString typedstream archive.
pub fn decode_attributed_body(bytes: &[u8]) -> Option<String> {
    let marker = b"NSString";
    let start = bytes.windows(marker.len()).position(|w| w == marker)? + marker.len();
    let plus = bytes[start..].iter().take(16).position(|&b| b == b'+')? + start + 1;
    let tag = *bytes.get(plus)?;
    let (len, skip) = match tag {
        0x81 => (
            usize::from(u16::from_le_bytes([*bytes.get(plus + 1)?, *bytes.get(plus + 2)?])),
            3,
        ),
        0x82 => (
            u32::from_le_bytes([
                *bytes.get(plus + 1)?,
                *bytes.get(plus + 2)?,
                *bytes.get(plus + 3)?,
                *bytes.get(plus + 4)?,
            ]) as usize,
            5,
        ),
        n => (usize::from(n), 1),
    };
    let from = plus + skip;
    let to = from.checked_add(len)?.min(bytes.len());
    Some(String::from_utf8_lossy(&bytes[from..to]).into_owned())
}

pub fn from_hex(hex: &str) -> Vec<u8> {
    hex.as_bytes()
        .chunks_exact(2)
        .filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    /// An archive shaped like Messages' URL balloon payload.
    fn balloon(video: bool) -> Vec<u8> {
        use plist::{Dictionary, Uid, Value};
        let uid = |n| Value::Uid(Uid::new(n));
        let dict = |pairs: Vec<(&str, Value)>| {
            let mut d = Dictionary::new();
            for (k, v) in pairs {
                d.insert(k.into(), v);
            }
            Value::Dictionary(d)
        };
        let mut meta = vec![("URL", uid(3)), ("title", uid(5)), ("siteName", uid(6)), ("image", uid(7)), ("icon", uid(0))];
        if video {
            meta.push(("video", uid(8)));
        }
        let objects = vec![
            Value::String("$null".into()),
            dict(vec![("richLinkMetadata", uid(2))]),
            dict(meta),
            dict(vec![("NS.base", uid(0)), ("NS.relative", uid(4))]),
            Value::String("https://video.example.com/watch?v=1".into()),
            Value::String("A long walk".into()),
            Value::String("Example Video".into()),
            dict(vec![("richLinkImageAttachmentSubstituteIndex", Value::Integer(1.into()))]),
            dict(vec![("URL", uid(3))]),
        ];
        let root = dict(vec![
            ("$top", dict(vec![("root", uid(1))])),
            ("$objects", Value::Array(objects)),
            ("$archiver", Value::String("NSKeyedArchiver".into())),
        ]);
        let mut out = vec![];
        root.to_writer_binary(&mut out).unwrap();
        out
    }

    #[test]
    fn a_url_balloon_becomes_a_preview() {
        let l = parse_rich_link(&balloon(true), &[71, 72]).unwrap();
        assert_eq!(l.url, "https://video.example.com/watch?v=1");
        assert_eq!(l.title, "A long walk");
        assert_eq!(l.site, "Example Video");
        assert_eq!(l.image, Some(72), "index 1 of the hidden attachments");
        assert!(l.video);
        let l = parse_rich_link(&balloon(false), &[71]).unwrap();
        assert!(!l.video);
        assert_eq!(l.image, None, "no attachment at that index");
        assert!(parse_rich_link(b"not a plist", &[]).is_none());
        assert_eq!(host_of("https://www.youtube.com/watch?v=x"), "youtube.com");
    }

    #[test]
    fn a_reply_names_what_it_answers() {
        let mut r = RawMessage { id: 2, guid: "B".into(), text: "Sure".into(), from_me: true, ..Default::default() };
        r.reply = Some(RawReply { guid: "A".into(), text: "Dinner?\u{fffc}".into(), from_me: false, sender: "+15550100000".into() });
        let out = build_thread(vec![r], &Contacts::default());
        let reply = out[0].reply.as_ref().unwrap();
        assert_eq!(reply.guid, "A");
        assert_eq!(reply.text, "Dinner?");
        assert!(!reply.who.is_empty());
    }

    use super::*;

    #[test]
    fn decodes_short_and_long_typedstream_strings() {
        let mut short = b"\x04\x0bstreamtyped\x81\xe8\x03\x84\x01@\x84\x84\x84\x12NSAttributedString\x00\x84\x84\x08NSObject\x00\x85\x92\x84\x84\x84\x08NSString\x01\x94\x84\x01+".to_vec();
        short.push(5);
        short.extend_from_slice(b"hello\x86");
        assert_eq!(decode_attributed_body(&short).as_deref(), Some("hello"));
        let text = "x".repeat(300);
        let mut long = b"..NSString\x01\x94\x84\x01+\x81".to_vec();
        long.extend_from_slice(&300u16.to_le_bytes());
        long.extend_from_slice(text.as_bytes());
        assert_eq!(decode_attributed_body(&long), Some(text));
    }

    #[test]
    fn handles_normalize_across_formats() {
        assert_eq!(handle_key("+1 (555) 010-2231"), handle_key("5550102231"));
        assert_eq!(handle_key("Maya@Example.com"), "maya@example.com");
        assert_eq!(pretty_handle("+15550102231"), "+1 (555) 010-2231");
        assert_eq!(initials("Maya Chen"), "MC");
        assert_eq!(initials("+1 555"), "#");
    }

    #[test]
    fn tapbacks_attach_to_their_message_and_can_be_removed() {
        let c = Contacts::default();
        let base = RawMessage {
            id: 1,
            guid: "A".into(),
            text: "Perfect. 7?".into(),
            sender: "+15550102231".into(),
            ..RawMessage::default()
        };
        let love = RawMessage {
            id: 2,
            guid: "B".into(),
            from_me: true,
            assoc_type: 2000,
            assoc_guid: "p:0/A".into(),
            ..RawMessage::default()
        };
        let thread = build_thread(vec![base.clone(), love.clone()], &c);
        assert_eq!(thread.len(), 1);
        assert_eq!(thread[0].reactions[0].kind, Tapback::Love);
        let undo = RawMessage {
            id: 3,
            guid: "C".into(),
            assoc_type: 3000,
            ..love.clone()
        };
        assert!(build_thread(vec![base, love, undo], &c)[0].reactions.is_empty());
    }

    #[test]
    fn one_to_one_chats_merge_across_services() {
        let c = Contacts::default();
        let rows = vec![
            ChatRow {
                id: 1,
                guid: "iMessage;-;+15550102231".into(),
                identifier: "+15550102231".into(),
                service: "iMessage".into(),
                date: 10,
                unread: 1,
                ..ChatRow::default()
            },
            ChatRow {
                id: 2,
                guid: "SMS;-;+15550102231".into(),
                identifier: "+1 555 010 2231".into(),
                service: "SMS".into(),
                date: 20,
                unread: 2,
                ..ChatRow::default()
            },
        ];
        let convos = merge(rows, &c);
        assert_eq!(convos.len(), 1);
        assert_eq!(convos[0].chat_ids, vec![1, 2]);
        assert_eq!(convos[0].unread, 3);
        assert_eq!(convos[0].send_guid, "SMS;-;+15550102231");
    }
}
