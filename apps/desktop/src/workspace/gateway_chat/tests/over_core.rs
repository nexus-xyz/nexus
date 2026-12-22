//! The window's own questions, to a stand-in for the core protocol's server.
use super::followed::{Server, open, shown};
use super::{Probe, ask, fixture};
use crate::workspace::Workspace;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

/// A chat whose server takes questions over the protocol.
fn chat<'a>(probe: &Probe, cx: &'a mut TestAppContext) -> (Server, Entity<Workspace>, &'a mut VisualTestContext) {
    chat_with(&["sessions"], probe, cx)
}

fn chat_with<'a>(
    features: &[&str],
    probe: &Probe,
    cx: &'a mut TestAppContext,
) -> (Server, Entity<Workspace>, &'a mut VisualTestContext) {
    let mut server = Server::with(features, probe, cx);
    server.lists = true;
    let (workspace, cx) = fixture(cx, probe);
    open(&workspace, probe, &["One", "Two"], cx);
    server.live(cx);
    (server, workspace, cx)
}

fn send(workspace: &Entity<Workspace>, text: &str, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.ask(text.into(), Default::default(), cx);
        workspace.sync_gateway_chat(window, cx);
    });
}

#[gpui_kit::test]
fn a_plain_question_goes_over_the_protocol(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (mut server, workspace, cx) = chat(&probe, cx);
    send(&workspace, "Mine", cx);
    server.answer(cx);
    let names: Vec<&str> = server.calls.iter().filter_map(|call| call["call"].as_str()).collect();
    assert_eq!(names, ["watchSession", "configureSession", "sendSessionMessage"]);
    assert_eq!(server.calls[2]["args"]["text"], "Mine");
    server.starts("tu_mine", "Mine", cx);
    let delta = json!({"id": "tu_mine:text", "text": "Do", "offset": 0});
    server.push("sessionDelta", json!({"session": "a", "delta": delta}), cx);
    let (texts, answering) = shown(&workspace, cx);
    assert_eq!((texts[2..].join("|"), answering), ("Mine|Do".into(), true));

    // What waits in this window goes next, by the same way.
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.enqueue_chat("Next".into(), Default::default(), false, window, cx);
    });
    server.ends("tu_mine", "Done.", "completed", cx);
    let (texts, answering) = shown(&workspace, cx);
    assert_eq!((texts[2..].join("|"), answering), ("Mine|Done.|Next|".into(), true));
    assert_eq!(server.called("sendSessionMessage"), 2);
    assert!(probe.asks().is_empty());
}

#[gpui_kit::test]
fn a_question_with_more_than_words_goes_over_the_rest_api(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (mut server, workspace, cx) = chat(&probe, cx);
    workspace.update(cx, |workspace, _| workspace.choices.team = Some("team_1".into()));
    assert_eq!(ask(&workspace, cx, &probe, "For the team").prompt, "For the team");
    server.answer(cx);
    assert_eq!(server.called("sendSessionMessage"), 0);
}

#[gpui_kit::test]
fn a_team_and_web_search_go_with_the_question(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (mut server, workspace, cx) = chat_with(&["sessions", "chatSettings"], &probe, cx);
    workspace.update(cx, |workspace, _| {
        workspace.choices.team = Some("growth".into());
        workspace.choices.session_web_search = Some(true);
    });
    send(&workspace, "Mine", cx);
    server.answer(cx);
    let args = &server.calls[2]["args"];
    assert_eq!((&args["team"], &args["webSearch"]), (&json!("growth"), &json!(true)));
    assert!(probe.asks().is_empty());

    // The mark of a search goes when the answer goes on.
    server.starts("tu_mine", "Mine", cx);
    let searching = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            let entry = workspace.open_chat.entries(cx).last().expect("the answer");
            (entry.searching_web, entry.writing_page)
        })
    };
    server.tells(
        json!({"kind": "tool", "id": "t_1", "name": "web_search", "input": {}, "parent": null}),
        cx,
    );
    assert_eq!(searching(cx), (true, false));
    let delta = json!({"id": "tu_mine:text", "text": "Found", "offset": 0});
    server.push("sessionDelta", json!({"session": "a", "delta": delta}), cx);
    assert_eq!(searching(cx), (false, false));
    server.tells(
        json!({"kind": "tool", "id": "t_2", "name": "write_page", "input": {}, "parent": null}),
        cx,
    );
    assert_eq!(searching(cx), (false, true));
    server.ends("tu_mine", "Found.", "completed", cx);
    assert_eq!(searching(cx), (false, false));
}

#[gpui_kit::test]
fn a_question_the_server_holds_goes_over_the_rest_api(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (mut server, workspace, cx) = chat(&probe, cx);
    send(&workspace, "Mine", cx);
    server.answer(cx);
    let error = json!({"type": "billing_error", "code": "limit_reached", "message": "The limit was reached."});
    let held = json!([{"turn": "tu_mine", "text": "Mine", "held": true, "error": error}]);
    server.push("sessionQueue", json!({"session": "a", "queue": held}), cx);
    server.push("sessionQueue", json!({"session": "a", "queue": []}), cx);
    assert_eq!(server.called("changeQueuedMessage"), 1);
    let asks = probe.asks();
    assert_eq!(asks.iter().map(|ask| ask.prompt.as_str()).collect::<Vec<_>>(), ["Mine"]);
    // The REST API says why.
    super::complete(&probe, &asks[0], "Your plan has no more messages.");
    cx.run_until_parked();
    let texts = ["One", "Two", "Mine", "Your plan has no more messages."].map(String::from);
    assert_eq!(shown(&workspace, cx), (texts.to_vec(), false));
}

#[gpui_kit::test]
fn a_question_that_a_stop_elsewhere_holds_waits_in_the_tray(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (mut server, workspace, cx) = chat(&probe, cx);
    send(&workspace, "Mine", cx);
    server.answer(cx);
    let held = json!([{"turn": "tu_mine", "text": "Mine", "held": true}]);
    server.push("sessionQueue", json!({"session": "a", "queue": held}), cx);
    server.push("sessionQueue", json!({"session": "a", "queue": []}), cx);
    assert_eq!(server.called("changeQueuedMessage"), 1);
    assert!(probe.asks().is_empty() && !shown(&workspace, cx).1);
    workspace.read_with(cx, |workspace, _| {
        let queue = workspace.chat_queue.queues.get("a").expect("a tray");
        assert!(queue.held());
        assert_eq!(queue.items()[0].text, "Mine");
    });
}

#[gpui_kit::test]
fn stop_before_the_answer_begins_takes_the_question_back(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let (mut server, workspace, cx) = chat(&probe, cx);
    // Once before the server says which turn it is, and once after.
    for (at, taken) in [false, true].into_iter().enumerate() {
        send(&workspace, "Mine", cx);
        if taken {
            server.answer(cx);
        }
        workspace.update_in(cx, |workspace, window, cx| workspace.stop(window, cx));
        assert!(!shown(&workspace, cx).1);
        server.answer(cx);
        assert_eq!(server.called("changeQueuedMessage"), at + 1);
    }
    assert!(probe.asks().is_empty());
}
