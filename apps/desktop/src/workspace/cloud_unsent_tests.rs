//! A cloud start whose session opens before its first messages went: they are the session's to send.
use core::prelude::v1::test;

use gpui_kit::TestAppContext;

use crate::cloud::waiting::{Message, Push};
use crate::code_run::CodeEvent;
use crate::workspace::cloud_view::start_failure_tests::pending;

/// The session opened while the machine could not take its waiting messages: they wait for it on this computer, in
/// order, each with the id its sends carried, and nothing says the start failed (#2352).
#[gpui_kit::test]
fn the_messages_a_start_did_not_send_wait_for_its_session(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let (workspace, cx, draft) = pending(cx);
    let queued = workspace.update_in(cx, |workspace, _, _| {
        let start = &workspace.cloud_ui.starts.iter().next().expect("a start").start;
        let late = Message {
            text: "And the changelog".into(),
            ..Message::default()
        };
        assert!(matches!(start.waiting.push(late), Push::Queued));
        let ids: Vec<(String, String)> = start
            .waiting
            .messages()
            .into_iter()
            .map(|message| (message.text, message.send_id))
            .collect();
        assert_eq!(ids.len(), 2, "two messages wait: {ids:?}");
        ids
    });
    workspace.update_in(cx, |workspace, window, cx| {
        let created = CodeEvent::Created {
            draft: draft.clone(),
            id: "t_1".into(),
        };
        workspace.on_code_events(vec![created], window, cx);
        let held = workspace.cloud_ui.held.held("t_1").expect("they wait for the session");
        let ids: Vec<(String, String)> = held
            .messages()
            .into_iter()
            .map(|message| (message.text, message.send_id))
            .collect();
        assert_eq!(ids, queued, "in order, with their ids");
        assert!(workspace.cloud_ui.held.refused("t_1").is_empty(), "nothing failed");
    });
}
