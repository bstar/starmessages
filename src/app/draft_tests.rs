//! Fictional chats only. Inspect queued sends before any worker can take them.
use super::*;
use crate::model::{ChatRow, RawMessage};
use std::sync::mpsc::channel;

const A: &str = "h:5550102231";
const B: &str = "h:5550170001";
const NEW: &str = "draft@example.invalid";

fn fixture() -> (App, Receiver<Request>) {
    let mut app = tests::demo();
    let (tx, rx) = channel();
    app.tx = tx;
    app.open(A);
    app.focus("composer");
    (app, rx)
}

fn select(app: &mut App, address: &str) {
    app.handle(Event::Changed {
        id: "to".into(),
        value: address.into(),
    });
    app.handle(Event::Submitted {
        id: "to".into(),
        value: address.into(),
    });
}

fn local_read(app: &mut App) -> Sender<PasteResult> {
    let (tx, rx) = channel();
    app.local_pastes.push((app.paste_destination(), rx));
    tx
}

fn image() -> Vec<(String, Vec<u8>)> {
    vec![("image/png".into(), b"fictional image".to_vec())]
}

fn offer(app: &mut App, mime: &str) {
    let b64 = crate::mac::base64;
    app.clipboard_input(&format!(
        "type=read:status=DATA:mime={}:pw=cHc=;{}",
        b64(b"."),
        b64(mime.as_bytes())
    ));
    app.clipboard_input("type=read:status=DONE:pw=cHc=");
}

fn complete(app: &mut App, mime: &str, data: &[u8]) {
    let b64 = crate::mac::base64;
    app.clipboard_input(&format!(
        "type=read:status=DATA:id=starpaste:mime={};{}",
        b64(mime.as_bytes()),
        b64(data)
    ));
    app.clipboard_input("type=read:status=DONE:id=starpaste");
}

#[test]
fn switches_preserve_caret_attachments_and_distinct_new_recipients() {
    let (mut app, _rx) = fixture();
    app.draft.editor.insert("A🍜B");
    app.draft.editor.cursor = 1;
    app.pasted(app.paste_destination(), image());
    let file = app.draft.attachments[0].path.clone();
    app.open(B);
    assert!(app.draft.editor.text.is_empty() && app.draft.attachments.is_empty());
    app.draft.editor.insert("second");
    app.start_new();
    assert!(app.draft.editor.text.is_empty() && app.draft.attachments.is_empty());
    select(&mut app, NEW);
    app.draft.editor.insert("private");
    app.open(A);
    assert_eq!(app.draft.editor.text, "A🍜B");
    assert_eq!(app.draft.editor.cursor, 1);
    assert_eq!(app.draft.attachments[0].path, file);
    assert!(file.exists());
    app.start_new();
    assert_eq!(app.recipient.as_ref().unwrap().1, NEW);
    assert_eq!(app.draft.editor.text, "private");
    select(&mut app, "other@example.invalid");
    assert!(app.draft.editor.text.is_empty());
    select(&mut app, NEW);
    assert_eq!(app.draft.editor.text, "private");
    app.cancel_new();
    app.open(B);
    assert_eq!(app.draft.editor.text, "second");
    app.start_new();
    select(&mut app, NEW);
    assert!(app.draft.editor.text.is_empty());
    drop(app);
    assert!(!file.exists());
}

#[test]
fn local_reads_follow_their_drafts_and_ignore_inactive_errors() {
    let (mut app, _rx) = fixture();
    let first = local_read(&mut app);
    let failed = local_read(&mut app);
    app.open(B);
    let second = local_read(&mut app);
    app.focus("chats");
    second
        .send(Ok(vec![("text/plain".into(), b"second".to_vec())]))
        .unwrap();
    first.send(Ok(image())).unwrap();
    failed.send(Err("private failure".into())).unwrap();
    app.tick();
    assert_eq!(app.draft.editor.text, "second");
    assert!(app.draft.attachments.is_empty());
    assert_eq!(app.focused, "chats");
    assert!(!app.status.contains("private"));
    app.open(A);
    assert_eq!(app.draft.attachments.len(), 1);
    assert!(app.draft.editor.text.is_empty());
    drop(local_read(&mut app));
    app.tick();
    assert!(app.local_pastes.is_empty());
    assert!(app.status.contains("cancelled"));
}

#[test]
fn clipboard_binds_before_offer_done_and_never_retargets_a_busy_read() {
    let (mut app, _rx) = fixture();
    app.clipboard_input("type=read:status=OK:pw=cHc=");
    app.open(B);
    offer(&mut app, "text/plain");
    assert_eq!(app.take_effects().len(), 1);
    app.clipboard_input("type=read:status=OK:pw=cHc=");
    offer(&mut app, "image/png");
    assert!(app.take_effects().is_empty());
    complete(&mut app, "text/plain", b"only A");
    assert!(app.draft.editor.text.is_empty() && app.reinject.is_none());
    app.open(A);
    assert_eq!(app.draft.editor.text, "only A");
    offer(&mut app, "image/png");
    app.open(B);
    app.clipboard_input("type=read:status=EPERM:id=starpaste");
    complete(&mut app, "image/png", b"stale");
    assert!(app.draft.attachments.is_empty() && app.status.is_empty());
    offer(&mut app, "image/png");
    app.open(A);
    complete(&mut app, "image/png", b"only B");
    assert!(app.draft.attachments.is_empty());
    app.open(B);
    assert_eq!(app.draft.attachments.len(), 1);
}

#[test]
fn drops_follow_the_original_chat_and_cancel_cleanly() {
    let (mut app, _rx) = fixture();
    let file = crate::attach::stage(b"test", "fictional.txt").unwrap();
    let list = format!("file://{}\r\n", file.path.display());
    let data = format!("t=r:x=1:i=1;{}", crate::mac::base64(list.as_bytes()));
    let start = "t=M:x=10:y=10:i=1;text/uri-list";
    let done = "t=r:x=1:i=1:m=0;";
    app.drop_input("t=q:i=1");
    app.drop_input(start);
    app.open(B);
    app.drop_input(&data);
    app.drop_input(done);
    assert!(app.draft.attachments.is_empty());
    app.drop_input(start);
    app.open(A);
    app.drop_input("t=E:i=1;cancelled");
    app.drop_input(&data);
    app.drop_input(done);
    assert_eq!(app.draft.attachments.len(), 1);
    assert_eq!(app.draft.attachments[0].path, file.path);
    assert!(app.status.is_empty() && app.drop_target.is_none());
    app.open(B);
    assert!(app.draft.attachments.is_empty());
}

#[test]
fn cancelled_or_sent_drafts_reject_late_completions_even_for_the_same_address() {
    let (mut app, rx) = fixture();
    app.start_new();
    select(&mut app, NEW);
    let late = local_read(&mut app);
    offer(&mut app, "image/png");
    app.cancel_new();
    app.start_new();
    select(&mut app, NEW);
    late.send(Ok(image())).unwrap();
    complete(&mut app, "image/png", b"cancelled");
    app.tick();
    assert!(app.draft.attachments.is_empty());
    let late = local_read(&mut app);
    app.draft.editor.insert("one");
    app.send();
    app.draft.editor.insert("two");
    late.send(Ok(image())).unwrap();
    app.tick();
    assert!(app.draft.attachments.is_empty());
    app.apply(Update::Chats(vec![ChatRow {
        identifier: NEW.into(),
        guid: "new-chat".into(),
        ..Default::default()
    }]));
    assert!(!app.new_mode);
    assert_eq!(app.draft.editor.text, "two");
    app.send();
    let targets: Vec<_> = rx
        .try_iter()
        .filter_map(|r| match r {
            Request::Send { target, text, .. } => Some((target, text)),
            _ => None,
        })
        .collect();
    assert_eq!(
        targets,
        [
            (Target::Handle(NEW.into()), "one".into()),
            (Target::Chat("new-chat".into()), "two".into())
        ]
    );
}

#[test]
fn queued_send_echo_and_error_stay_with_the_original_recipient() {
    let (mut app, rx) = fixture();
    let guid = app.open_convo().unwrap().send_guid.clone();
    app.draft.editor.insert("same");
    app.pasted(app.paste_destination(), image());
    let file = app.draft.attachments[0].path.clone();
    app.send();
    app.open(B);
    app.draft.editor.insert("keep me");
    let Request::Send {
        local,
        target,
        text,
        files,
    } = rx.try_recv().unwrap()
    else {
        panic!()
    };
    assert_eq!(target, Target::Chat(guid));
    assert_eq!(text, "same");
    assert_eq!(files[0].path, file);
    assert!(file.exists());
    let echo = RawMessage {
        from_me: true,
        text,
        date: app.pending[0].date,
        attachments: vec![model::Attachment {
            id: 1,
            name: "test".into(),
            mime: String::new(),
            bytes: 1,
        }],
        ..Default::default()
    };
    app.apply(Update::Thread(B.into(), vec![echo]));
    assert_eq!(app.pending.len(), 1);
    app.apply(Update::Sent {
        local,
        error: Some("private".into()),
    });
    assert!(app.pending[0].failed);
    assert!(app.status.is_empty() && app.pending_messages().is_empty());
    assert_eq!(app.draft.editor.text, "keep me");
    assert!(app.draft.attachments.is_empty());
    drop(files);
    assert!(!file.exists());
    drop(rx);
    app.send();
    assert_eq!(app.draft.editor.text, "keep me");
    assert!(app.status.contains("worker unavailable"));
}

#[test]
fn late_chat_creation_cannot_reopen_the_recipient_after_a_switch() {
    let (mut app, _rx) = fixture();
    app.start_new();
    select(&mut app, NEW);
    app.draft.editor.insert("first");
    app.send();
    app.open(B);
    app.draft.editor.insert("second");
    app.apply(Update::Chats(vec![
        ChatRow {
            identifier: NEW.into(),
            guid: "new-chat".into(),
            ..Default::default()
        },
        ChatRow {
            identifier: "+15550170001".into(),
            guid: "other".into(),
            ..Default::default()
        },
    ]));
    assert_eq!(app.thread_key.as_deref(), Some(B));
    assert_eq!(app.draft.editor.text, "second");
    assert!(app.pending_messages().is_empty());
}

#[test]
fn switching_between_hover_and_release_rejects_the_drop() {
    let (mut app, _rx) = fixture();
    app.drop_input("t=q:i=1");
    app.drop_input("t=m:x=10:y=10:o=1:i=1;text/uri-list");
    assert!(app.drop_hover);
    app.open(B);
    app.drop_input("t=M:x=10:y=10:i=1;text/uri-list");
    assert!(!app.drops.busy() && !app.drop_hover);
    assert!(app.drop_target.is_none());
}

#[test]
fn incomplete_or_invalid_address_cannot_use_the_previous_recipient() {
    let (mut app, rx) = fixture();
    app.start_new();
    app.edit_recipient("partial".into());
    app.open(A);
    app.start_new();
    assert_eq!(app.to_field, "partial");
    select(&mut app, NEW);
    app.draft.editor.insert("private");
    let paste = local_read(&mut app);
    app.handle(Event::Submitted {
        id: "to".into(),
        value: "invalid".into(),
    });
    assert!(app.recipient.is_none());
    paste.send(Ok(image())).unwrap();
    app.tick();
    app.send();
    assert!(app.draft.editor.text.is_empty() && app.draft.attachments.is_empty());
    assert!(!rx.try_iter().any(|r| matches!(r, Request::Send { .. })));
    select(&mut app, NEW);
    assert_eq!(app.draft.editor.text, "private");
    assert_eq!(app.draft.attachments.len(), 1);
}

#[test]
fn demo_new_send_is_never_echoed_in_the_previous_thread() {
    let mut app = tests::demo();
    app.start_new();
    select(&mut app, NEW);
    app.draft.editor.insert("new recipient only");
    app.send();
    app.open_key(A);
    assert!(!app.thread_loading);
    assert!(!app.thread.iter().any(|m| m.text() == "new recipient only"));
}

#[test]
fn new_again_while_sending_does_not_reuse_the_previous_address() {
    let (mut app, _rx) = fixture();
    app.start_new();
    select(&mut app, "+15550170001");
    assert_eq!(app.thread_key.as_deref(), Some(B));
    app.start_new();
    assert!(app.to_field.is_empty());
    select(&mut app, NEW);
    app.draft.editor.insert("first");
    app.send();
    app.start_new();
    assert!(app.recipient.is_none() && app.to_field.is_empty());
    app.apply(Update::Chats(vec![ChatRow {
        identifier: NEW.into(),
        guid: "new-chat".into(),
        ..Default::default()
    }]));
    assert!(app.new_mode && app.thread_key.is_none());
}

#[test]
fn dock_filter_fold_and_send_use_the_visible_draft() {
    let (mut app, rx) = fixture();
    app.dock = true;
    app.graphical = true;
    app.sidebar_px = [500, 264];
    app.composer_width = 500;
    app.scroll = 3;
    app.draft.editor.insert("A🍜");
    app.draft.editor.cursor = 1;
    app.pasted(app.paste_destination(), image());
    let hit = [454.0, 20.0, 32.0, 32.0];
    assert!(app.dock_send_button(hit));
    app.chats_pointer(20, 15);
    assert!(app.folded && app.convo_at(14.0, 89.0).is_none());
    assert_eq!(app.scroll, 3);
    assert!(app.intercept(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL)));
    assert!(!app.folded && app.searching);
    let name = app.convo(B).unwrap().title.clone();
    for c in name.chars() {
        app.chats_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    }
    assert_eq!(app.thread_key.as_deref(), Some(A));
    assert_eq!(app.convo_at(40.0, 90.0).as_deref(), Some(B));
    app.chats_pointer(40, 90);
    assert_eq!(app.thread_key.as_deref(), Some(B));
    assert!(app.draft.attachments.is_empty());
    app.draft.editor.insert("B");
    app.composer_pointer(465, 30);
    assert!(!rx.try_iter().any(|r| matches!(r, Request::Send { .. })));
    app.open(A);
    assert_eq!(app.scroll, 3);
    assert_eq!(app.draft.editor.cursor, 1);
    assert_eq!(app.draft.attachments.len(), 1);
    assert!(app.dock_send_button(hit));
    app.composer_pointer(465, 30);
    app.composer_pointer(465, 30);
    let sends: Vec<_> = rx.try_iter().filter_map(|r| match r {
        Request::Send { target: Target::Chat(guid), text, files, .. } => Some((guid, text, files.len())),
        _ => None,
    }).collect();
    assert_eq!(sends, [(app.convo(A).unwrap().send_guid.clone(), "A🍜".into(), 1)]);
}

#[test]
fn dock_unread_filter_and_header_navigation_use_list_order() {
    let (mut app, _rx) = fixture();
    app.dock = true;
    app.graphical = true;
    app.sidebar_px = [500, 264];
    app.thread_area = Some([8, 8, 500, 540]);
    app.set_read(B, false);
    app.chats_pointer(430, 55);
    assert!(app.unread_only);
    assert!(app.visible.iter().all(|&i| app.unread(&app.convos[i]) > 0));
    app.open(B);
    assert!(app.selected_index().is_none());
    app.handle(Event::Command("unread".into()));
    let key = app.convos[app.visible[0]].key.clone();
    app.open(&key);
    app.thread_pointer(481, 50);
    assert_eq!(app.selected_index(), Some(1));
    app.thread_pointer(440, 50);
    assert_eq!(app.selected_index(), Some(0));
}
