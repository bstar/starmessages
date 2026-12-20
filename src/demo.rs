//! `--demo`: the fictional conversations from the approved designs, served
//! through the same update channel as the Mac. Used for screenshots and for
//! trying the interface without an SSH connection.
use crate::model::{Attachment, ChatRow, Contacts, RawMessage};
use crate::worker::{Request, Update};
use jiff::{civil::Time, tz::TimeZone, Timestamp, ToSpan, Zoned};
use std::sync::mpsc::{Receiver, Sender};

const MAYA: &str = "+15550102231";
const JORDAN: &str = "+15550144410";
const REN: &str = "+15550129981";
const LENA: &str = "lena.wu@example.com";

fn at(days_ago: i64, hour: i8, minute: i8) -> i64 {
    let now = Zoned::now().with_time_zone(TimeZone::system());
    let day = now.date().checked_sub(days_ago.days()).unwrap_or(now.date());
    day.to_datetime(Time::constant(0, 0, 0, 0))
        .checked_add(hour.hours().minutes(minute))
        .ok()
        .and_then(|dt| dt.to_zoned(TimeZone::system()).ok())
        .map(|z| z.timestamp().as_second())
        .unwrap_or_else(|| Timestamp::now().as_second())
}

pub(crate) fn contacts() -> Contacts {
    let mut c = Contacts::default();
    for (name, handle) in [
        ("Maya Chen", MAYA),
        ("Jordan Ellis", JORDAN),
        ("Ren Ota", REN),
        ("Lena Wu", LENA),
        ("Dad", "+15550170001"),
        ("Mom", "+15550170002"),
        ("Sam Rivera", "+15550165512"),
        ("Priya Natarajan", "+15550147720"),
        ("Priya Natarajan", "priya.n@example.com"),
        ("Prince Okafor", "+15550193301"),
        ("April Sato", "+15550124418"),
        ("Theo Park", "+15550133390"),
        ("Alex Kim", "+15550188812"),
        ("Nina Alvarez", "+15550152208"),
    ] {
        c.insert(name.into(), handle.into());
    }
    c
}

pub(crate) fn chats() -> Vec<ChatRow> {
    let one = |id, handle: &str, svc: &str, date, preview: &str, me, unread| ChatRow {
        id,
        guid: format!("{svc};-;{handle}"),
        identifier: handle.into(),
        service: svc.into(),
        members: vec![handle.into()],
        date,
        last_id: id * 100,
        preview: preview.into(),
        preview_from_me: me,
        unread,
        ..ChatRow::default()
    };
    let group = |id, name: &str, members: &[&str], date, preview: &str, sender: &str, unread| ChatRow {
        id,
        guid: format!("iMessage;+;chat{id}"),
        identifier: format!("chat{id}"),
        name: name.into(),
        service: "iMessage".into(),
        group: true,
        members: members.iter().map(|s| s.to_string()).collect(),
        date,
        last_id: id * 100,
        preview: preview.into(),
        preview_sender: sender.into(),
        unread,
        ..ChatRow::default()
    };
    vec![
        one(1, MAYA, "iMessage", at(0, 9, 52), "Sounds good, see you at 7!", true, 0),
        group(2, "Climbing crew", &[JORDAN, REN, LENA], at(0, 9, 30), "Who’s bringing the rope?", JORDAN, 3),
        one(3, "+15550170001", "SMS", at(1, 18, 2), "Call me when you land", false, 1),
        one(4, "+15550165512", "iMessage", at(1, 12, 40), "Loved “that photo is incredible”", false, 0),
        one(5, "+15550138890", "SMS", at(2, 8, 15), "Your verification code is 482-119", false, 1),
        one(6, "+15550147720", "iMessage", at(3, 21, 5), "haha yes, exactly that", false, 0),
        one(7, "+15550133390", "iMessage", at(4, 16, 22), "Attachment", false, 0),
        one(8, "+15550188812", "iMessage", at(8, 10, 0), "ok, works for me", false, 0),
        one(9, "+15550170002", "iMessage", at(10, 19, 30), "Love you! Talk soon", false, 0),
        one(10, JORDAN, "iMessage", at(12, 14, 0), "see you saturday", true, 0),
        one(11, "+15550152208", "iMessage", at(14, 22, 10), "Thanks again for dinner", false, 0),
        group(12, "Book club", &["+15550111111", "+15550122222"], at(17, 20, 0), "next one is the Le Guin", "+15550111111", 0),
    ]
}

fn msg(id: i64, date: i64, from: Option<&str>, text: &str) -> RawMessage {
    RawMessage {
        id,
        guid: format!("G{id}"),
        date,
        text: text.into(),
        from_me: from.is_none(),
        sender: from.unwrap_or_default().into(),
        service: "iMessage".into(),
        delivered: true,
        ..RawMessage::default()
    }
}

fn thread(key: &str) -> Vec<RawMessage> {
    if key.starts_with("g:") && key.contains("chat2") {
        let mut photo = msg(207, at(0, 9, 13), Some(JORDAN), "");
        photo.attachments.push(Attachment {
            id: 192,
            name: "IMG_0192.HEIC".into(),
            mime: "image/heic".into(),
            bytes: 2_400_000,
        });
        let mut love = msg(205, at(2, 18, 9), None, "");
        love.assoc_type = 2000;
        love.assoc_guid = "p:0/G204".into();
        let mut rows = vec![
            msg(201, at(2, 18, 2), Some(REN), "Gym or outdoors next weekend?"),
            msg(202, at(2, 18, 4), Some(LENA), "Outdoors!! forecast looks dry"),
            msg(204, at(2, 18, 4), Some(LENA), "Rumney?"),
            love,
            msg(206, at(2, 18, 10), None, "I’m in. Can drive 3"),
            msg(207, at(0, 9, 12), Some(JORDAN), "Leaving at 7 sharp, meet at mine"),
            photo,
            msg(208, at(0, 9, 13), Some(JORDAN), "Packed the quickdraws"),
            msg(209, at(0, 9, 20), None, "Bringing coffee for everyone"),
            msg(210, at(0, 9, 22), Some(REN), "legend"),
            msg(211, at(0, 9, 30), Some(JORDAN), "Who’s bringing the rope?"),
        ];
        rows[6].id = 2071;
        rows[6].guid = "G2071".into();
        return rows;
    }
    if key == "h:5550102231" {
        let mut love = msg(104, at(1, 20, 20), None, "");
        love.assoc_type = 2000;
        love.assoc_guid = "p:0/G103".into();
        let mut photo = msg(106, at(0, 9, 42), Some(MAYA), "");
        photo.attachments.push(Attachment {
            id: 4821,
            name: "IMG_4821.HEIC".into(),
            mime: "image/heic".into(),
            bytes: 2_100_000,
        });
        let mut clip = msg(1071, at(0, 9, 43), Some(MAYA), "");
        clip.attachments.push(Attachment {
            id: 4830,
            name: "IMG_4830.MOV".into(),
            mime: "video/quicktime".into(),
            bytes: 8_400_000,
        });
        let url = "https://video.example.com/watch?v=noodles";
        let mut video = msg(1072, at(0, 9, 44), Some(MAYA), url);
        video.link = Some(crate::model::LinkPreview {
            url: url.into(),
            title: "How the noodles get pulled, start to finish".into(),
            site: "video.example.com".into(),
            image: Some(4840),
            video: true,
        });
        let mut memo = msg(1073, at(0, 9, 45), Some(MAYA), "");
        memo.attachments.push(Attachment {
            id: 4850,
            name: "Audio Message.caf".into(),
            mime: String::new(),
            bytes: 184_000,
        });
        let mut sms = msg(108, at(0, 9, 47), None, "On the train, will reply properly in a bit");
        sms.service = "SMS".into();
        let mut last = msg(110, at(0, 9, 51), None, "Sounds good, see you at 7!");
        last.read_at = at(0, 9, 52);
        return vec![
            msg(101, at(1, 20, 14), Some(MAYA), "Are we still on for dinner tomorrow?"),
            msg(102, at(1, 20, 16), None, "Yes! Thinking that new ramen place on 5th"),
            msg(1021, at(1, 20, 16), None, "The one with the long line"),
            msg(103, at(1, 20, 19), Some(MAYA), "Perfect. 7?"),
            love,
            msg(105, at(0, 9, 41), Some(MAYA), "Running a little late, maybe 7:15"),
            photo,
            msg(107, at(0, 9, 42), Some(MAYA), "The line out front right now. Menu’s at https://ramen.example.com/menu"),
            clip,
            video,
            memo,
            sms,
            {
                let mut reply = msg(109, at(0, 9, 50), None, "No worries, I’ll grab a table");
                reply.reply = Some(crate::model::RawReply {
                    guid: "G105".into(),
                    text: "Running a little late, maybe 7:15".into(),
                    from_me: false,
                    sender: MAYA.into(),
                });
                reply
            },
            last,
        ];
    }
    let row = chats()
        .into_iter()
        .find(|c| key.ends_with(&crate::model::handle_key(&c.identifier)) || key.ends_with(&c.guid));
    match row {
        Some(c) => vec![msg(
            c.last_id,
            c.date,
            (!c.preview_from_me).then_some(c.identifier.as_str()),
            &c.preview,
        )],
        None => vec![],
    }
}

pub fn run(rx: Receiver<Request>, tx: Sender<Update>) {
    let pause = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
    let steps = [("demo", 200), ("35,714 messages", 250), ("412 people", 300), ("installed", 150), ("allowed", 150), ("demo data", 150)];
    for (index, (detail, ms)) in steps.iter().enumerate() {
        tx.send(Update::Step { index, done: false, detail: String::new() }).ok();
        pause(*ms);
        if index == 2 {
            tx.send(Update::Contacts(contacts())).ok();
        }
        if index == 4 {
            tx.send(Update::Access(crate::mac::Access::Allowed)).ok();
        }
        if index == 5 {
            tx.send(Update::Pins(vec!["+15550170002".into(), JORDAN.into(), "chat12".into()])).ok();
            tx.send(Update::Chats(chats())).ok();
        }
        tx.send(Update::Step { index, done: true, detail: detail.to_string() }).ok();
    }
    tx.send(Update::Synced).ok();
    let mut sent: Vec<(String, RawMessage)> = vec![];
    let mut open = String::new();
    let mut next_id = 10_000;
    while let Ok(request) = rx.recv() {
        match request {
            Request::Changed | Request::Watching(_) => {}
            Request::React { guid, react, remove, .. } => {
                pause(250);
                next_id += 1;
                let mut m = msg(next_id, Timestamp::now().as_second(), None, "");
                let code = match &react {
                    crate::model::React::Tap(t) => t.code(),
                    crate::model::React::Emoji(e) => {
                        m.assoc_emoji = e.clone();
                        6
                    }
                };
                m.assoc_type = if remove { 3000 } else { 2000 } + code;
                m.assoc_guid = format!("p:0/{guid}");
                sent.push((open.clone(), m));
                tx.send(Update::Reacted { guid, error: None }).ok();
                let mut rows = thread(&open);
                rows.extend(sent.iter().filter(|(k, _)| *k == open).map(|(_, m)| m.clone()));
                tx.send(Update::Thread(open.clone(), rows)).ok();
            }
            Request::Open(key, _) => {
                open = key.clone();
                let mut rows = thread(&key);
                rows.extend(sent.iter().filter(|(k, _)| *k == key).map(|(_, m)| m.clone()));
                tx.send(Update::Thread(key, rows)).ok();
            }
            Request::Send { local, target, text, files } => {
                // A new recipient need not have an open thread. Echo only
                // to the destination captured by the send request.
                let key = match target {
                    crate::mac::Target::Handle(handle) => format!("h:{}", crate::model::handle_key(&handle)),
                    crate::mac::Target::Chat(guid) => {
                        let Some(chat) = crate::model::merge(chats(), &contacts()).into_iter().find(|c| c.send_guid == guid) else {
                            tx.send(Update::Sent { local, error: Some("Unknown demo chat".into()) }).ok();
                            continue;
                        };
                        chat.key
                    }
                };
                pause(300);
                // As Messages does: each file is a message, then the text.
                for file in &files {
                    next_id += 1;
                    let mut m = msg(next_id, Timestamp::now().as_second(), None, "");
                    m.guid = format!("S{next_id}");
                    m.attachments.push(Attachment { id: 0, name: file.name.clone(), mime: String::new(), bytes: file.bytes });
                    sent.push((key.clone(), m));
                }
                if !text.is_empty() {
                    next_id += 1;
                    let mut m = msg(next_id, Timestamp::now().as_second(), None, &text);
                    m.guid = format!("S{next_id}");
                    sent.push((key.clone(), m));
                }
                tx.send(Update::Sent { local, error: None }).ok();
                let mut rows = thread(&key);
                rows.extend(sent.iter().filter(|(k, _)| *k == key).map(|(_, m)| m.clone()));
                tx.send(Update::Thread(key.clone(), rows)).ok();
                tx.send(Update::Synced).ok();
            }
            Request::Refresh => {
                tx.send(Update::Chats(chats())).ok();
                tx.send(Update::Synced).ok();
            }
        }
    }
}

/// A made-up "photo" for the demo: a dusk gradient with hills.
pub fn photo(id: i64) -> starcore::image::RgbaImage {
    let (w, h) = if id % 2 == 0 { (640u32, 480u32) } else { (480, 640) };
    let sky = [[0x2d, 0x4f, 0x67], [0xff, 0xa0, 0x66]];
    let hill = [0x2a, 0x3a, 0x2f];
    let phase = (id % 7) as f32;
    starcore::image::RgbaImage::from_fn(w, h, |x, y| {
        let fx = x as f32 / w as f32;
        let fy = y as f32 / h as f32;
        let ridge = 0.62 + 0.08 * ((fx * 6.0 + phase).sin()) + 0.04 * ((fx * 17.0).cos());
        let far = 0.55 + 0.06 * ((fx * 3.0 + phase * 2.0).cos());
        let c = if fy > ridge {
            hill.map(|v| (v as f32 * (1.2 - fy * 0.4)) as u8)
        } else if fy > far {
            [0x4a, 0x5a, 0x6e]
        } else {
            let t = (fy / far).powf(1.4);
            [0, 1, 2].map(|i| (sky[0][i] as f32 + (sky[1][i] as f32 - sky[0][i] as f32) * t) as u8)
        };
        let sun = ((fx - 0.7).powi(2) + (fy - 0.42).powi(2)).sqrt();
        let c = if sun < 0.06 && fy < far { [0xff, 0xe0, 0xa8] } else { c };
        starcore::image::Rgba([c[0], c[1], c[2], 255])
    })
}

/// Made-up contact photos for the demo: a head and shoulders on a colour.
pub fn faces() -> Vec<(Vec<String>, std::sync::Arc<starcore::image::RgbaImage>)> {
    let portrait = |bg: [u8; 3], skin: [u8; 3], hair: [u8; 3], shirt: [u8; 3]| {
        starcore::image::RgbaImage::from_fn(160, 160, |x, y| {
            let (fx, fy) = (x as f32 / 160.0, y as f32 / 160.0);
            let head = ((fx - 0.5).powi(2) / 0.03 + (fy - 0.42).powi(2) / 0.045) < 1.0;
            let hair_top = ((fx - 0.5).powi(2) / 0.045 + (fy - 0.36).powi(2) / 0.05) < 1.0 && fy < 0.36;
            let body = ((fx - 0.5).powi(2) / 0.12 + (fy - 1.05).powi(2) / 0.11) < 1.0;
            let shade = 1.0 - fy * 0.25;
            let c = if hair_top { hair } else if head { skin } else if body { shirt } else { bg.map(|v| (v as f32 * shade) as u8) };
            starcore::image::Rgba([c[0], c[1], c[2], 255])
        })
    };
    vec![
        (vec![MAYA.into()], std::sync::Arc::new(portrait([0x7a, 0xa8, 0xc9], [0xe8, 0xc0, 0x9e], [0x2b, 0x1d, 0x16], [0xd2, 0x5c, 0x4a]))),
        (vec![LENA.into()], std::sync::Arc::new(portrait([0xb3, 0xa6, 0xd9], [0xf1, 0xd2, 0xb4], [0x8a, 0x5a, 0x2e], [0x3c, 0x6e, 0x5a]))),
    ]
}
