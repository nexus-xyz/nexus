//! The row of an open session whose machine sleeps, and what asks for a wake. No machine is reached: a wake is recorded.
//! The tabs' tests are beside the side pane's (`side_pane/server_terminal_tests.rs`).
use core::prelude::v1::test;
use std::cell::RefCell;

use gpui_kit::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext};
use nexus_remote::machine::Status as Link;
use nexus_workbench::event::SessionAgent;

use crate::cloud::{CloudProgress, CloudState, CloudStep};
use crate::code::cloud_children::tests::machine;
use crate::machines::CloudView;
use crate::workspace::composer::ComposerEvent;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::new_code::model_picker_tests::codex_effort_catalog;
use crate::workspace::{Auth, View, Workspace};

thread_local! {
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Records a wake instead of asking the cloud machines for one.
pub(super) fn asked(machine: &str) -> bool {
    ASKED.with_borrow_mut(|asked| asked.push(machine.to_string()));
    true
}

pub(in crate::workspace) fn take_asked() -> Vec<String> {
    ASKED.take()
}

/// Session `session`'s machine `id`, asleep.
pub(in crate::workspace) fn asleep(id: &str, session: &str) -> CloudView {
    CloudView {
        status: Link::Closed,
        read: false,
        ..machine(id, session, CloudState::Sleeping)
    }
}

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    take_asked();
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    cx.add_window_view(move |window, cx| {
        let source = MachineSource::isolated();
        let gateway = std::sync::Arc::new(gateway);
        let mut workspace = Workspace::with_machine_source(gateway, events, arrivals, false, source, window, cx);
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.auth = Auth::SignedIn;
        workspace.set_cloud_machines(vec![asleep("cm_1", "cs_1")]);
        let mut view = crate::workspace::code_view::new_code_view("cs_1".into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace
    })
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector)
}

fn set_machine(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, machine: CloudView) {
    workspace.update(cx, |workspace, cx| {
        workspace.set_cloud_machines(vec![machine]);
        cx.notify();
    });
}

#[gpui_kit::test]
fn opening_typing_and_a_restored_draft_ask_for_no_wake_and_wake_does(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    assert!(drawn(cx, "cloud-asleep-row").is_some());
    // A restored draft and the person's keys reach the window as the same edit.
    workspace.update_in(cx, |workspace, window, cx| {
        let text = workspace.composer.text.clone();
        text.update(cx, |state, cx| state.set_value("half a thought", window, cx));
        workspace.composer.edit(cx, |composer, _| composer.empty = false);
        workspace.on_composer_event(&ComposerEvent::Edited, window, cx);
    });
    let wake = drawn(cx, "cloud-wake").expect("the row stays while the person types");
    assert_eq!(take_asked(), Vec::<String>::new());

    cx.simulate_click(wake.center(), Modifiers::none());
    assert_eq!(take_asked(), ["cm_1"]);
}

#[gpui_kit::test]
fn the_row_gives_way_to_a_wake_and_to_a_message_on_its_way(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let mut waking = asleep("cm_1", "cs_1");
    waking.progress = Some(CloudProgress {
        machine: "cm_1".into(),
        step: CloudStep::Start,
        detail: None,
        error: None,
        code: None,
        wake: false,
        retry: None,
    });
    set_machine(&workspace, cx, waking);
    assert!(
        drawn(cx, "cloud-asleep-row").is_none(),
        "the machine's own line shows its step"
    );
    set_machine(&workspace, cx, asleep("cm_1", "cs_1"));
    assert!(drawn(cx, "cloud-asleep-row").is_some());
    workspace.update(cx, |workspace, cx| {
        let place = crate::workspace::cloud_outgoing::Place::Transcript;
        workspace.sending("cs_1", "m_1".into(), "Wake up".into(), None, place, cx);
        cx.notify();
    });
    assert!(drawn(cx, "cloud-asleep-row").is_none(), "the message wakes it");
}

#[gpui_kit::test]
fn an_awake_machines_session_has_no_row(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    set_machine(&workspace, cx, machine("cm_1", "cs_1", CloudState::Ready));
    assert!(drawn(cx, "cloud-asleep-row").is_none());
}

/// Tells the workspace what the server says of session `cs_1`, whose machine sleeps and was not read.
fn told(workspace: &mut Workspace, mode: Option<&str>) {
    let row = serde_json::json!({
        "id": "cs_1", "kind": "code", "title": "T", "state": "stopped", "busy": false, "openPrompts": 0, "queued": 0,
        "where": {"kind": "cloud", "machine": "cm_1"}, "org": "org_1", "project": null, "agent": "codex",
        "model": "wide", "effort": "high", "mode": mode, "parent": null, "archived": false,
        "createdAt": "2026-12-21T06:30:00Z", "updatedAt": "2026-12-21T06:59:00Z",
    });
    let row = serde_json::from_value(row).expect("a row");
    workspace.machine_source.tell_row(row);
    workspace.read_told_session();
}

#[gpui_kit::test]
fn a_sleeping_session_shows_its_model_and_lists_what_it_can_change_to(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let mut machine = asleep("cm_1", "cs_1");
        machine.info.thread_id = Some("t_1".into());
        workspace.set_cloud_machines(vec![machine]);
        let view = crate::workspace::code_view::new_code_view("t_1".into(), window, cx);
        workspace.view = View::Code(view);
        workspace.code_agents = vec![codex_effort_catalog()];

        // A server that does not say how the agent works does not take a change of it either.
        told(workspace, None);
        assert!(workspace.code_session().is_none() && !workspace.picker_machine_away());

        told(workspace, Some("default"));
        let session = workspace.code_session().expect("the session, from its row");
        assert_eq!(session.picker_values().model.as_deref(), Some("wide"));
        // The machine cannot say what it has: the menu lists what a new cloud session's does, and waits for nothing.
        assert!(!workspace.picker_harness_waiting() && workspace.picker_harness_error().is_none());
        assert!(!workspace.agent_catalog(SessionAgent::Codex).is_empty());
    });
}

/// Session `session`'s machine `id`, still going to sleep.
fn stopping(id: &str, session: &str) -> CloudView {
    CloudView {
        status: Link::Closed,
        read: false,
        ..machine(id, session, CloudState::Stopping)
    }
}

fn note(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace.composer.state(cx).note.as_ref().map(|note| note.to_string())
    })
}

fn read_machines(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, machine: CloudView) {
    workspace.update(cx, |workspace, cx| {
        workspace.cloud_event(crate::session_model::Event::Machines(vec![machine]), cx)
    });
}

/// #2784: Wake during a stop asks at once (Gateway queues it) and says it waits. If the machine stops asleep, the
/// wake was refused by an older Gateway, so it is asked again, once.
#[gpui_kit::test]
fn wake_while_the_machine_goes_to_sleep_waits_and_asks_again_if_it_stops_asleep(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    set_machine(&workspace, cx, stopping("cm_1", "cs_1"));
    let wake = drawn(cx, "cloud-wake").expect("the row offers Wake");
    cx.simulate_click(wake.center(), Modifiers::none());
    assert_eq!(take_asked(), ["cm_1"], "Gateway queues it");
    assert_eq!(note(&workspace, cx), Some(crate::i18n::tr(super::WAITS).to_string()));
    read_machines(&workspace, cx, stopping("cm_1", "cs_1"));
    assert_eq!(take_asked(), Vec::<String>::new(), "still stopping");
    read_machines(&workspace, cx, asleep("cm_1", "cs_1"));
    assert_eq!(take_asked(), ["cm_1"], "asked again");
    read_machines(&workspace, cx, asleep("cm_1", "cs_1"));
    assert_eq!(take_asked(), Vec::<String>::new());
}

/// #2784: a wake queued behind a stop that goes on says it waits for the provider, not that it did nothing.
#[gpui_kit::test]
fn a_wake_behind_a_long_stop_says_it_waits_for_the_provider(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    set_machine(&workspace, cx, stopping("cm_1", "cs_1"));
    let wake = drawn(cx, "cloud-wake").expect("the row offers Wake");
    cx.simulate_click(wake.center(), Modifiers::none());
    cx.executor().advance_clock(super::WAKE_SHOWS);
    cx.run_until_parked();
    assert_eq!(
        note(&workspace, cx),
        Some(crate::i18n::tr(super::WAITS_PROVIDER).to_string())
    );
}

/// #2784: a stop that takes long shows Gateway's reason; one without a reason says Wake waits.
#[test]
fn a_long_stop_shows_gateways_reason() {
    let mut machine = stopping("cm_1", "cs_1");
    let waits = super::stopping_note(&machine);
    machine.info.error = Some("the cloud provider has not confirmed that its disk is saved".into());
    let reason = super::stopping_note(&machine);
    assert_ne!(reason, waits);
    assert!(reason.contains("has not confirmed that its disk is saved"), "{reason}");
}

/// #2784: a wake that changes nothing says so.
#[gpui_kit::test]
fn a_wake_that_changes_nothing_says_so(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let wake = drawn(cx, "cloud-wake").expect("the row offers Wake");
    cx.simulate_click(wake.center(), Modifiers::none());
    assert_eq!(take_asked(), ["cm_1"]);
    let no_wake = Some(crate::i18n::tr(super::NO_WAKE).to_string());
    assert_ne!(note(&workspace, cx), no_wake);
    cx.executor().advance_clock(super::WAKE_SHOWS);
    cx.run_until_parked();
    assert_eq!(note(&workspace, cx), no_wake);
}
