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
            workspace.follow_action_request(window, cx);
            let View::Code(view) = &workspace.view else {
                panic!("a session view")
            };
            let Some(session) = workspace.code_session() else {
                return div().into_any_element();
            };
            render_action_card(
                &view.action_card,
                &session.action_requests[0],
                session.action_requests.len(),
                Palette::for_choice(workspace.theme, window.appearance()),
                cx,
            )
        })
    }
}

fn with_card(cx: &mut TestAppContext, exercise: impl FnOnce(Entity<Workspace>, &mut VisualTestContext)) -> Vec<Value> {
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
        .filter(|(command, _)| *command == "wb_app_action_answer")
        .map(|(_, args)| args.clone())
        .collect()
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.simulate_next_frame(cx));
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
            window.simulate_next_frame(cx);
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
