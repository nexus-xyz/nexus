//! The dock's request takes the keys on the events that change it, not when the window draws. The Workspace here is
//! never drawn: its window's root is an empty view.

use super::QUESTION_TOOL;
use crate::code::Block;
use crate::workspace::{View, Workspace, machine_source::MachineSource};
use gpui_kit::{AppContext, Context, Entity, IntoElement, Render, Task, TestAppContext, Window, div};
use serde_json::json;
use std::sync::Arc;

struct Empty;
impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Build the request before the permission queue and the dock select it.
fn fixture(cx: &mut TestAppContext, tool: &'static str) -> Entity<Workspace> {
    cx.update(gpui_kit::init);
    let (gateway, _events) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let mut entity = None;
    cx.add_window(|window, cx| {
        entity = Some(cx.new(|cx| {
            let mut workspace = Workspace::with_machine_source(
                Arc::new(gateway),
                events,
                arrivals,
                false,
                MachineSource::isolated(),
                window,
                cx,
            );
            workspace._code_poll = Task::ready(());
            workspace.runner = None;
            let mut view = crate::workspace::code_view::new_code_view("s1".into(), window, cx);
            view.blocks = vec![Block::Approval {
                request_id: "q1".into(),
                tool: tool.into(),
                summary: if tool == QUESTION_TOOL {
                    "Which branch?"
                } else {
                    "Read the file"
                }
                .into(),
                description: None,
                input: if tool == QUESTION_TOOL {
                    json!({"questions": [{"question": "Which branch?", "options": []}]})
                } else {
                    json!({"file_path": "README.md"})
                },
                suggestions: vec![],
                answer: None,
                review: Default::default(),
                moved: false,
                message: None,
            }];
            view.dock.permissions.follow(&view.blocks);
            let pending = view.dock.permissions.current(&view.blocks);
            view.dock.follow(pending, cx);
            workspace.view = View::Code(view);
            workspace
        }));
        Empty
    });
    cx.run_until_parked();
    entity.unwrap()
}

fn dock(workspace: &Workspace) -> &super::Dock {
    match &workspace.view {
        View::Code(view) => &view.dock,
        _ => unreachable!(),
    }
}

/// The transcript landing with a question waiting prepares its fields and gives the card the keys, with no frame.
#[gpui_kit::test]
fn the_transcript_landing_prepares_the_question(cx: &mut TestAppContext) {
    let workspace = fixture(cx, QUESTION_TOOL);
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(dock(workspace).questions_for, None, "nothing ran yet");
        assert!(dock(workspace).refocus, "the card waits for the keys");
    });
    workspace.update(cx, |workspace, cx| workspace.land_code_transcript(None, false, cx));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert_eq!(dock(workspace).questions_for.as_deref(), Some("q1"));
        assert!(!dock(workspace).refocus, "the card took the keys");
    });
}

/// A question's next step gives the card the keys again, with no frame.
#[gpui_kit::test]
fn a_question_step_gives_the_card_the_keys(cx: &mut TestAppContext) {
    let workspace = fixture(cx, QUESTION_TOOL);
    workspace.update(cx, |workspace, cx| workspace.land_code_transcript(None, false, cx));
    cx.run_until_parked();
    workspace.update(cx, |workspace, cx| {
        workspace.question_step(1, cx);
        assert!(dock(workspace).refocus);
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| {
        assert!(!dock(workspace).refocus, "the card took the keys")
    });
}

/// An answer that is refused keeps the person's words on the card, all but a secret, and goes again when they press Submit.
/// While it is on its way, a second press sends nothing.
#[gpui_kit::test]
fn a_refused_answer_keeps_the_words_and_goes_once_per_try(cx: &mut TestAppContext) {
    use futures::channel::oneshot;
    use std::sync::Mutex;
    type Reply = oneshot::Sender<Result<serde_json::Value, String>>;

    let workspace = fixture(cx, QUESTION_TOOL);
    let calls: Arc<Mutex<Vec<(serde_json::Value, Reply)>>> = Arc::default();
    let host = calls.clone();
    let runs = crate::workspace::runs::Runs::deferred(
        "cm_1",
        Arc::new(move |name, args| {
            assert_eq!(name, "wb_approve");
            let (send, receive) = oneshot::channel();
            host.lock().unwrap().push((args, send));
            receive
        }),
    );
    for secret in [false, true] {
        on_window(&workspace, cx, |ws, window, cx| {
            ws.code_state.run_fixtures.insert("s1".into(), runs.clone());
            let View::Code(view) = &mut ws.view else { unreachable!() };
            let Block::Approval { input, .. } = &mut view.blocks[0] else {
                unreachable!()
            };
            input["questions"][0]["isSecret"] = json!(secret);
            ws.prepare_question_fields(window, cx);
            let field = dock(ws).others[0].clone();
            field.update(cx, |state, cx| state.set_value("release-2", window, cx));
            ws.pick_custom(0, true, cx);
            ws.submit_answers(window, cx);
            ws.submit_answers(window, cx);
        });
        let (sent, reply) = calls.lock().unwrap().pop().expect("the answer went");
        assert_eq!(sent["answers"]["Which branch?"], "release-2");
        assert!(calls.lock().unwrap().is_empty(), "a second press sent it again");
        reply.send(Err("The machine did not wake.".into())).unwrap();
        cx.run_until_parked();
        workspace.read_with(cx, |ws, cx| {
            let dock = dock(ws);
            assert!(dock.permissions.error("q1").is_some());
            let kept = if secret { "" } else { "release-2" };
            assert_eq!(dock.others[0].read(cx).value().as_ref(), kept);
        });
    }
}

fn on_window(
    workspace: &Entity<Workspace>,
    cx: &mut TestAppContext,
    run: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>),
) {
    let handle = workspace.read_with(cx, |ws, _| ws.window_handle);
    cx.update_window(handle, |_, window, cx| {
        workspace.update(cx, |ws, cx| run(ws, window, cx));
    })
    .expect("workspace window");
}

fn show_board(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    ws.auth = crate::workspace::Auth::SignedIn;
    ws.org_scope.board = Some(crate::workspace::channels::ChannelsOpen::fixture(window, cx));
    ws.org_scope.board_active = true;
    window.focus(&ws.focus, cx);
}

#[gpui_kit::test]
fn board_keys_cannot_answer_a_hidden_question_or_use_session_shortcuts(cx: &mut TestAppContext) {
    let workspace = fixture(cx, QUESTION_TOOL);
    on_window(&workspace, cx, |ws, window, cx| {
        show_board(ws, window, cx);
        assert!(!ws.on_code_screen());
        ws.dock_request_changed(cx);
        for key in ["enter", "space", "1", "right"] {
            assert!(!ws.question_key(key, window, cx), "{key} belonged to Board");
        }
    });
    cx.run_until_parked();
    on_window(&workspace, cx, |ws, window, cx| {
        assert!(!dock(ws).keys.card.is_focused(window));
        assert!(dock(ws).refocus, "no hidden question may move the focus");
        assert_eq!(dock(ws).questions_for.as_deref(), Some("q1"));
        ws.org_scope.board_active = false;
        assert!(ws.on_code_screen());
        ws.prepare_question_fields(window, cx);
        assert!(!dock(ws).refocus);
    });
}

#[gpui_kit::test]
fn a_tool_request_cannot_take_focus_or_accept_board_input(cx: &mut TestAppContext) {
    let workspace = fixture(cx, "Read");
    let data = tempfile::tempdir().expect("runner directory");
    let (runner, _events) = crate::code_run::test_runner(data.path().into(), "|");
    on_window(&workspace, cx, |ws, window, cx| {
        ws.runner = Some(std::rc::Rc::new(runner));
        let View::Code(view) = &mut ws.view else {
            panic!("code fixture")
        };
        assert!(
            matches!(
                view.dock.permissions.current(&view.blocks),
                Some(Block::Approval { tool, answer: None, .. }) if tool == "Read"
            ),
            "a real tool approval must be selected before opening Board"
        );
        // The session may have scheduled focus just before Board opened.
        Workspace::defer_dock_focus(view.dock.keys.allow.clone(), window, cx);
        show_board(ws, window, cx);
        ws.focus_pending_dock(window, cx);
        ws.dock_request_changed(cx);
    });
    cx.run_until_parked();
    on_window(&workspace, cx, |ws, window, cx| {
        assert!(!dock(ws).keys.allow.is_focused(window));
        // Even stale focus on Allow must not authorize anything behind Board.
        window.focus(&dock(ws).keys.allow, cx);
        for key in ["enter", "space"] {
            assert!(!ws.approval_key(key, window, cx));
            ws.on_keystroke(&gpui_kit::Keystroke::parse(key).expect("plain key"), window, cx);
        }
        let View::Code(view) = &ws.view else {
            panic!("session changed")
        };
        assert!(matches!(
            view.dock.permissions.current(&view.blocks),
            Some(Block::Approval { answer: None, .. })
        ));
    });
}
