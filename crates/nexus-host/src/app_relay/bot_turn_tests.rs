use std::sync::Arc;

use super::*;

fn grant(run: &str) -> Grant {
    Grant {
        thread: "t1".into(),
        scope: "gw|acme".into(),
        run: run.into(),
        sign_in: "me".into(),
    }
}

fn bound(dir: &std::path::Path) -> BotTurns {
    let host = Arc::new(crate::gateway::HeadlessHost::new(
        None,
        dir.to_path_buf(),
        crate::server::Hub::new(),
        nexus_workbench::process::Shell::sh(),
        true,
        nexus_workbench::provider::LocalProvidersOptIn::Disabled,
    ));
    let store = nexus_workbench::store::Store::in_memory().expect("store");
    let workbench = Workbench::new(store, host, nexus_workbench::Config::default()).expect("workbench");
    let turns = BotTurns::default();
    turns.bind(workbench, tokio::runtime::Handle::current());
    turns
}

fn header(head: &str, name: &str) -> Vec<String> {
    head.lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .filter(|(header, _)| header.trim().eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_string())
        .collect()
}

/// A session Gateway does not own starts no forwarding, and its calls go as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_gateway_does_not_own_sends_its_calls_itself() {
    let dir = tempfile::tempdir().expect("dir");
    let turns = Arc::new(bound(dir.path()));
    assert!(!turns.launch("t1", "run-a", "https://gateway.invalid"));
    let open = json!({ "open": { "tool": "createPage", "arguments": {} } });
    let answer = nexus_task::spawn_blocking(move || turns.answer(&grant("run-a"), &open))
        .await
        .expect("answer");
    assert_eq!(answer, json!({ "direct": true }));
}

/// The token goes only with the calls of the run its call was opened for, under the host's header: never one the
/// child sends, never once the workbench holds it no more (renewed, its input ended, a fence), and never after the
/// call closes or its run ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_handle_lends_its_token_only_to_its_own_run() {
    let dir = tempfile::tempdir().expect("dir");
    let (url, seen) = crate::test_http::gateway_heads(1, |_, _| json!({ "id": "art_1" })).await;
    let turns = Arc::new(bound(dir.path()));
    let (workbench, _) = turns.bound.get().expect("bound");
    workbench.set_gateway_owner("t1").expect("owner");
    workbench.set_turn_token("t1", "m_1", "turn-secret").expect("token");
    for run in ["run-a", "run-b"] {
        lock(&turns.gateways).insert(run.into(), url.clone());
    }
    let open = |token: &str| Open {
        run: "run-a".into(),
        thread: "t1".into(),
        token: token.into(),
    };
    lock(&turns.open).insert("h1".into(), open("turn-secret"));
    let ask = |run: &'static str, message: Value| {
        let turns = turns.clone();
        nexus_task::spawn_blocking(move || turns.answer(&grant(run), &message))
    };
    let call = json!({ "call": "h1", "method": "POST", "path": "/v1/pages", "apiKey": "nxk_child",
                       "headers": [[nexus_client::bot_turn::HEADER, "forged"]], "body": { "title": "T" } });

    let other = ask("run-b", call.clone()).await.expect("answer");
    assert!(other["refused"].is_string(), "{other}");
    ask("run-b", json!({ "close": "h1" })).await.expect("answer");
    let sent = ask("run-a", call.clone()).await.expect("answer");
    assert_eq!(sent, json!({ "result": { "id": "art_1" } }));
    let (head, body) = seen.await.expect("requests").remove(0);
    assert_eq!(header(&head, nexus_client::bot_turn::HEADER), ["turn-secret"]);
    assert_eq!(crate::test_http::authorization(&head), "Bearer nxk_child");
    assert_eq!(
        serde_json::from_slice::<Value>(&body).expect("body"),
        json!({ "title": "T" })
    );

    // Gateway renewed the input's token: the old one, still in the open call, goes no more.
    workbench.set_turn_token("t1", "m_1", "renewed").expect("token");
    let stale = ask("run-a", call.clone()).await.expect("answer");
    assert!(stale["refused"].is_string(), "{stale}");

    lock(&turns.open).insert("h1".into(), open("renewed"));
    turns.end_run("run-a");
    let ended = ask("run-a", call).await.expect("answer");
    assert!(ended["refused"].is_string(), "{ended}");
}

#[test]
fn a_failure_reaches_the_child_as_gateway_gave_it() {
    let failures = [
        Error::from(CoreError {
            status: 409,
            message: "starting".into(),
            code: Some(nexus_client::bot_turn::STARTING.into()),
            interval: Some(1.5),
            details: Some(json!({ "x": 1 })),
        }),
        Error::Transport(Transport::Timeout),
        Error::Transport(Transport::Unreachable("refused".into())),
        Error::Transport(Transport::Other("other".into())),
    ];
    for error in failures {
        assert_eq!(from_failure(&failure(&error)), error);
    }
}
