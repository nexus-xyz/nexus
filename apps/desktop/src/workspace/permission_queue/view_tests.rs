//! Render the production permission queue, including its actual wrapping action footer.
use super::*;
use crate::workspace::{Auth, machine_source::MachineSource};
use core::prelude::v1::test;
use gpui_kit::{TestAppContext, VisualTestContext};
use serde_json::json;
use std::sync::Arc;

struct QueueView {
    workspace: Entity<Workspace>,
    width: f32,
    limit: f32,
    draw_dock: bool,
}
impl Render for QueueView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::for_choice(crate::palette::ThemeChoice::Dark, window.appearance());
        let queue = self.workspace.update(cx, |workspace, cx| {
            let View::Code(view) = &workspace.view else {
                unreachable!()
            };
            if self.draw_dock {
                workspace.render_code_dock(view, palette, cx)
            } else {
                workspace
                    .render_permission_queue(view, palette, self.limit, cx)
                    .unwrap()
            }
        });
        div().w(px(self.width)).child(queue)
    }
}

fn fixture(cx: &mut TestAppContext) -> (Entity<QueueView>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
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
            workspace.auth = Auth::SignedIn;
            let mut view = crate::workspace::code_view::new_code_view("tray-test".into(), window, cx);
            view.blocks = (0..100)
                .map(|index| Block::Approval {
                    request_id: format!("request-{index}"),
                    tool: "Bash".into(),
                    summary: format!("Command {index}"),
                    description: Some("A long reason\n".repeat(100)),
                    input: if index == 2 {
                        json!({"command": "git status", "cwd": "/work"})
                    } else {
                        json!({"command": "echo command\n".repeat(100), "cwd": "/work"})
                    },
                    suggestions: vec![],
                    answer: None,
                    review: Default::default(),
                    moved: false,
                    message: None,
                })
                .collect();
            view.dock.permissions.follow(&view.blocks);
            workspace.view = View::Code(view);
            workspace
        });
        QueueView {
            workspace,
            width: 680.,
            limit: 300.,
            draw_dock: false,
        }
    })
}

#[gpui_kit::test]
fn real_permission_actions_fit_after_resize_and_collapsed_requests_stay_visible(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = fixture(cx);
    for (width, limit) in [(680., 300.), (320., 180.)] {
        queue.update(cx, |queue, cx| {
            queue.width = width;
            queue.limit = limit;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let tray = cx.debug_bounds("permission-tray").unwrap();
        let actions = cx.debug_bounds("permission-actions").unwrap();
        assert!(tray.size.height <= px(limit));
        assert!(actions.bottom() <= tray.bottom(), "{actions:?} must fit {tray:?}");
        assert!(actions.right() <= tray.right());
        assert!(actions.size.height > px(28.));
        // A collapsed row opens the full card when it cannot show the whole command.
        assert!(cx.debug_bounds("permission-quick-allow-request-0").is_none());
        assert!(cx.debug_bounds("permission-quick-allow-request-1").is_none());
        assert!(cx.debug_bounds("permission-quick-review-request-1").is_some());
        assert!(cx.debug_bounds("permission-quick-deny-request-1").is_some());
        assert!(cx.debug_bounds("permission-quick-allow-request-2").is_some());
    }
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_permission_group(false, false, window, cx);
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        assert!(view.dock.permissions.collapsed);
        assert_eq!(view.dock.permissions.pending(&view.blocks).len(), 100);
        assert!(view.dock.permissions.current(&view.blocks).is_none());
    });
    cx.run_until_parked();
    queue.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.debug_bounds("permission-tray").unwrap().size.height <= px(crate::command_tray::HEADER));
    assert!(cx.debug_bounds("permission-actions").is_none());
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.toggle_permission_group(true, true, window, cx);
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        assert!(view.dock.permissions.reviewing);
        assert_eq!(view.dock.permissions.open.as_deref(), Some("request-0"));
    });
}

/// One Bash request whose command fills the tray, with a rule to remember.
fn remember_fixture(cx: &mut TestAppContext) -> (Entity<QueueView>, &mut VisualTestContext) {
    let (queue, cx) = fixture(cx);
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    workspace.update(cx, |workspace, cx| {
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        view.blocks = vec![Block::Approval {
            request_id: "request-0".into(),
            tool: "Bash".into(),
            summary: "Check out the account".into(),
            description: None,
            input: json!({"command": "git checkout account\n".repeat(40), "cwd": "/work"}),
            suggestions: vec![nexus_workbench::event::PermissionSuggestion {
                kind: "addRules".into(),
                label: "label".into(),
                raw: json!({"type": "addRules", "destination": "session",
                    "rules": [{"toolName": "Bash", "ruleContent": "git checkout:*"}]}),
            }],
            answer: None,
            review: Default::default(),
            moved: false,
            message: None,
        }];
        view.dock.permissions = PermissionQueue::default();
        view.dock.permissions.follow(&view.blocks);
        cx.notify();
    });
    (queue, cx)
}

#[gpui_kit::test]
fn remember_shows_its_rules_inside_the_tray(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = remember_fixture(cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    // Allow always… sits under the long command: scroll to it, as a person does, before the click.
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    workspace.update(cx, |workspace, cx| {
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        view.dock.permissions.scroll.scroll_to_bottom();
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let remember = cx
        .debug_bounds("permission-always-request-0")
        .expect("Allow always… is drawn");
    cx.simulate_click(remember.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let tray = cx.debug_bounds("permission-tray").unwrap();
    let rule = cx
        .debug_bounds("permission-rule-request-0-0")
        .expect("the click opens the rules");
    assert!(
        rule.top() >= tray.top() && rule.bottom() <= tray.bottom(),
        "the rule {rule:?} must show inside the tray {tray:?}"
    );
}

#[gpui_kit::test]
fn a_full_review_requires_opening_the_request_and_a_deny_only_request_has_no_allow(cx: &mut TestAppContext) {
    use nexus_workbench::event::ApprovalReview;

    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = fixture(cx);
    let workspace = queue.read_with(cx, |queue, _| queue.workspace.clone());
    workspace.update(cx, |workspace, cx| {
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        for (block, required) in view
            .blocks
            .iter_mut()
            .zip([ApprovalReview::Full, ApprovalReview::DenyOnly])
        {
            let Block::Approval { review, .. } = block else {
                unreachable!()
            };
            *review = required;
        }
        cx.notify();
    });
    let redraw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    redraw(cx);
    assert!(cx.debug_bounds("permission-allow-request-0").is_some());
    assert!(cx.debug_bounds("permission-quick-allow-request-1").is_none());
    assert!(cx.debug_bounds("permission-quick-deny-request-1").is_some());
    workspace.update(cx, |workspace, cx| {
        let View::Code(view) = &mut workspace.view else {
            unreachable!()
        };
        view.dock.permissions.open = Some("request-1".into());
        cx.notify();
    });
    redraw(cx);
    assert!(cx.debug_bounds("permission-quick-allow-request-0").is_none());
    assert!(cx.debug_bounds("permission-allow-request-1").is_none());
    assert!(cx.debug_bounds("permission-deny-request-1").is_some());
}

#[gpui_kit::test]
fn a_full_review_question_shows_the_complete_input(cx: &mut TestAppContext) {
    use nexus_workbench::event::{ApprovalReview, REVIEW_FULL_APPROVAL_FEATURE};

    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (queue, cx) = fixture(cx);
    let data = tempfile::tempdir().expect("runner directory");
    let (runner, _events) = crate::code_run::test_runner(data.path().into(), "|");
    let input = json!({
        "questions":[{"question":"Which folder?","options":[{"label":"Current folder"}]}],
        "command":"echo example"
    });
    queue.update(cx, |queue, cx| {
        queue.draw_dock = true;
        queue.workspace.update(cx, |workspace, cx| {
            workspace.runner = Some(std::rc::Rc::new(runner));
            workspace.code_pane.set(900.);
            let View::Code(view) = &mut workspace.view else {
                unreachable!()
            };
            view.blocks.truncate(1);
            let Block::Approval {
                tool,
                input: args,
                description,
                review,
                ..
            } = &mut view.blocks[0]
            else {
                unreachable!()
            };
            *tool = super::super::code_dock::QUESTION_TOOL.into();
            *args = input.clone();
            *description = None;
            *review = ApprovalReview::for_request(tool, args, Some(REVIEW_FULL_APPROVAL_FEATURE));
            view.dock.permissions.follow(&view.blocks);
            cx.notify();
        });
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("question-0-0").is_none());
    assert!(cx.debug_bounds("permission-allow-request-0").is_some());
    let copy = cx
        .debug_bounds("permission-copy-request-0")
        .expect("full input is visible");
    cx.simulate_click(copy.center(), Modifiers::default());
    let displayed = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .expect("copied input");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&displayed).unwrap(), input);
}
