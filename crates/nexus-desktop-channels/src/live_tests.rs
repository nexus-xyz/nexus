//! Explicit loopback test for an empty Board. No saved account or real credential is involved.
use super::{Board, Channels, Destination, Session, composer::Pane, outbox::Delivery, runtime};
use crate::gateway::account::AccountGateway;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use nexus_board_client::NewMessage;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn wait_for(cx: &mut VisualTestContext, step: &str, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {step}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let button = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} did not render"));
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
}

fn type_text(cx: &mut VisualTestContext, view: &Entity<Channels>, text: &str) {
    view.update_in(cx, |view, window, cx| {
        view.focus_current(window, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_input(text);
    cx.run_until_parked();
    view.read_with(cx, |view, cx| {
        assert_eq!(view.pane(view.active_pane()).input.read(cx).value().to_string(), text)
    });
}

fn board_window(cx: &mut TestAppContext) -> (Entity<Channels>, &mut VisualTestContext, String) {
    // The network tasks wake the UI from the app's Tokio runtime.
    cx.executor().allow_parking();
    let port: u16 = std::env::var("BOARD_TEST_PORT")
        .expect("BOARD_TEST_PORT")
        .parse()
        .expect("port");
    let url = format!("http://127.0.0.1:{port}/w/ten_local");
    let session = Session {
        account: Rc::new(AccountGateway::fixture(Arc::new(crate::gateway::Gateway::start().0))),
        board: Board::new(&url, "local-fixture").expect("local board"),
        name: "Test".into(),
        own_name: "Alex".into(),
        agent: false,
        intro_key: "test board".into(),
        people: [("usr_peer".into(), "Teammate".into())].into(),
        handles: [("usr_peer".into(), "teammate".into())].into(),
        actor: "nexus:user:usr_desktop".into(),
    };
    super::init_test_window(cx);
    let (view, cx) = cx.add_window_view(|window, cx| Channels::new(Some(session), window, cx));
    cx.simulate_resize(size(px(1320.), px(840.)));
    wait_for(cx, "directory and account settings", |cx| {
        view.read_with(cx, |v, _| !v.loading && !v.link.expanded)
    });
    (view, cx, url)
}

#[gpui_kit::test]
#[ignore = "needs an empty disposable Board on BOARD_TEST_PORT"]
fn send_save_and_follow_a_thread(cx: &mut TestAppContext) {
    let (view, cx, url) = board_window(cx);
    let peer = Board::new(&url, "local-fixture").expect("local board");
    view.read_with(cx, |v, _| {
        assert_eq!(v.problem, None);
        assert!(v.directory.channels.is_empty(), "use a fresh test board")
    });
    click(cx, "board-start");
    type_text(cx, &view, "A post with a file");
    let dir = tempfile::tempdir().expect("scratch directory");
    let upload = dir.path().join("note.txt");
    let bytes = b"Board attachment\n";
    std::fs::write(&upload, bytes).expect("test attachment");
    click(cx, "board-attach");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![upload]));
    wait_for(cx, "file upload", |cx| {
        view.read_with(cx, |v, _| v.channel_box.editor.draft.files.len() == 1)
    });
    view.update_in(cx, |v, window, cx| {
        v.send(Pane::Channel, window, cx);
        assert_eq!(
            v.timeline.item_count(),
            1,
            "the post must show before the server answers"
        );
        assert!(v.roots.is_empty(), "a pending post is not yet server history");
        let pending = &v.local_posts(Pane::Channel)[0];
        assert_eq!(pending.message.text, "A post with a file");
        assert_eq!(pending.message.attachments[0].name, "note.txt");
        assert!(v.channel_box.input.read(cx).value().is_empty());
        v.channel_box
            .input
            .update(cx, |s, cx| s.set_value("Channel draft", window, cx));
    });
    wait_for(cx, "the post", |cx| {
        view.read_with(cx, |v, _| v.roots.len() == 1 && v.local_posts(Pane::Channel).is_empty())
    });
    let root = view.read_with(cx, |v, _| {
        let message = &v.roots[0].message;
        assert_eq!(message.text, "A post with a file");
        assert_eq!(message.attachments[0].name, "note.txt");
        message.id.clone()
    });

    click(cx, "board-download");
    wait_for(cx, "save dialog", |cx| cx.did_prompt_for_new_path());
    let saved = dir.path().join("saved.txt");
    cx.simulate_new_path_selection(|_| Some(saved.clone()));
    wait_for(cx, "saved bytes", |_| {
        std::fs::read(&saved).is_ok_and(|data| data == bytes)
    });

    view.read_with(cx, |v, cx| {
        assert!(v.channel_box.editor.draft.files.is_empty());
        assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Channel draft");
    });
    click(cx, "board-open-thread");
    wait_for(cx, "open thread", |cx| view.read_with(cx, |v, _| v.thread.len() == 1));
    type_text(cx, &view, "My reply");
    click(cx, "board-refresh");
    wait_for(cx, "restored thread", |cx| {
        view.read_with(cx, |v, _| !v.loading && v.thread.len() == 1)
    });
    view.read_with(cx, |v, cx| {
        assert_eq!(v.reply_box.input.read(cx).value().to_string(), "My reply");
        assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Channel draft");
    });
    view.update_in(cx, |v, window, cx| {
        v.send(Pane::Thread, window, cx);
        assert_eq!(v.replies.item_count(), 2);
        assert_eq!(v.timeline.item_count(), 1);
        assert_eq!(
            v.local_posts(Pane::Thread)[0].message.re.as_deref(),
            Some(root.as_str())
        );
    });
    wait_for(cx, "first reply", |cx| view.read_with(cx, |v, _| v.thread.len() == 2));
    runtime()
        .block_on(peer.post(&NewMessage::reply(&root, "Second client")))
        .expect("peer reply");
    wait_for(cx, "live reply", |cx| view.read_with(cx, |v, _| v.thread.len() == 3));
    view.read_with(cx, |v, cx| {
        assert_eq!(v.thread[1].text, "My reply");
        assert_eq!(v.thread[2].text, "Second client");
        assert!(v.reply_box.input.read(cx).value().is_empty());
        assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Channel draft");
    });
    type_text(cx, &view, "Unsent second reply");
    click(cx, "board-send");
    wait_for(cx, "public post with the reply pane open", |cx| {
        view.read_with(cx, |v, _| v.roots.iter().any(|r| r.message.text == "Channel draft"))
    });
    view.read_with(cx, |v, cx| {
        assert_eq!(v.thread.len(), 3);
        assert_eq!(v.reply_box.input.read(cx).value().to_string(), "Unsent second reply");
        assert!(v.channel_box.input.read(cx).value().is_empty());
    });
    runtime()
        .block_on(peer.post(&NewMessage::reply(&root, "A later reply")))
        .expect("later reply");
    wait_for(cx, "new activity on the first thread", |cx| {
        view.read_with(cx, |v, _| v.thread.len() == 4)
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.roots[0].message.id, root);
        assert_eq!(v.roots[1].message.text, "Channel draft");
    });
}

#[gpui_kit::test]
#[ignore = "needs a local Board with private conversations and search on BOARD_TEST_PORT"]
fn start_a_private_conversation_and_find_a_reply(cx: &mut TestAppContext) {
    let (view, cx, url) = board_window(cx);
    let peer = Board::new(&url, "local-peer").expect("teammate");
    let other = Board::new(&url, "local-other").expect("non-participant");
    click(cx, "board-new-dm");
    click(cx, "board-peer");
    click(cx, "board-submit-panel");
    wait_for(cx, "private room", |cx| {
        view.read_with(cx, |v, _| {
            !v.loading && v.destination.path.as_deref().is_some_and(|p| p.starts_with("dm/"))
        })
    });
    let path = view.read_with(cx, |v, _| {
        let path = v.destination.path.as_deref().expect("private path");
        assert_eq!(v.path_label(path), "@ Teammate");
        assert!(!v.directory.room(path).expect("private room").synced);
        path.to_owned()
    });
    type_text(cx, &view, "For our project");
    view.update_in(cx, |v, window, cx| {
        v.send(Pane::Channel, window, cx);
        assert_eq!(v.local_posts(Pane::Channel)[0].message.channel, path);
        assert_eq!(v.timeline.item_count(), 1);
        // Two intentional sends must stay distinct, even with identical text
        // and no server response between them.
        v.channel_box
            .input
            .update(cx, |s, cx| s.set_value("For our project", window, cx));
        v.send(Pane::Channel, window, cx);
        assert_eq!(v.timeline.item_count(), 2);
    });
    wait_for(cx, "both DMs", |cx| {
        view.read_with(cx, |v, _| v.roots.len() == 2 && v.local_posts(Pane::Channel).is_empty())
    });
    let root = view.read_with(cx, |v, _| v.roots[0].message.id.clone());
    runtime().block_on(async {
        let rooms = peer.direct_messages().await.expect("the teammate's rooms");
        assert!(rooms.iter().any(|r| r.path == path));
        peer.post(&NewMessage::reply(&root, "violet itinerary"))
            .await
            .expect("private reply");
        assert!(other.direct_messages().await.expect("other rooms").is_empty());
        assert!(
            other
                .search("violet")
                .await
                .expect("outside search")
                .messages
                .is_empty()
        );
    });
    click(cx, "board-search");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_input("itinerary");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    wait_for(cx, "private match", |cx| {
        view.read_with(cx, |v, _| {
            v.conversations.results.as_ref().is_some_and(|r| r.messages.len() == 1)
        })
    });
    click(cx, "board-match");
    wait_for(cx, "matching thread", |cx| {
        view.read_with(cx, |v, _| v.thread.len() == 2)
    });
    click(cx, "board-refresh");
    wait_for(cx, "refreshed DM", |cx| {
        view.read_with(cx, |v, _| !v.loading && v.thread.len() == 2)
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.destination.path.as_deref(), Some(path.as_str()));
        assert_eq!(v.destination.root.as_deref(), Some(root.as_str()));
        assert_eq!(v.thread[1].text, "violet itinerary");
        assert!(!v.requests_session("@nexus keep this private"));
    });
}

#[gpui_kit::test]
#[ignore = "needs the disposable Board on BOARD_TEST_PORT"]
fn typed_mention_and_pasted_image_reach_the_board(cx: &mut TestAppContext) {
    use gpui_kit::{ClipboardItem, Image, ImageFormat};

    let (view, cx, url) = board_window(cx);
    let board = Board::new(&url, "local-fixture").expect("local board");
    view.update_in(cx, |v, w, cx| {
        v.session
            .as_mut()
            .unwrap()
            .handles
            .insert("usr_peer".into(), "sam.rivera".into());
        v.select(
            Destination {
                path: Some("composer-test".into()),
                root: None,
            },
            w,
            cx,
        );
        w.activate_window();
    });
    type_text(cx, &view, "Olá @sam");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "Olá @sam.rivera ");
        assert!(v.channel_box.editor.picker.is_none());
        assert!(v.local_posts(Pane::Channel).is_empty() && v.roots.is_empty());
    });

    // A transparent one-pixel PNG, sent through the platform clipboard.
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x04\0\0\0\xb5\x1c\x0c\x02\
                \0\0\0\x0bIDATx\xdac\x60\x60\0\0\0\x03\0\x01\x2b\x09\x4d\x84\0\0\0\0IEND\xae\x42\x60\x82";
    let paste = |cx: &mut VisualTestContext| {
        cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
            ImageFormat::Png,
            png.to_vec(),
        )));
        cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" });
    };
    paste(cx);
    wait_for(cx, "clipboard upload", |cx| {
        view.read_with(cx, |v, _| v.channel_box.editor.draft.files.len() == 1)
    });
    cx.simulate_keystrokes("enter");
    wait_for(cx, "one saved message", |cx| {
        view.read_with(cx, |v, _| v.roots.len() == 1 && v.local_posts(Pane::Channel).is_empty())
    });
    let id = view.read_with(cx, |v, _| {
        let message = &v.roots[0].message;
        assert_eq!(message.text, "Olá @[nexus:user:usr_peer]");
        assert_eq!(v.readable(&message.text), "Olá @sam.rivera");
        assert_eq!(message.attachments.len(), 1);
        assert_eq!(message.attachments[0].content_type, "image/png");
        message.attachments[0].id.clone()
    });
    assert_eq!(runtime().block_on(board.download(&id)).unwrap().bytes, png);

    type_text(cx, &view, "Next channel draft");
    click(cx, "board-open-thread");
    wait_for(cx, "thread", |cx| view.read_with(cx, |v, _| v.thread.len() == 1));
    view.update_in(cx, |v, w, cx| v.focus_current(w, cx));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    paste(cx);
    paste(cx);
    wait_for(cx, "consecutive reply uploads", |cx| {
        view.read_with(cx, |v, _| v.reply_box.editor.draft.files.len() == 2)
    });
    cx.simulate_keystrokes("enter");
    wait_for(cx, "image-only reply", |cx| {
        view.read_with(cx, |v, _| v.thread.len() == 2)
    });
    view.read_with(cx, |v, cx| {
        assert!(v.thread[1].text.is_empty());
        assert_eq!(v.thread[1].attachments.len(), 2);
        assert!(v.channel_box.editor.draft.files.is_empty());
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "Next channel draft");
    });
}

#[gpui_kit::test]
#[ignore = "needs the disposable Board on BOARD_TEST_PORT"]
fn unsent_post_retries_in_place_without_replacing_the_next_draft(cx: &mut TestAppContext) {
    let (view, cx, url) = board_window(cx);
    let original = view.read_with(cx, |v, _| v.board().expect("local board"));
    let file = runtime()
        .block_on(original.upload("notes.txt", "text/plain", b"Notes".to_vec()))
        .expect("test file");
    let request = view.update_in(cx, |v, w, cx| {
        v.feed = None;
        v.select(
            Destination {
                path: Some("retry-test".into()),
                root: None,
            },
            w,
            cx,
        );
        v.session.as_mut().expect("session").board = Board::new(&url, "invalid-fixture").expect("local board");
        v.channel_box.editor.draft.files.push(file.clone());
        v.channel_box.input.update(cx, |s, cx| s.set_value("Original", w, cx));
        v.send(Pane::Channel, w, cx);
        let request = v.local_posts(Pane::Channel)[0].request();
        v.channel_box.input.update(cx, |s, cx| s.set_value("Next draft", w, cx));
        request
    });
    wait_for(cx, "inline send error", |cx| {
        view.read_with(cx, |v, _| {
            v.local_posts(Pane::Channel)
                .first()
                .is_some_and(|m| matches!(m.delivery, Delivery::Failed(_)))
        })
    });
    // Reproduce a lost confirmation. Board has the original message, but
    // neither the POST response nor a live snapshot has reached the UI.
    let accepted = runtime().block_on(original.post(&request)).expect("accepted by Board");
    view.update(cx, |v, cx| {
        v.session.as_mut().expect("session").board = original;
        assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Next draft");
        assert!(v.channel_box.editor.draft.files.is_empty());
        assert_eq!(v.local_posts(Pane::Channel)[0].request(), request);
        assert_eq!(v.timeline.item_count(), 1);
    });
    click(cx, "board-retry-post");
    wait_for(cx, "saved retry", |cx| {
        view.read_with(cx, |v, _| {
            !v.loading && v.roots.len() == 1 && v.local_posts(Pane::Channel).is_empty()
        })
    });
    view.read_with(cx, |v, cx| {
        assert_eq!(v.timeline.item_count(), 1);
        assert_eq!(v.roots[0].message.id, accepted.id);
        assert_eq!(v.roots[0].message.text, "Original");
        assert_eq!(v.roots[0].message.labels, request.labels);
        assert_eq!(v.roots[0].message.attachments, [file]);
        assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Next draft");
    });
}

#[gpui_kit::test]
#[ignore = "needs local Board with an isolated Gateway supporting thread sessions"]
fn tagging_nexus_starts_a_thread_and_routes_followups_to_the_same_session(cx: &mut TestAppContext) {
    let (view, cx, _) = board_window(cx);
    wait_for(cx, "session capability", |cx| {
        view.read_with(cx, |v, _| v.sessions.target.enabled)
    });
    view.update_in(cx, |v, w, cx| {
        v.select(
            super::Destination {
                path: Some("agent-test".into()),
                root: None,
            },
            w,
            cx,
        );
    });
    type_text(cx, &view, "Olá, @ne");
    click(cx, "board-pick-nexus");
    cx.simulate_input("please investigate");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(
            v.channel_box.input.read(cx).value().to_string(),
            "Olá, @nexus please investigate"
        );
        assert!(v.channel_box.editor.picker.is_none());
    });
    click(cx, "board-send");
    wait_for(cx, "session and receipt", |cx| {
        view.read_with(cx, |v, _| v.thread.len() == 2 && !v.sessions.links.is_empty())
    });
    let (root, id) = view.read_with(cx, |v, _| {
        let root = v.destination.root.clone().expect("the new thread opens");
        let session = v.sessions.links.get(&root).expect("session");
        assert_eq!(v.thread[0].id, root);
        assert_eq!(v.thread[1].by.profile.as_deref(), Some("nexus"));
        assert_eq!(session.card.as_ref(), Some(&v.thread[1].id));
        assert!(v.sessions.feedback.is_empty());
        (root, session.id.clone().expect("owner"))
    });
    type_text(cx, &view, "@Nexus add a regression test");
    click(cx, "board-send-reply");
    wait_for(cx, "continued session", |cx| {
        view.read_with(cx, |v, _| {
            v.thread.len() == 3 && v.sessions.pending.is_empty() && v.writing.is_none()
        })
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.destination.root.as_ref(), Some(&root));
        assert_eq!(v.sessions.links[&root].id.as_ref(), Some(&id));
        assert_eq!(v.sessions.acknowledged.get(&root), Some(&v.thread[2].id));
        assert!(v.sessions.feedback.is_empty());
        assert!(!v.nexus.open && v.nexus.chats.is_empty());
    });
}
