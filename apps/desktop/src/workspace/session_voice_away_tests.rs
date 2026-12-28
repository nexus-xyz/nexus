//! A session's call away from its session's view, and a steer while the agent works: headless, with the fixture of
//! `session_voice_tests.rs`. The runner's calls are recorded.

use super::away::session_ended;
use super::tests::{Calls, SESSION, open_call, recording};
use super::*;
use crate::voice::call::VoiceState;
use crate::workspace::machine_source::MachineSource;
use core::prelude::v1::test;
use std::sync::Arc;

#[test]
fn a_session_ends_when_it_is_archived_or_leaves_a_loaded_list() {
    assert!(!session_ended(Some(false), true, false), "listed and live");
    assert!(session_ended(Some(true), true, false), "archived");
    assert!(session_ended(None, true, false), "deleted");
    assert!(!session_ended(None, false, false), "the list is still loading");
    assert!(!session_ended(None, true, true), "still being made");
}

/// A workspace showing session [`SESSION`], loaded through event 4, its commands recorded in `calls`.
fn session_workspace<'a>(
    calls: &Calls,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut gpui_kit::VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let runs = recording(calls);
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
        workspace._code_poll = Task::ready(());
        workspace.auth = crate::workspace::Auth::SignedIn;
        let mut session = crate::workspace::session_keys::tests::session(SESSION);
        session.status = crate::code::Status::Idle;
        workspace.projects = vec![crate::code::CodeProject {
            id: "proj".into(),
            name: "proj".into(),
            branch: None,
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![session],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        workspace.code_state.run_fixtures.insert(SESSION.into(), runs);
        let mut view = crate::workspace::code_view::new_code_view(SESSION.into(), window, cx);
        view.loaded = true;
        view.last_seq = 4;
        workspace.view = View::Code(view);
        workspace
    });
    cx.run_until_parked();
    (workspace, cx)
}

/// The `wb_send`s recorded so far, waited for: the runner sends on its own runtime. Each send carries a fresh message
/// id (`send_once`), checked here and left out of what is returned.
fn sends(calls: &Calls, count: usize, cx: &mut gpui_kit::VisualTestContext) -> Vec<serde_json::Value> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        let sent: Vec<_> = calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == "wb_send")
            .map(|(_, args)| {
                let mut args = args.clone();
                let id = args.as_object_mut().and_then(|args| args.remove("messageId"));
                assert!(
                    id.as_ref().and_then(|id| id.as_str()).is_some_and(|id| !id.is_empty()),
                    "a send names its message"
                );
                args
            })
            .collect();
        if sent.len() >= count {
            return sent;
        }
        assert!(std::time::Instant::now() < deadline, "{} of {count} sent", sent.len());
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn message(text: &str) -> serde_json::Value {
    serde_json::json!({ "threadId": SESSION, "text": text, "images": [], "files": [], "queued": true })
}

/// Words said while the agent works on the turn are a steer: they go to the session as Enter sends a typed follow-up,
/// queued behind the turn, and the call follows their answer instead of dropping them.
#[gpui_kit::test]
fn words_while_the_agent_works_go_to_the_session_as_a_queued_follow_up(cx: &mut TestAppContext) {
    let calls: Calls = Arc::default();
    let (workspace, cx) = session_workspace(&calls, cx);
    let pane = open_call(&workspace, cx);
    pane.update(cx, |pane, cx| pane.type_words("Run the tests again", cx));
    sends(&calls, 1, cx);
    assert_eq!(
        pane.read_with(cx, |pane, _| pane.state()),
        VoiceState::Thinking,
        "the agent works"
    );
    pane.update(cx, |pane, cx| pane.type_words("Only the unit tests", cx));
    let sent = sends(&calls, 2, cx);
    assert_eq!(
        sent[1],
        message("Only the unit tests"),
        "the steer goes as Enter queues it"
    );
    workspace.read_with(cx, |workspace, _| {
        let call = workspace.code_state.voice.call.as_ref().expect("the call goes on");
        assert_eq!(
            call.relay.as_ref().map(|relay| relay.turn),
            Some(2),
            "the steer's answer is followed"
        );
    });
}

/// Another view leaves a session's call up: its turns still go to the session, and a strip offers Open and End.
#[gpui_kit::test]
fn a_sessions_call_goes_on_in_another_view(cx: &mut TestAppContext) {
    let calls: Calls = Arc::default();
    let (workspace, cx) = session_workspace(&calls, cx);
    let pane = open_call(&workspace, cx);
    workspace.update(cx, |workspace, cx| workspace.set_view(View::Inbox, cx));
    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.code_state.voice.away_session(), Some(SESSION));
        assert!(!pane.read(cx).ended(), "the call goes on");
        let away = workspace.code_state.voice.call.as_ref().unwrap().away.as_ref().unwrap();
        assert_eq!(away.seen, 4, "it knows the session through event 4");
    });
    pane.update(cx, |pane, cx| pane.type_words("Open a pull request", cx));
    assert_eq!(sends(&calls, 1, cx), [message("Open a pull request")]);
    workspace.read_with(cx, |workspace, _| {
        let call = workspace.code_state.voice.call.as_ref().unwrap();
        assert_eq!(call.relay, Some(crate::voice::relay::Relay::new(1, 4)));
    });
    // Back in the session, the view's own reads follow the turn again.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.set_view(
            View::Code(crate::workspace::code_view::new_code_view(SESSION.into(), window, cx)),
            cx,
        );
        assert_eq!(workspace.code_state.voice.away_session(), None);
        assert_eq!(
            workspace.code_state.voice.pane(&Place::Session(SESSION.into()), cx),
            Some(pane.clone())
        );
    });
}

/// The strip's End ends the call; so does the session's archive, and a change of organization.
#[gpui_kit::test]
fn a_call_away_ends_with_end_the_session_or_the_organization(cx: &mut TestAppContext) {
    let calls: Calls = Arc::default();
    let (workspace, cx) = session_workspace(&calls, cx);
    let pane = open_call(&workspace, cx);
    workspace.update(cx, |workspace, cx| {
        workspace.set_view(View::Inbox, cx);
        workspace.code_state.voice.end_call(cx);
        assert!(workspace.code_state.voice.call.is_none());
        assert!(pane.read(cx).ended());
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.set_view(
            View::Code(crate::workspace::code_view::new_code_view(SESSION.into(), window, cx)),
            cx,
        );
    });
    let pane = open_call(&workspace, cx);
    workspace.update(cx, |workspace, cx| {
        workspace.set_view(View::Inbox, cx);
        workspace.projects[0].sessions[0].archived = true;
        away::refresh(workspace, cx);
        assert!(workspace.code_state.voice.call.is_none(), "the session was archived");
        assert!(pane.read(cx).ended());
    });

    workspace.update_in(cx, |workspace, window, cx| {
        workspace.projects[0].sessions[0].archived = false;
        workspace.set_view(
            View::Code(crate::workspace::code_view::new_code_view(SESSION.into(), window, cx)),
            cx,
        );
    });
    let pane = open_call(&workspace, cx);
    workspace.update(cx, |workspace, cx| {
        workspace.set_view(View::Inbox, cx);
        workspace.leave_org(cx);
        assert!(workspace.code_state.voice.call.is_none(), "another organization");
        assert!(pane.read(cx).ended());
    });
}

/// A call in New session still ends with its view: no session holds its turns yet.
#[gpui_kit::test]
fn a_new_sessions_call_ends_with_its_view(cx: &mut TestAppContext) {
    let calls: Calls = Arc::default();
    let (workspace, cx) = session_workspace(&calls, cx);
    workspace.update(cx, |workspace, cx| workspace.set_view(View::NewCode, cx));
    let pane = open_call(&workspace, cx);
    workspace.update(cx, |workspace, cx| {
        workspace.set_view(View::Inbox, cx);
        assert!(workspace.code_state.voice.call.is_none());
        assert!(pane.read(cx).ended());
    });
}
