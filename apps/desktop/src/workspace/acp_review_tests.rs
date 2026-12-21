use super::*;
use crate::windows::acp_review::{card, clear_test_card, show_test_card};
use crate::workspace::action_card::tests::{draw, with_runner};
use crate::workspace::gateway_access::GatewayAccess;
use crate::workspace::gateway_chat::tests::{Probe, account};
use core::prelude::v1::test;
use gpui_kit::component::input::{Input, InputState};
use std::sync::Arc;

struct Fixture(Entity<InputState>, Entity<ReviewCard>, CardInput);

impl Render for Fixture {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.2.begin_draw(window);
        div().child(Input::new(&self.0)).child(self.1.clone())
    }
}

fn present(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let handle = cx.update(|window, _| {
        window.refresh();
        window.window_handle()
    });
    cx.test_window(handle).simulate_frame_request(RequestFrameOptions {
        require_presentation: true,
        ..Default::default()
    });
}

fn mount(cx: &mut TestAppContext) -> (Entity<Fixture>, &mut VisualTestContext) {
    cx.defer_draws_to_platform();
    cx.update(gpui_kit::init);
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        cx.set_global(crate::pages::Theme(crate::palette::Palette::nexus(false)));
        let input = CardInput::new(window);
        let id = Uuid::new_v4();
        let card = cx.new(|cx| ReviewCard::new(id, CardContent::test_ready(id), input.clone(), cx));
        let field = cx.new(|cx| InputState::new(window, cx));
        field.read(cx).focus_handle(cx).focus(window, cx);
        Fixture(field, card, input)
    });
    present(cx);
    (fixture, cx)
}

fn propose(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let backend = Arc::new(Probe::new());
    let window = cx.update(|window, _| window.window_handle());
    cx.update(|_, cx| {
        crate::windows::retention_fixtures::register(backend.clone(), window, workspace.clone(), false, cx);
    });
    workspace.update(cx, |workspace, cx| {
        workspace.gateway = GatewayAccess::new(backend);
        workspace.org_scope.put_account(Some(account("org-a", "person-a")), cx);
        for session in &mut workspace.projects[0].sessions {
            session.action_requests.clear();
            session.status = crate::code::Status::Running;
        }
        show_test_card(workspace, workspace.account_gateway().unwrap(), cx);
    });
}

fn switch_session(workspace: &Entity<Workspace>, session: &str, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        let mut view = super::super::code_view::new_code_view(session.into(), window, cx);
        view.loaded = true;
        workspace.set_view(View::Code(view), cx);
    });
}

#[gpui_kit::test]
fn the_review_card_renders_in_the_proposing_sessions_dock(cx: &mut TestAppContext) {
    with_runner(cx, false, |workspace, cx, _| {
        propose(&workspace, cx);
        draw(cx);
        let approve = cx.debug_bounds("acp-approve").expect("the review card is drawn");
        let dock = cx
            .debug_bounds("code-primary-dock")
            .expect("the composer dock is drawn");
        assert!(dock.contains(&approve.center()));
    });
}

#[gpui_kit::test]
fn the_review_card_does_not_render_in_another_session_in_the_same_window(cx: &mut TestAppContext) {
    with_runner(cx, false, |workspace, cx, _| {
        propose(&workspace, cx);
        switch_session(&workspace, "other", cx);
        draw(cx);
        assert!(cx.debug_bounds("code-primary-dock").is_some());
        assert!(cx.debug_bounds("acp-approve").is_none());
    });
}

#[gpui_kit::test]
fn reopening_the_proposing_session_brings_back_the_pending_review(cx: &mut TestAppContext) {
    with_runner(cx, false, |workspace, cx, _| {
        propose(&workspace, cx);
        cx.update(|window, cx| assert!(card(window.window_handle().window_id(), cx).is_some()));
        switch_session(&workspace, "other", cx);
        cx.run_until_parked();
        cx.update(|window, cx| assert!(card(window.window_handle().window_id(), cx).is_none()));

        switch_session(&workspace, "lead", cx);
        draw(cx);
        assert!(cx.debug_bounds("acp-approve").is_some());
    });
}

#[gpui_kit::test]
fn the_sidebar_marks_only_the_proposing_session_as_needing_the_person(cx: &mut TestAppContext) {
    with_runner(cx, false, |workspace, cx, _| {
        propose(&workspace, cx);
        switch_session(&workspace, "other", cx);
        workspace.update(cx, |workspace, cx| {
            let sessions = &workspace.projects[0].sessions;
            for (session, needs_you) in sessions.iter().zip([true, false]) {
                assert_eq!(
                    workspace.session_mark(session, cx) == crate::code::Status::NeedsYou,
                    needs_you
                );
                assert_eq!(
                    workspace.session_status(session, cx) == crate::code::Status::NeedsYou,
                    needs_you
                );
            }
            clear_test_card(cx);
            assert_ne!(workspace.session_mark(&sessions[0], cx), crate::code::Status::NeedsYou);
            assert_eq!(workspace.session_status(&sessions[0], cx), crate::code::Status::Running);
        });
    });
}

#[gpui_kit::test]
fn escape_only_protects_the_origin_of_the_review_card(cx: &mut TestAppContext) {
    with_runner(cx, false, |workspace, cx, sent| {
        propose(&workspace, cx);
        draw(cx);
        workspace.update_in(cx, |workspace, window, cx| {
            let escape = Keystroke::parse("escape").unwrap();
            workspace.on_keystroke(&escape, window, cx);
            assert!(sent().is_empty(), "Esc keeps the proposing turn running");

            let View::Code(view) = &mut workspace.view else {
                unreachable!()
            };
            view.id = "other".into();
            workspace.on_keystroke(&escape, window, cx);
            assert_eq!(sent(), [serde_json::json!({"threadId": "other"})]);
        });
    });
}

#[gpui_kit::test]
fn a_ready_review_keeps_focus_in_the_text_field(cx: &mut TestAppContext) {
    let (fixture, cx) = mount(cx);
    fixture.update_in(cx, |fixture, window, cx| {
        assert!(fixture.1.read(cx).presented);
        assert!(fixture.0.read(cx).focus_handle(cx).is_focused(window));
    });
}

#[gpui_kit::test]
fn the_approve_control_requires_a_fresh_press_after_an_unmarked_repeat(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Sent(std::cell::Cell<usize>);
    impl Global for Sent {}
    let (fixture, cx) = mount(cx);
    let key = Keystroke::parse("enter").unwrap();
    fixture.update_in(cx, |fixture, window, cx| {
        cx.set_global(Sent::default());
        fixture.2.repeat = super::super::card_input::Repeat::UntilRelease;
        fixture.2.press(&key);
        fixture.1.update(cx, |card, cx| {
            card.submit = |_, _, _, decision, cx| {
                assert!(matches!(decision, Decision::Approve));
                let sent = &cx.global::<Sent>().0;
                sent.set(sent.get() + 1);
                true
            };
            card.keys.gone();
            card.keys.allow.focus(window, cx);
        });
    });
    present(cx);
    let down = KeyDownEvent {
        keystroke: key.clone(),
        is_held: false,
        prefer_character_input: false,
    };
    fixture.update(cx, |fixture, _| fixture.2.press(&key));
    cx.simulate_event(down.clone());
    cx.update(|_, cx| assert_eq!(cx.global::<Sent>().0.get(), 0));

    fixture.update(cx, |fixture, _| {
        fixture.2.release(&KeyUpEvent { keystroke: key.clone() });
        fixture.2.press(&key);
    });
    cx.simulate_event(down);
    cx.update(|_, cx| assert_eq!(cx.global::<Sent>().0.get(), 1));
}
