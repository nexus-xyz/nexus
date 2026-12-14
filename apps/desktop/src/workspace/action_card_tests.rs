use core::prelude::v1::test;

use std::sync::{Arc, Mutex};

use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::*;
use crate::code::CodeProject;
use crate::code::cloud_children::tests::session;
use crate::workspace::View;
use crate::workspace::code_view::CodeView;
use crate::workspace::machine_source::MachineSource;

struct CardWindow(Entity<Workspace>);

impl Render for CardWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.update(cx, |workspace, cx| {
            workspace.code_state.card_input.begin_draw(window);
            workspace.follow_session_start(window, cx);
            workspace.follow_action_request(window, cx);
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            if workspace.code_session().is_none() {
                return div().into_any_element();
            }
            div()
                .capture_key_up(cx.listener(|this, event, _, _| this.code_state.card_input.release(event)))
                .child(workspace.render_code_dock_card(
                    view,
                    Palette::for_choice(workspace.theme, window.appearance()),
                    cx,
                ))
                .into_any_element()
        })
    }
}

fn with_card(cx: &mut TestAppContext, exercise: impl FnOnce(Entity<Workspace>, &mut VisualTestContext)) -> Vec<Value> {
    cx.defer_draws_to_platform();
    cx.update(gpui_kit::init);
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let sent: Arc<Mutex<Vec<(&'static str, Value)>>> = Arc::default();
    let (root, cx) = cx.add_window_view(|window, cx| {
        CardWindow(cx.new(|cx| {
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

            let calls = sent.clone();
            let runs = super::super::runs::Runs::deferred(
                "test-machine",
                Arc::new(move |command, args| {
                    calls.lock().unwrap().push((command, args));
                    let (send, receive) = futures::channel::oneshot::channel();
                    let _ = send.send(Ok(json!({"status": "declined"})));
                    receive
                }),
            );
            workspace.code_state.run_fixtures.insert("other".into(), runs.clone());
            workspace.code_state.run_fixtures.insert("lead".into(), runs);
            let mut view = CodeView::new("lead".into(), window, cx);
            view.loaded = true;
            workspace.view = View::Code(view);
            workspace
        }))
    });
    let workspace = root.read_with(cx, |root, _| root.0.clone());
    workspace.update_in(cx, |_, window, _| window.activate_window());
    cx.run_until_parked();
    workspace.update(cx, |workspace, _| {
        let mut lead = session("lead", "project", None);
        lead.action_requests = vec![ActionRequest {
            id: "r_1".into(),
            action: "session.delete".into(),
            question: "Delete “Old work”?".into(),
            detail: "It goes for good.".into(),
        }];
        workspace.projects = vec![CodeProject {
            id: "project".into(),
            name: "project".into(),
            branch: None,
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![lead.clone(), {
                let mut other = lead;
                other.id = "other".into();
                other
            }],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
    });
    draw(cx);
    exercise(workspace, cx);
    sent.lock()
        .unwrap()
        .iter()
        .filter(|(command, _)| matches!(*command, "wb_app_action_answer" | "wb_session_start_answer"))
        .map(|(_, args)| args.clone())
        .collect()
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    dirty(cx);
    present(cx);
}

fn replace_request(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    workspace.update(cx, |workspace, _| {
        workspace.projects[0].sessions[0].action_requests[0].id = "r_2".into();
    });
}

#[gpui_kit::test]
fn stale_click_cannot_approve_the_next_request(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        let point = cx.debug_bounds("action-approve").unwrap().center();
        replace_request(&workspace, cx);
        cx.simulate_click(point, Modifiers::none());
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn a_press_cannot_cross_cards(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        let point = cx.debug_bounds("action-approve").unwrap().center();
        cx.simulate_mouse_down(point, MouseButton::Left, Modifiers::none());
        replace_request(&workspace, cx);
        draw(cx);
        cx.simulate_mouse_up(point, MouseButton::Left, Modifiers::none());
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn stale_key_cannot_decline_the_next_request(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        replace_request(&workspace, cx);
        cx.simulate_keystrokes("escape");
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn the_same_request_id_in_another_session_cannot_take_the_answer(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.view = View::Code(CodeView::new("other".into(), window, cx));
        });
        cx.simulate_keystrokes("ctrl-enter");
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn the_card_answers_once_while_sending(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.follow_action_request(window, cx);
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            let target = view.action_card.target.clone().unwrap();
            assert_eq!(target.request, "r_1");
            workspace.answer_action_request(&target, false, cx);
            // One answer at a time: a second press waits for the first.
            workspace.answer_action_request(&target, true, cx);
        });
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_1","approve":false})]
    );
}
#[gpui_kit::test]
fn a_current_click_approves(cx: &mut TestAppContext) {
    let answers = with_card(cx, |_, cx| {
        let point = cx.debug_bounds("action-approve").unwrap().center();
        cx.simulate_click(point, Modifiers::none());
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_1","approve":true})]
    );
}

#[gpui_kit::test]
fn a_current_key_declines(cx: &mut TestAppContext) {
    let answers = with_card(cx, |_, cx| cx.simulate_keystrokes("escape"));
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_1","approve":false})]
    );
}

#[gpui_kit::test]
fn a_held_key_cannot_answer_the_next_card(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        replace_request(&workspace, cx);
        draw(cx);
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("escape").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn an_old_completion_cannot_enable_a_reopened_card(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        workspace.update_in(cx, |workspace, window, cx| {
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            let old = view.action_card.target.clone().unwrap();
            workspace.answer_action_request(&old, false, cx);
            for id in ["r_2", "r_1"] {
                workspace.projects[0].sessions[0].action_requests[0].id = id.into();
                workspace.follow_action_request(window, cx);
            }
            let View::Code(view) = &mut workspace.view else {
                panic!("a session view")
            };
            let current = view.action_card.target.clone().unwrap();
            assert!(!view.action_card.send(&old));
            assert!(view.action_card.send(&current));
        });
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, _| {
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            assert!(view.action_card.sending());
        });
    });
    assert_eq!(answers.len(), 1);
}

#[gpui_kit::test]
fn a_disabled_card_ignores_clicks_and_shortcuts(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        workspace.read_with(cx, |workspace, _| {
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            let card = &view.action_card;
            assert!(card.send(card.target.as_ref().unwrap()));
        });
        draw(cx);
        let point = cx.debug_bounds("action-approve").unwrap().center();
        cx.simulate_click(point, Modifiers::none());
        cx.simulate_keystrokes("escape");
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn the_next_card_accepts_a_new_shortcut_after_display(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        replace_request(&workspace, cx);
        draw(cx);
        cx.simulate_keystrokes("ctrl-enter");
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_2","approve":true})]
    );
}

fn present(cx: &mut VisualTestContext) {
    let handle = cx.update(|window, _| window.window_handle());
    cx.test_window(handle).simulate_frame_request(RequestFrameOptions {
        require_presentation: true,
        ..Default::default()
    });
}

fn dirty(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
}

#[gpui_kit::test]
fn press_before_presentation_cannot_answer_after_release(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        present(cx);
        replace_request(&workspace, cx);
        dirty(cx);
        cx.simulate_keystrokes("escape");
        let point = cx.debug_bounds("action-approve").unwrap().center();
        cx.simulate_mouse_down(point, MouseButton::Left, Modifiers::none());
        present(cx);
        cx.simulate_mouse_up(point, MouseButton::Left, Modifiers::none());
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn escape_immediately_after_native_presentation_declines(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        present(cx);
        replace_request(&workspace, cx);
        dirty(cx);
        present(cx);
        cx.simulate_keystrokes("escape");
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_2","approve":false})]
    );
}

fn start_choice(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    use nexus_workbench::{
        event::{PermissionMode, SessionAgent},
        session_choice::StartChoice,
    };
    workspace.update(cx, |workspace, _| {
        workspace.projects[0].sessions[0].start_choices.push(StartChoice {
            id: "c_1".into(),
            title: "Review".into(),
            prompt: "Review".into(),
            agent: SessionAgent::Codex,
            via: None,
            model: None,
            permission_mode: PermissionMode::Default,
            workspace: "/repo".into(),
            can_remember: true,
            cross_project: false,
            review: None,
        })
    });
    dirty(cx);
}

#[gpui_kit::test]
fn held_approval_cannot_start_a_session(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        present(cx);
        start_choice(&workspace, cx);
        present(cx);
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("ctrl-enter").unwrap(),
            is_held: true,
            prefer_character_input: false,
        });
    });
    assert!(answers.is_empty(), "{answers:?}");
}

#[gpui_kit::test]
fn shortcut_that_draws_a_start_choice_cannot_answer_it(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        present(cx);
        start_choice(&workspace, cx);
        cx.simulate_keystrokes("ctrl-enter");
    });
    assert!(answers.is_empty(), "{answers:?}");
}

fn fresh_down(cx: &mut VisualTestContext) {
    cx.simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("ctrl-enter").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
}

#[gpui_kit::test]
fn unmarked_repeat_cannot_answer_a_successor(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        present(cx);
        fresh_down(cx);
        replace_request(&workspace, cx);
        draw(cx);
        fresh_down(cx);
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_1","approve":true})]
    );
}

#[gpui_kit::test]
fn second_click_of_a_double_click_cannot_approve_a_successor(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        present(cx);
        let point = cx.debug_bounds("action-approve").unwrap().center();
        cx.simulate_click(point, Modifiers::none());
        replace_request(&workspace, cx);
        draw(cx);
        cx.simulate_event(MouseDownEvent {
            position: point,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_event(MouseUpEvent {
            position: point,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 2,
        });
    });
    assert_eq!(
        answers,
        vec![json!({"threadId":"lead","requestId":"r_1","approve":true})]
    );
}

#[gpui_kit::test]
fn unmarked_enter_repeat_does_not_block_fresh_escape_on_start_choice(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        fresh_down(cx);
        start_choice(&workspace, cx);
        present(cx);
        fresh_down(cx);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("ctrl-enter").unwrap(),
        });
        cx.simulate_keystrokes("escape");
    });
    assert_eq!(
        answers,
        vec![
            json!({"threadId":"lead","requestId":"r_1","approve":true}),
            json!({"threadId":"lead","requestId":"c_1","choice":"here","remember":false})
        ]
    );
}

#[gpui_kit::test]
fn pending_action_takes_focus_after_start_choice_leaves(cx: &mut TestAppContext) {
    let answers = with_card(cx, |workspace, cx| {
        start_choice(&workspace, cx);
        present(cx);
        fresh_down(cx);
        workspace.update(cx, |workspace, _| {
            workspace.projects[0].sessions[0].start_choices.clear()
        });
        draw(cx);
        workspace.update_in(cx, |workspace, window, cx| {
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            assert!(view.action_card.focus.contains_focused(window, cx));
        });
        fresh_down(cx);
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("ctrl-enter").unwrap(),
        });
        fresh_down(cx);
    });
    assert_eq!(
        answers,
        vec![
            json!({"threadId":"lead","requestId":"c_1","choice":"new","remember":false}),
            json!({"threadId":"lead","requestId":"r_1","approve":true})
        ]
    );
}
