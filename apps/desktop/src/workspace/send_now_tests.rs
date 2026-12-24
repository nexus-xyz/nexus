//! Enter, Cmd+Enter and Send now's keys in a Code session's composer, as each message reaches the session's server.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use crate::code::{Block, CodeProject, Status};
use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::Runs;
use crate::workspace::session_keys::tests::session;
use crate::workspace::{Auth, View, Workspace};

type Calls = Arc<Mutex<Vec<(&'static str, Value)>>>;

/// A signed-in workspace with one Code session open, whose commands go to `Calls`.
fn workspace(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext, Calls) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.bind_keys(crate::key_bindings());
    });
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let calls: Calls = Arc::default();
    let sent = calls.clone();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.auth = Auth::SignedIn;
        let runs = Runs::deferred(
            "test-machine",
            Arc::new(move |command, args| {
                sent.lock().unwrap().push((command, args));
                let (send, receive) = futures::channel::oneshot::channel();
                let _ = send.send(Ok(Value::Null));
                receive
            }),
        );
        workspace.code_state.run_fixtures.insert("keys".into(), runs);
        let mut view = crate::workspace::code_view::new_code_view("keys".into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace
    });
    cx.run_until_parked();
    workspace.update(cx, |workspace, _| {
        workspace.projects = vec![CodeProject {
            id: "project".into(),
            name: "project".into(),
            branch: None,
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![session("keys")],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
    });
    (workspace, cx, calls)
}

fn stroke(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, text: &str, keys: &str) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.composer.text.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx);
        });
        workspace
            .composer
            .edit(cx, |composer, _| composer.empty = text.is_empty());
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// Types `text` in the composer, presses `keys`, and returns what the session's server was asked to `command`.
fn press(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
    calls: &Calls,
    text: &str,
    keys: &str,
    command: &str,
) -> Value {
    calls.lock().unwrap().clear();
    stroke(workspace, cx, text, keys);
    // The send leaves on the runtime's own thread.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if let Some((_, args)) = calls.lock().unwrap().iter().find(|(name, _)| *name == command) {
            let mut args = args.clone();
            // Each send carries a fresh id of its own, so a send made again reaches the agent once. A steer moves a
            // message already logged, so it has none.
            if command == "wb_send" {
                let id = args.as_object_mut().and_then(|args| args.remove("messageId"));
                assert!(
                    id.as_ref()
                        .and_then(|id| id.as_str())
                        .is_some_and(|id| id.starts_with("m_")),
                    "{keys} sent no message id: {args}"
                );
            }
            return args;
        }
        assert!(
            Instant::now() < deadline,
            "{keys} sent nothing: {:?}",
            calls.lock().unwrap()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui_kit::test]
fn enter_queues_and_send_now_sends_into_the_turn(cx: &mut TestAppContext) {
    let (workspace, cx, calls) = workspace(cx);
    let sent = press(&workspace, cx, &calls, "after this turn", "enter", "wb_send");
    assert_eq!(
        sent,
        json!({ "threadId": "keys", "text": "after this turn", "images": [], "files": [], "queued": true })
    );
    let sent = press(&workspace, cx, &calls, "into this turn", "ctrl-enter", "wb_send");
    assert_eq!(
        sent,
        json!({ "threadId": "keys", "text": "into this turn", "images": [], "files": [] })
    );
    #[cfg(target_os = "macos")]
    {
        let sent = press(&workspace, cx, &calls, "right now", "cmd-enter", "wb_send");
        assert_eq!(
            sent,
            json!({ "threadId": "keys", "text": "right now", "images": [], "files": [] })
        );
    }
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(
            workspace.composer.text.read(cx).value().as_ref(),
            "",
            "Send now's keys type no new line"
        );
    });
}

fn queue(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> tempfile::TempDir {
    let data = tempfile::tempdir().unwrap();
    let (runner, _events) = crate::code_run::test_runner(data.path().into(), "|");
    workspace.update(cx, |workspace, _| {
        workspace.runner = Some(std::rc::Rc::new(runner));
        workspace.projects[0].sessions[0].status = Status::Running;
        assert!(workspace.code_running());
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        view.blocks = vec![
            Block::Queued {
                seq: 7,
                text: "first in line".into(),
            },
            Block::Queued {
                seq: 9,
                text: "second".into(),
            },
        ];
    });
    data
}

#[gpui_kit::test]
fn send_now_with_nothing_typed_sends_the_first_queued_message(cx: &mut TestAppContext) {
    let (workspace, cx, calls) = workspace(cx);
    let _data = queue(&workspace, cx);
    workspace.update_in(cx, |ws, window, cx| {
        ws.sync_placeholder(window, cx);
        let keys = crate::shortcut_label::label("ctrl-enter");
        assert_eq!(
            ws.composer.state(cx).placeholder,
            format!("Enter queues · {keys} sends now")
        );
    });
    let sent = press(&workspace, cx, &calls, "my draft", "ctrl-enter", "wb_send");
    assert_eq!(
        sent,
        json!({ "threadId": "keys", "text": "my draft", "images": [], "files": [] })
    );
    let asked = press(&workspace, cx, &calls, "", "ctrl-enter", "wb_queue_steer");
    assert_eq!(asked, json!({ "threadId": "keys", "seq": 7 }));
    stroke(&workspace, cx, "", "ctrl-enter");
    workspace.read_with(cx, |workspace, _| {
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        assert_eq!(view.dock.acting.iter().copied().collect::<Vec<_>>(), [7]);
    });
}

#[gpui_kit::test]
fn send_now_saves_a_queue_edit_without_steering(cx: &mut TestAppContext) {
    let (workspace, cx, calls) = workspace(cx);
    let _data = queue(&workspace, cx);
    workspace.update_in(cx, |ws, window, cx| ws.edit_queued(7, "first in line", window, cx));
    let edit = press(&workspace, cx, &calls, "revised", "ctrl-enter", "wb_queue_edit");
    assert_eq!(edit["seq"], 7);
    assert_eq!(edit["text"], "revised");
}

#[gpui_kit::test]
fn send_now_respects_attachments_and_custom_acp(cx: &mut TestAppContext) {
    let (workspace, cx, calls) = workspace(cx);
    let _data = queue(&workspace, cx);
    workspace.update(cx, |ws, cx| ws.composer.edit(cx, |state, _| state.attaching = 1));
    stroke(&workspace, cx, "", "ctrl-enter");
    workspace.update(cx, |ws, cx| {
        ws.composer.edit(cx, |state, _| state.attaching = 0);
        let View::Code(view) = &mut ws.view else { unreachable!() };
        assert!(view.dock.acting.is_empty());
        let id = "0194115b-73ce-7000-8000-000000000001";
        view.id = id.into();
        ws.projects[0].sessions[0].id = id.into();
        let runs = ws.code_state.run_fixtures.remove("keys").unwrap();
        ws.code_state.run_fixtures.insert(id.into(), runs);
        assert!(!ws.code_can_steer());
    });
    stroke(&workspace, cx, "", "ctrl-enter");
    workspace.read_with(cx, |ws, _| {
        let View::Code(view) = &ws.view else { unreachable!() };
        assert!(view.dock.acting.is_empty());
    });
    let sent = press(&workspace, cx, &calls, "wait", "ctrl-enter", "wb_send");
    assert_eq!(sent["queued"], true);
}

#[gpui_kit::test]
fn workbench_keys_and_overrides_leave_the_draft_alone(cx: &mut TestAppContext) {
    use nexus_desktop_core::key_bindings::KeyBinding;
    let (workspace, cx, _) = workspace(cx);
    let keys = crate::shortcut_label::MAXIMIZE_WORKBENCH;
    stroke(&workspace, cx, "keep", keys);
    workspace.read_with(cx, |ws, cx| {
        assert!(ws.side.maximized);
        assert_eq!(ws.composer.text.read(cx).value().as_ref(), "keep");
    });
    cx.simulate_keystrokes(keys);
    cx.update(|_, cx| {
        crate::key_bindings::apply(
            cx,
            [("expand-workbench".into(), Some(KeyBinding::mod_key("o").shift()))].into(),
        )
    });
    stroke(&workspace, cx, "keep", keys);
    cx.update(|_, cx| crate::key_bindings::apply(cx, Default::default()));
    workspace.read_with(cx, |ws, cx| {
        assert!(!ws.side.maximized);
        assert_eq!(ws.composer.text.read(cx).value().as_ref(), "keep");
    });
}

/// Stops the session's turn with the messages 7 and 9 behind it. `held`: the log says they wait for the person.
fn stopped_with_two(workspace: &Entity<Workspace>, held: bool, cx: &mut VisualTestContext) {
    workspace.update(cx, |workspace, cx| {
        workspace.projects[0].sessions[0].status = crate::code::Status::Idle;
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        view.blocks = [(7, "first in line"), (9, "second")]
            .map(|(seq, text)| Block::Queued { seq, text: text.into() })
            .into();
        if held {
            view.queue.hold(7);
            view.queue.hold(9);
        }
        cx.notify();
    });
    cx.update(|_, cx| cx.set_reduce_motion(true));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Enter in an empty box is Resume: the first message that waits goes, and the engine sends the others after it.
#[gpui_kit::test]
fn enter_with_nothing_typed_resumes_the_messages_a_stop_kept(cx: &mut TestAppContext) {
    let (workspace, cx, calls) = workspace(cx);
    stopped_with_two(&workspace, true, cx);
    let asked = press(&workspace, cx, &calls, "", "enter", "wb_queue_steer");
    assert_eq!(asked, json!({ "threadId": "keys", "seq": 7 }));
}

#[gpui_kit::test]
fn resume_shows_only_while_messages_wait_for_the_person(cx: &mut TestAppContext) {
    let (workspace, cx, _) = workspace(cx);
    stopped_with_two(&workspace, false, cx);
    assert!(cx.debug_bounds("code-queue-resume").is_none(), "they go by themselves");
    stopped_with_two(&workspace, true, cx);
    assert!(cx.debug_bounds("code-queue-resume").is_some());
}
