use super::*;
use crate::workspace::code_dock::QUESTION_TOOL;
use crate::workspace::runs::{Runs, Source};
use futures::channel::oneshot;

type Reply = oneshot::Sender<Result<serde_json::Value, String>>;

#[derive(Default)]
struct Answers {
    sent: Vec<serde_json::Value>,
    first_reply: Option<Reply>,
}

fn record(workspace: &mut Workspace, hold_first: bool) -> Arc<Mutex<Answers>> {
    let answers = Arc::new(Mutex::new(Answers::default()));
    let recorded = answers.clone();
    let runs = Runs::deferred_source(
        Source::Machine("box".into()),
        Arc::new(move |name, args| {
            let (send, receive) = oneshot::channel();
            if name == "wb_approve" {
                let mut answers = recorded.lock().unwrap();
                answers.sent.push(args);
                if hold_first && answers.sent.len() == 1 {
                    answers.first_reply = Some(send);
                    return receive;
                }
            }
            send.send(Ok(serde_json::Value::Null)).unwrap();
            receive
        }),
    );
    workspace.code_state.run_fixtures.insert("tray-test".into(), runs);
    answers
}

fn redraw(queue: &Entity<QueueView>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    queue.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let button = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(button.center(), Modifiers::default());
}

fn in_view(workspace: &Entity<Workspace>, index: usize, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, _| {
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        let scroll = &view.dock.permissions.scroll;
        let row = scroll.bounds_for_item(index).expect("the row is laid out");
        let body = scroll.bounds();
        row.top() + scroll.offset().y < body.bottom() && row.bottom() + scroll.offset().y > body.top()
    })
}

#[gpui_kit::test]
fn answering_a_reviewed_request_brings_the_next_open_request_into_view(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = fixture(cx);
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    let answers = workspace.update_in(cx, |workspace, window, cx| {
        let answers = record(workspace, false);
        workspace.open_notified("tray-test", false, Some("request-98".into()), window, cx);
        answers
    });
    redraw(&queue, cx);
    assert!(in_view(&workspace, 98, cx));
    click("permission-allow-request-98", cx);
    redraw(&queue, cx);
    assert_eq!(answers.lock().unwrap().sent[0]["requestId"], "request-98");
    assert!(cx.debug_bounds("permission-allow-request-0").is_some());
    assert!(
        in_view(&workspace, 0, cx),
        "the next Allow footer targets a visible row"
    );
}

fn reveal_before_allowing(cx: &mut TestAppContext, keyboard: bool) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let runner_dir = tempfile::tempdir().expect("runner directory");
    let (runner, _events) = crate::code_run::test_runner(runner_dir.path().into(), "|");
    let (queue, cx) = fixture(cx);
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    let answers = workspace.update_in(cx, |workspace, window, cx| {
        workspace.runner = Some(Rc::new(runner));
        let answers = record(workspace, false);
        workspace.open_notified("tray-test", false, Some("request-0".into()), window, cx);
        answers
    });
    redraw(&queue, cx);
    workspace.update(cx, |workspace, cx| {
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        view.dock.permissions.scroll.scroll_to_bottom();
        cx.notify();
    });
    redraw(&queue, cx);
    assert!(!in_view(&workspace, 0, cx));
    let allow = |cx: &mut VisualTestContext| {
        if keyboard {
            workspace.update_in(cx, |workspace, window, cx| {
                let View::Code(view) = &mut workspace.view else {
                    unreachable!()
                };
                view.dock.keys.gone(); // The key arrives after the card's arming interval.
                view.dock.keys.allow.focus(window, cx);
                assert!(workspace.approval_key("enter", window, cx), "the card takes Enter");
            });
        } else {
            click("permission-allow-request-0", cx);
        }
    };
    allow(cx);
    redraw(&queue, cx);
    assert!(
        answers.lock().unwrap().sent.is_empty(),
        "the first press sends no answer"
    );
    assert!(in_view(&workspace, 0, cx), "the first press reveals the request");
    allow(cx);
    cx.run_until_parked();
    let answers = answers.lock().unwrap();
    assert_eq!(answers.sent.len(), 1);
    assert_eq!(answers.sent[0]["requestId"], "request-0");
    assert_eq!(answers.sent[0]["decision"], "allow");
}

#[gpui_kit::test]
fn allow_reveals_an_offscreen_request_before_it_answers(cx: &mut TestAppContext) {
    reveal_before_allowing(cx, false);
}

#[gpui_kit::test]
fn enter_reveals_an_offscreen_request_before_it_answers(cx: &mut TestAppContext) {
    reveal_before_allowing(cx, true);
}

fn set_reason(workspace: &mut Workspace, id: &str, reason: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    workspace.request_act(id, RequestAct::Reason, window, cx);
    let View::Code(view) = &workspace.view else {
        unreachable!()
    };
    view.dock
        .reason
        .update(cx, |state, cx| state.set_value(reason, window, cx));
}

#[gpui_kit::test]
fn completing_one_answer_preserves_the_open_requests_reason(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = fixture(cx);
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    let answers = workspace.update_in(cx, |workspace, window, cx| {
        let answers = record(workspace, true);
        workspace.request_act("request-0", RequestAct::Deny, window, cx);
        workspace.open_notified("tray-test", false, Some("request-1".into()), window, cx);
        set_reason(workspace, "request-1", "Keep these files", window, cx);
        answers
    });
    let first_reply = answers
        .lock()
        .unwrap()
        .first_reply
        .take()
        .expect("first answer is in flight");
    first_reply.send(Ok(serde_json::Value::Null)).unwrap();
    redraw(&queue, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.open_notified("tray-test", false, Some("request-1".into()), window, cx);
    });
    redraw(&queue, cx);
    click("permission-deny-request-1", cx);
    cx.run_until_parked();
    let answers = answers.lock().unwrap();
    assert_eq!(answers.sent.len(), 2);
    assert_eq!(answers.sent[1]["requestId"], "request-1");
    assert_eq!(answers.sent[1]["decision"], "deny");
    assert_eq!(answers.sent[1]["message"], "Keep these files");
}

#[gpui_kit::test]
fn enter_sends_the_open_requests_reason_while_a_question_waits(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = fixture(cx);
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    let answers = workspace.update_in(cx, |workspace, window, cx| {
        let answers = record(workspace, false);
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        if let Block::Approval { description, .. } = &mut view.blocks[2] {
            *description = None;
        }
        view.blocks.push(Block::Approval {
            request_id: "question".into(),
            tool: QUESTION_TOOL.into(),
            summary: "Which branch?".into(),
            description: None,
            input: json!({"questions": [{"question": "Which branch?", "options": []}]}),
            suggestions: vec![],
            answer: None,
            moved: false,
            message: None,
        });
        workspace.open_notified("tray-test", false, Some("request-2".into()), window, cx);
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        view.dock.keys.card.focus(window, cx);
        assert!(
            !workspace.question_key("enter", window, cx),
            "the covered question cannot take Enter"
        );
        set_reason(workspace, "request-2", "Use the other branch", window, cx);
        answers
    });
    redraw(&queue, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        let reason = view.dock.reason.read(cx);
        assert!(reason.focus_handle(cx).is_focused(window));
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let answers = answers.lock().unwrap();
    assert_eq!(answers.sent.len(), 1);
    assert_eq!(answers.sent[0]["requestId"], "request-2");
    assert_eq!(answers.sent[0]["decision"], "deny");
    assert_eq!(answers.sent[0]["message"], "Use the other branch");
}
