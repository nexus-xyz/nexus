//! A session's voice call leaves its end-of-call card in the session's log (`wb_voice_call`): the transcript builds
//! it from the typed event, and the session's view draws it with the Assistant's card. Headless: the fixture of
//! `session_message_tests.rs`.

use super::*;
use crate::code::{Block, Transcript};
use crate::voice::VoiceSummary;
use crate::voice::call::{VoiceTurn, Who};
use crate::workspace::code_view::CodeView;
use crate::workspace::machine_source::MachineSource;
use core::prelude::v1::test;
use nexus_workbench::event::{VoiceCall, WbEvent};
use std::sync::Arc;

const SESSION: &str = "voice-card";

fn summary() -> VoiceSummary {
    VoiceSummary {
        length: "40 s".into(),
        done: vec!["Asked: Run the tests.".into()],
        acted: false,
        line: "40 s · 1 question".into(),
        turns: vec![
            VoiceTurn {
                who: Who::You,
                text: "Run the tests.".into(),
                at: 1_000,
            },
            VoiceTurn {
                who: Who::Nexus,
                text: "All tests pass.".into(),
                at: 9_000,
            },
        ],
        started_at: 1_000,
    }
}

/// The session's log: the person's message, then the call's card.
fn transcript() -> Transcript {
    let call: VoiceCall = summary().into();
    Transcript::of(vec![
        (
            1,
            1,
            WbEvent::User {
                text: "Run the tests.".into(),
                images: Vec::new(),
                from: None,
            },
        ),
        (2, 2, WbEvent::VoiceCall(call)),
    ])
}

#[test]
fn the_card_is_built_from_the_typed_event_as_it_was_sent() {
    let read = transcript();
    let voice: Vec<&VoiceSummary> = read
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::Voice(summary) => Some(summary.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(voice, [&summary()]);
}

#[gpui_kit::test]
fn a_session_draws_its_voice_calls_card(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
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
        workspace.auth = crate::workspace::Auth::SignedIn;
        workspace._code_poll = Task::ready(());
        workspace.runner = None;
        workspace.code = None;
        let mut view = CodeView::new(SESSION.into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace.side.fixture_session(SESSION);
        workspace
    });
    workspace.update_in(cx, |_, window, _| window.activate_window());
    cx.run_until_parked();
    workspace.update(cx, |workspace, cx| {
        let mut session = crate::workspace::session_keys::tests::session(SESSION);
        session.project_id = "proj".into();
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
        if let View::Code(view) = &mut workspace.view {
            view.set(transcript(), cx);
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(
        cx.debug_bounds("voice-summary").is_some(),
        "the card shows in the transcript"
    );
}
