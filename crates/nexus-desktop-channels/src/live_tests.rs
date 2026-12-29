//! Explicit loopback test for an empty Board. No saved account or real credential is involved.
use super::{
    Board, Channels, Destination, Host, PlanAction, PlanNotice, Session, composer::Pane, outbox::Delivery, runtime,
};
use crate::gateway::account::AccountGateway;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use nexus_board_client::{NewMessage, ThreadAgent};
use std::cell::{Cell, RefCell};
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
    click(cx, "board-profile");
    assert!(view.read_with(cx, |v, _| v.conversations.mode
        == Some(super::conversations::Mode::Profile)));
    click(cx, "board-close-panel");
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
        let recent = other
            .recent_threads(None, 80)
            .await
            .expect("other recent conversations");
        assert!(recent.threads.iter().all(|row| row.message.channel != path));
        assert!(
            other
                .search("violet")
                .await
                .expect("outside search")
                .messages
                .is_empty()
        );
    });
    type_text(cx, &view, "Keep this private draft");
    click(cx, "board-profile");
    cx.simulate_resize(size(px(720.), px(480.)));
    cx.update(|w, cx| w.draw(cx).clear(cx));
    view.update_in(cx, |v, w, cx| {
        assert!(!v.can_send(Pane::Channel, cx));
        v.send(Pane::Channel, w, cx);
        assert!(v.local_posts(Pane::Channel).is_empty());
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "Keep this private draft");
    });
    click(cx, "board-close-panel");
    cx.simulate_resize(size(px(1320.), px(840.)));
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
    view.read_with(cx, |v, cx| {
        assert_eq!(v.conversations.matched.as_ref(), Some(&v.thread[1].id));
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "Keep this private draft");
    });
    cx.simulate_resize(size(px(720.), px(480.)));
    type_text(cx, &view, "Reply draft");
    click(cx, "board-back-to-list");
    view.read_with(cx, |v, cx| {
        assert!(!v.conversations.preview);
        assert_eq!(v.conversations.input.read(cx).value().as_ref(), "itinerary");
        assert!(!v.can_send(Pane::Thread, cx));
    });
    click(cx, "board-match");
    view.read_with(cx, |v, cx| {
        assert!(v.conversations.preview);
        assert_eq!(v.reply_box.input.read(cx).value().as_ref(), "Reply draft");
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "Keep this private draft");
    });
    click(cx, "board-close-panel");
    cx.simulate_resize(size(px(1320.), px(840.)));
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
    wait_for(cx, "downloaded and decoded attachment", |cx| {
        view.read_with(cx, |v, _| v.previews.get(&id).is_some())
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(cx.debug_bounds("board-image-preview").is_some());

    type_text(cx, &view, "Next channel draft");
    click(cx, "board-image-preview");
    wait_for(cx, "full-size image", |cx| {
        view.read_with(cx, |v, _| {
            v.media
                .as_ref()
                .is_some_and(|m| matches!(m.content, super::media::Content::Still(..)))
        })
    });
    click(cx, "board-media-zoom");
    view.read_with(cx, |v, _| {
        assert_eq!(v.media.as_ref().unwrap().zoom, 2);
        assert!(v.download.is_none() && v.destination.root.is_none());
    });
    click(cx, "board-media-fit");
    assert_eq!(view.read_with(cx, |v, _| v.media.as_ref().unwrap().zoom), 1);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert!(v.media.is_none());
        assert_eq!(v.channel_box.input.read(cx).value().as_ref(), "Next channel draft");
    });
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
    view.update_in(cx, |v, w, cx| {
        let id = v.thread[1].attachments[0].id.clone();
        v.open_media(&id, w, cx);
    });
    wait_for(cx, "first image in the reply", |cx| {
        view.read_with(cx, |v, _| {
            v.media
                .as_ref()
                .is_some_and(|m| matches!(m.content, super::media::Content::Still(..)))
        })
    });
    click(cx, "board-media-next");
    view.read_with(cx, |v, _| {
        assert_eq!(v.media.as_ref().unwrap().index, 1);
        assert_eq!(v.media.as_ref().unwrap().current().id, v.thread[1].attachments[1].id);
        assert!(v.download.is_none());
    });
    click(cx, "board-media-close");
    view.read_with(cx, |v, _| {
        assert!(v.media.is_none() && v.destination.root.is_some());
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
        assert_eq!(v.sent.as_ref().map(|s| &s.id), Some(&accepted.id));
        assert_eq!(v.roots[0].message.text, "Original");
        assert_eq!(v.roots[0].message.labels, request.labels);
        assert_eq!(v.roots[0].message.attachments, [file]);
        assert_eq!(v.channel_box.input.read(cx).value().to_string(), "Next draft");
    });
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert!(view.read_with(cx, |v, _| v.sent.is_none()));
}

/// The real Board, with a device login held open until the test refuses it.
struct LoginHost {
    checks: Cell<usize>,
    configurations: Cell<usize>,
    sessions: RefCell<Vec<String>>,
    first: Cell<Option<futures::channel::oneshot::Receiver<()>>>,
}

impl Host for LoginHost {
    fn visible(&self, _: &gpui_kit::App) -> bool {
        true
    }
    fn sidebar_width(&self, _: &gpui_kit::App) -> f32 {
        0.
    }
    fn supports_plans(&self) -> bool {
        true
    }

    fn plan_models(&self, _: ThreadAgent, _: &gpui_kit::App) -> Vec<super::PlanModel> {
        vec![
            super::PlanModel {
                id: None,
                name: "Default model".into(),
                efforts: vec![("low", "Low")],
            },
            super::PlanModel {
                id: Some("test-model".into()),
                name: "Test model".into(),
                efforts: vec![("high", "High")],
            },
        ]
    }

    fn run_plan(
        &self,
        action: PlanAction,
        cx: &mut gpui_kit::Context<Channels>,
    ) -> gpui_kit::Task<Result<(), &'static str>> {
        match action {
            PlanAction::Configure { id, agent, choice, .. } => {
                assert_eq!(agent, ThreadAgent::Codex);
                assert_eq!(self.sessions.borrow().first(), Some(&id));
                assert_eq!(choice.effort.as_deref(), Some("high"));
                assert_eq!(choice.model.as_deref(), Some("test-model"));
                self.configurations.set(self.configurations.get() + 1);
            }
            PlanAction::Prepare { agent, .. } => {
                assert_eq!(agent, ThreadAgent::Codex);
                self.checks.set(self.checks.get() + 1);
            }
            PlanAction::Connect {
                root,
                agent,
                id,
                interactive,
            } => {
                assert!(interactive);
                assert_eq!(agent, ThreadAgent::Codex);
                self.sessions.borrow_mut().push(id);
                if let Some(release) = self.first.take() {
                    return cx.spawn(async move |this, cx| {
                        let _ = this.update(cx, |view, cx| {
                            view.plan_notice(
                                &root,
                                PlanNotice::ChatGpt {
                                    code: "TEST-CODE".into(),
                                    link: "https://auth.openai.com/codex/device".into(),
                                    expires: "Expires in 10 min".into(),
                                },
                                cx,
                            );
                        });
                        let _ = release.await;
                        Err("Sign-in expired.")
                    });
                }
            }
        }
        gpui_kit::Task::ready(Ok(()))
    }
}

#[gpui_kit::test]
#[ignore = "needs local Board with an isolated Gateway supporting thread sessions"]
fn tagging_nexus_starts_a_thread_and_routes_followups_to_the_same_session(cx: &mut TestAppContext) {
    let (view, cx, _) = board_window(cx);
    let (refuse, first) = futures::channel::oneshot::channel();
    let host = Rc::new(LoginHost {
        checks: Cell::new(0),
        configurations: Cell::new(0),
        sessions: RefCell::new(Vec::new()),
        first: Cell::new(Some(first)),
    });
    view.update(cx, |v, _| v.host = Some(host.clone()));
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
    assert!(view.read_with(cx, |v, _| v.sessions.target.model_controls));
    type_text(cx, &view, "Olá, @ne");
    click(cx, "board-pick-nexus");
    cx.simulate_input("please investigate");
    cx.run_until_parked();
    click(cx, "board-model");
    click(cx, "board-pick-m-1-0");
    view.read_with(cx, |v, _| {
        assert_eq!(v.draft_choice(Pane::Channel).model.as_deref(), Some("test-model"));
        assert!(v.sessions.pending.is_empty());
        assert_eq!(host.checks.get(), 0);
    });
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
    wait_for(cx, "private sign-in", |cx| {
        view.read_with(cx, |v, _| {
            matches!(v.sessions.notices.get(&root), Some(PlanNotice::ChatGpt { .. }))
        })
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(cx.debug_bounds("board-plan-copy").is_some());
    assert!(cx.debug_bounds("board-receipt-open").is_none());
    view.read_with(cx, |v, cx| {
        assert!(v.turn_pending(Pane::Thread));
        assert!(v.thread.iter().all(|m| !m.text.contains("TEST-CODE")));
        assert!(v.reply_box.input.read(cx).value().is_empty());
    });
    refuse.send(()).unwrap();
    wait_for(cx, "login retry", |cx| {
        view.read_with(cx, |v, _| {
            matches!(v.sessions.notices.get(&root), Some(PlanNotice::Reconnect(_)))
        })
    });
    click(cx, "board-plan-connect");
    wait_for(cx, "signed in to the same session", |cx| {
        view.read_with(cx, |v, _| {
            v.sessions.notices.is_empty() && !v.turn_pending(Pane::Thread)
        })
    });
    assert_eq!(host.sessions.borrow().as_slice(), &[id.clone(), id.clone()]);
    assert_eq!(host.checks.get(), 1, "reconnecting must not dispatch a turn");
    cx.update(|w, cx| w.draw(cx).clear(cx));
    wait_for(cx, "answer replaces the receipt", |cx| {
        view.read_with(cx, |v, _| {
            v.thread.len() == 2 && v.thread[1].text == "First answer." && !v.sessions.links[&root].pending
        })
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(cx.debug_bounds("board-receipt-open").is_none());
    click(cx, "board-continue-session");
    cx.simulate_input("/effort high");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.reply_box.input.read(cx).value().as_ref(), "@nexus ");
        assert_eq!(v.draft_choice(Pane::Thread).effort.as_deref(), Some("high"));
        assert_eq!(host.configurations.get(), 0, "choosing is local until sending");
        assert_eq!(v.thread.len(), 2);
    });
    cx.simulate_input("add a regression test");
    cx.run_until_parked();
    view.read_with(cx, |v, cx| {
        assert_eq!(v.thread.len(), 2, "continuing only prepares a draft");
        assert_eq!(
            v.reply_box.input.read(cx).value().as_ref(),
            "@nexus add a regression test"
        );
    });
    cx.update(|w, cx| w.draw(cx).clear(cx));
    assert!(cx.debug_bounds("board-session-note").is_some());
    click(cx, "board-send-reply");
    wait_for(cx, "continued session", |cx| {
        view.read_with(cx, |v, _| {
            v.thread.len() == 4
                && v.thread[3].text == "Second answer."
                && !v.sessions.links[&root].pending
                && v.sessions.pending.is_empty()
                && v.writing.is_none()
        })
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.destination.root.as_ref(), Some(&root));
        assert_eq!(v.sessions.links[&root].id.as_ref(), Some(&id));
        assert_eq!(
            v.sessions.links[&root].cards,
            [v.thread[1].id.clone(), v.thread[3].id.clone()]
        );
        assert!(
            v.thread
                .iter()
                .all(|m| !m.text.contains("threadData") && !m.text.contains("TEST-CODE"))
        );
        assert!(v.sessions.answer_error.is_empty());
        assert_eq!(host.checks.get(), 2);
        assert_eq!(host.configurations.get(), 1);
        assert_eq!(
            v.sessions.links[&root].choice.as_ref().unwrap().effort.as_deref(),
            Some("high")
        );
        assert!(
            v.thread
                .iter()
                .all(|m| !m.text.contains("/effort") && !m.text.contains("/model"))
        );
        assert!(host.sessions.borrow().iter().all(|session| session == &id));
        assert!(v.sessions.feedback.is_empty());
        assert!(!v.nexus.open && v.nexus.chats.is_empty());
    });
}

#[gpui_kit::test]
#[ignore = "needs the disposable Board on BOARD_TEST_PORT"]
fn unread_mentions_thread_drafts_and_notification_choices(cx: &mut TestAppContext) {
    use super::conversations::Mode;
    crate::paths::set_new_design_in_memory(true);
    let (view, cx, url) = board_window(cx);
    let peer = Board::new(&url, "local-peer").expect("teammate");
    let path = "triage";
    let other = "updates";

    let root = runtime().block_on(async {
        peer.post(&NewMessage::post(other, "Release updates")).await.unwrap();
        peer.post(&NewMessage::post(path, "Please check the icon"))
            .await
            .unwrap()
    });
    click(cx, "board-refresh");
    wait_for(cx, "new channels and workspace cursor", |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        view.read_with(cx, |v, _| {
            !v.loading && v.unread.following() && v.directory.channels.iter().any(|c| c.path == path)
        })
    });
    click(cx, "board-unread");
    click(cx, "board-unread-filter");
    view.update(cx, |v, cx| {
        assert!(v.activity.unread_only);
        assert_eq!(v.conversations.mode, Some(Mode::Unread));
        v.mark_all_read(cx);
    });
    let reply = runtime().block_on(async {
        peer.post(&NewMessage::post(other, "Now available")).await.unwrap();
        let mention = peer
            .post(&NewMessage::reply(&root.id, "@[nexus:user:usr_desktop] take a look"))
            .await
            .unwrap();
        peer.post(&NewMessage::reply(&root.id, "Another reply")).await.unwrap();
        mention
    });
    wait_for(cx, "priority mention and ordinary unread", |cx| {
        cx.executor().advance_clock(Duration::from_secs(1));
        view.read_with(cx, |v, _| v.unread_count() == 2 && v.activity.order.len() == 2)
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.activity.order[0].path.as_deref(), Some(path));
        assert_eq!(v.activity.unread_preview(path).unwrap().id, reply.id);
        assert!(v.unread_direct());
    });
    view.update_in(cx, |v, w, cx| {
        let elsewhere = nexus_desktop_services::notify::ChannelMention {
            scope: "different workspace".into(),
            path: path.into(),
            root: root.id.clone(),
            message: reply.id.clone(),
        };
        assert!(!v.open_mention(&elsewhere, w, cx));
        assert_eq!(v.conversations.mode, Some(Mode::Unread));
        assert!(v.unread(path));
    });
    click(cx, "board-view-mention");
    assert_eq!(
        view.read_with(cx, |v, _| v.destination.root.clone()),
        Some(root.id.clone())
    );
    wait_for(cx, "revealed mention", |cx| {
        view.read_with(cx, |v, _| !v.loading && v.thread.len() == 3)
    });
    view.read_with(cx, |v, _| {
        assert_eq!(v.destination.root.as_ref(), Some(&root.id));
        assert_eq!(v.conversations.matched.as_ref(), Some(&reply.id));
        assert!(v.unread(other) && !v.unread(path));
    });
    click(cx, "board-thread-bell");
    click(cx, "board-mute");
    assert!(view.read_with(cx, |v, _| v.muted(&v.destination) && !v.muted(&v.target(Pane::Channel))));
    click(cx, "board-channel-bell");
    click(cx, "board-mute");
    click(cx, "board-thread-bell");
    click(cx, "board-mentions");
    assert!(view.read_with(cx, |v, _| !v.muted(&v.destination) && v.muted(&v.target(Pane::Channel))));
    click(cx, "board-channel-bell");
    click(cx, "board-mentions");
    type_text(cx, &view, "The contrast is better");
    click(cx, "board-threads");
    wait_for(cx, "thread list", |cx| {
        view.read_with(cx, |v, _| !v.activity.order.is_empty() && v.activity.loading.is_none())
    });
    click(cx, "board-drafts");
    view.read_with(cx, |v, _| {
        assert!(v.activity.order.as_slice() == std::slice::from_ref(&v.destination))
    });
    click(cx, "board-topic");
    view.read_with(cx, |v, cx| {
        assert!(v.conversations.preview);
        assert_eq!(v.reply_box.input.read(cx).value().as_ref(), "The contrast is better");
    });
    click(cx, "board-close-topic");
    click(cx, "board-unread");
    click(cx, "board-mark-read");
    view.update(cx, |v, cx| {
        assert_eq!(v.conversations.mode, Some(Mode::Unread));
        assert_eq!(v.unread_count(), 0);
        v.mark_unread_for_test(path);
        v.mark_unread_for_test(other);
        v.reconcile_activity(cx);
        cx.notify();
    });
    click(cx, "board-read-all");
    assert!(view.read_with(cx, |v, _| v.unread_count() == 0 && v.activity.order.is_empty()));
}

#[gpui_kit::test]
#[ignore = "needs the disposable Board on BOARD_TEST_PORT"]
fn video_plays_only_on_request_and_keeps_download_separate(cx: &mut TestAppContext) {
    use super::VideoFormat;
    use gpui_kit::{AnyView, App, AppContext, Context, IntoElement, Render, Window, div};

    const CLIP: &[u8] = b"\x1a\x45\xdf\xa3\x9fwebm";
    struct TestPlayer;
    impl Render for TestPlayer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    struct VideoHost(Cell<usize>);
    impl Host for VideoHost {
        fn visible(&self, _: &App) -> bool {
            true
        }
        fn sidebar_width(&self, _: &App) -> f32 {
            0.
        }
        fn video_player(&self, format: VideoFormat, bytes: Vec<u8>, _: &mut Window, cx: &mut App) -> Option<AnyView> {
            assert_eq!(format, VideoFormat::Webm);
            assert_eq!(bytes, CLIP);
            self.0.set(self.0.get() + 1);
            Some(cx.new(|_| TestPlayer).into())
        }
    }

    let (view, cx, url) = board_window(cx);
    let board = Board::new(&url, "local-fixture").unwrap();
    let host = Rc::new(VideoHost(Cell::new(0)));
    // Files sent before the player existed only carried their extension.
    let clip = runtime()
        .block_on(board.upload("recording.WEBM", "application/octet-stream", CLIP.to_vec()))
        .unwrap();
    view.update_in(cx, |v, w, cx| {
        v.host = Some(host.clone());
        v.select(
            Destination {
                path: Some("video-test".into()),
                root: None,
            },
            w,
            cx,
        );
        v.channel_box.editor.draft.files.push(clip);
        v.send(Pane::Channel, w, cx);
    });
    wait_for(cx, "saved video", |cx| {
        view.read_with(cx, |v, _| v.roots.len() == 1 && v.local_posts(Pane::Channel).is_empty())
    });
    assert_eq!(host.0.get(), 0);
    click(cx, "board-video-play");
    wait_for(cx, "video handed to the media player", |_| host.0.get() == 1);
    assert!(!cx.did_prompt_for_new_path());
    click(cx, "board-media-close");
    click(cx, "board-download");
    wait_for(cx, "explicit video download", |cx| cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    assert_eq!(host.0.get(), 1);
    view.read_with(cx, |v, _| assert!(v.media.is_none()));
}
