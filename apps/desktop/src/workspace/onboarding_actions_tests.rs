//! Onboarding's foot: one next action per step, with Skip only when it leaves a different saved state.
//! Headless: no network, no credentials.

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::foot_actions;
use crate::code::CodeProject;
use crate::onboarding::Step;
use crate::workspace::Workspace;
use crate::workspace::gateway_chat::tests::{Probe, fixture};

fn next_action(actions: &super::FootActions) -> (&str, bool) {
    (actions.next.0.as_ref(), actions.next.1)
}

#[test]
fn each_step_keeps_one_next_action_and_skip_only_when_it_differs() {
    let look = foot_actions(Step::Look, false, false, None);
    assert_eq!(next_action(&look), ("Continue", false));
    assert_eq!(look.skip, Some(("Skip", true)));
    let look_done = foot_actions(Step::Look, true, false, None);
    assert_eq!(next_action(&look_done), ("Done", false));
    assert_eq!(look_done.skip, Some(("Skip", true)));

    let plan = foot_actions(Step::Plan, false, false, None);
    assert_eq!(next_action(&plan), ("Use credits for now", true));
    assert_eq!(plan.skip, None, "the only forward action uses credits and skips Plan");
    let plan_done = foot_actions(Step::Plan, false, true, None);
    assert_eq!(next_action(&plan_done), ("Continue", false));
    assert_eq!(plan_done.skip, None);
    let plan_done_again = foot_actions(Step::Plan, true, true, None);
    assert_eq!(next_action(&plan_done_again), ("Done", false));
    let plan_done_skipping = foot_actions(Step::Plan, true, false, None);
    assert_eq!(next_action(&plan_done_skipping), ("Done", true));
    assert_eq!(plan_done_skipping.skip, None);

    let project = foot_actions(Step::Project, false, false, None);
    assert_eq!(next_action(&project), ("Start without a project", true));
    assert_eq!(project.skip, None, "Finish is not a second next action");
    let project_done = foot_actions(Step::Project, true, false, None);
    assert_eq!(next_action(&project_done), ("Done", true));
    assert_eq!(project_done.skip, None);
    let picked = foot_actions(Step::Project, false, false, Some("web"));
    assert_eq!(next_action(&picked), ("Open web", false));
    assert_eq!(picked.skip, Some(("Start without a project", true)));
    let picked_again = foot_actions(Step::Project, true, false, Some("web"));
    assert_eq!(next_action(&picked_again), ("Open web", false));
    assert_eq!(picked_again.skip, Some(("Start without a project", true)));
}

fn project(id: &str) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: Some("main".into()),
        pinned: false,
        remotes: Vec::new(),
        sessions: Vec::new(),
        machine: None,
        added_at: 1,
        empty_workspace: false,
    }
}

fn onboarding_at(
    cx: &mut TestAppContext,
    step: Step,
    projects: Vec<CodeProject>,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    let probe = Probe::new();
    let (workspace, cx) = fixture(cx, &probe);
    workspace.update_in(cx, |workspace, window, cx| {
        cx.set_global(super::layout_tests::OfflinePlanPage);
        workspace.onboarding.reset_saved_state_for_test();
        workspace.onboarding.state = Some(crate::onboarding::State::start());
        workspace.projects = projects;
        workspace.begin_onboarding(step, false);
        if step == Step::Plan {
            workspace.open_onboarding_plan(window, cx);
        }
    });
    (workspace, cx)
}

fn draw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
        });
        cx.run_until_parked();
    }
}

fn press_enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui_kit::KeyUpEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
    });
    draw(cx);
}

#[gpui_kit::test]
fn each_step_draws_one_next_action_at_860_in_both_motion_modes(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let _settings = crate::paths::IsolatedAppSettings::new();
    let (workspace, cx) = onboarding_at(cx, Step::Look, vec![project("web")]);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(860.), gpui_kit::px(900.)));
    for reduce in [false, true] {
        cx.update(|_, cx| cx.set_reduce_motion(reduce));
        for (step, pick) in [
            (Step::Look, None),
            (Step::Plan, None),
            (Step::Project, None),
            (Step::Project, Some("web")),
        ] {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.begin_onboarding(step, false);
                workspace.onboarding.flow.as_mut().unwrap().pick = pick.map(str::to_owned);
                if step == Step::Plan {
                    workspace.open_onboarding_plan(window, cx);
                }
            });
            draw(cx);
            let next = cx.debug_bounds("onboarding-continue").expect("one next action draws");
            assert!(
                next.left() >= gpui_kit::px(0.)
                    && next.right() <= gpui_kit::px(860.)
                    && next.top() >= gpui_kit::px(0.)
                    && next.bottom() <= gpui_kit::px(900.),
                "{step:?} next action stays in the 860 window: {next:?}"
            );
            let skip = cx.debug_bounds("onboarding-skip");
            match (step, pick) {
                (Step::Look, _) | (Step::Project, Some(_)) => {
                    let skip = skip.expect("a distinct skip draws beside the next action");
                    assert!(skip.right() <= next.left(), "skip sits before the next action");
                    assert!(
                        skip.left() >= gpui_kit::px(0.) && skip.bottom() <= gpui_kit::px(900.),
                        "skip stays in the 860 window: {skip:?}"
                    );
                }
                _ => assert!(skip.is_none(), "{step:?} does not show a second forward action"),
            }
        }
    }
}

#[gpui_kit::test]
fn enter_on_the_focused_next_action_walks_the_steps_at_860(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let _settings = crate::paths::IsolatedAppSettings::new();
    let (workspace, cx) = onboarding_at(cx, Step::Look, vec![]);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(860.), gpui_kit::px(900.)));
    workspace.update_in(cx, |_, window, _| window.activate_window());
    draw(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        window.focus(&workspace.onboarding.next_focus, cx);
    });
    draw(cx);

    for expected in [Step::Plan, Step::Project] {
        workspace.update_in(cx, |workspace, window, _| {
            assert!(
                workspace.onboarding.next_focus.is_focused(window),
                "focus stays on the next action"
            );
        });
        press_enter(cx);
        assert_eq!(
            workspace.read_with(cx, |workspace, _| {
                workspace.onboarding.flow.as_ref().map(|flow| flow.step)
            }),
            Some(expected)
        );
    }
    workspace.update_in(cx, |workspace, window, _| {
        assert!(workspace.onboarding.next_focus.is_focused(window));
    });
    press_enter(cx);
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.onboarding.active(), "the last Enter finishes the flow");
        let state = workspace.onboarding.state.as_ref().expect("state is kept");
        assert!(state.done);
        assert_eq!(state.skipped, vec![Step::Plan, Step::Project]);
    });
}
