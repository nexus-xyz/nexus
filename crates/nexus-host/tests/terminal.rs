//! `host_terminal` on a server or a cloud machine: a host whose sessions have the shared terminal takes the person's
//! actions from a client that passed the hello's token, and from a client Gateway relays.

mod common;

use std::sync::Arc;

use common::{start, start_with};
use futures::{SinkExt, StreamExt};
use nexus_host::server::{NOT_THE_PERSON_TERMINAL, PROTOCOL, Peer, serve_socket};
use nexus_workbench::api::{Answer, Request};
use serde_json::{Value, json};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message;

const UNAVAILABLE: &str = "takes no terminal actions from an app";

fn list(id: u64) -> Request {
    Request {
        id,
        call: nexus_workbench::terminal::SERVICE_CALL.to_string(),
        args: json!({ "threadId": "no-such-session", "op": "list", "args": {} }),
    }
}

fn error(answer: &Answer) -> Option<&str> {
    match answer {
        Answer::Error(error) => Some(error.as_str()),
        _ => None,
    }
}

#[tokio::test]
async fn a_host_without_the_shared_terminal_refuses_terminal_actions() {
    let running = start("term-off");
    let reply = running.server.answer(list(1), Peer::Local).await;
    assert!(
        error(&reply.answer).is_some_and(|e| e.contains(UNAVAILABLE)),
        "{reply:?}"
    );
}

#[tokio::test]
async fn a_server_with_the_shared_terminal_takes_terminal_actions() {
    let running = start_with("term-on", true);
    assert!(
        running
            .server
            .info
            .features
            .iter()
            .any(|feature| feature == nexus_workbench::terminal::FEATURE),
        "the hello names the shared terminal"
    );
    let reply = running.server.answer(list(1), Peer::Local).await;
    // The session does not exist, so the workbench may refuse it, but the host passed the action on.
    assert!(
        !error(&reply.answer).is_some_and(|e| e.contains(UNAVAILABLE)),
        "{reply:?}"
    );
}

#[tokio::test]
async fn a_relayed_client_takes_no_terminal_actions_where_the_host_has_none() {
    let running = start("term-relay-off");
    let reply = running.server.answer(list(1), Peer::Relayed).await;
    assert!(
        error(&reply.answer).is_some_and(|e| e.contains(UNAVAILABLE)),
        "{reply:?}"
    );
}

/// A cloud machine: Gateway's relay joins only the machine owner's app, so the person's terminal actions pass.
#[tokio::test]
async fn a_relayed_client_takes_terminal_actions() {
    let running = start_with("term-relay", true);
    let (app, host) = tokio::io::duplex(64 * 1024);
    let (_stop, stopped) = watch::channel(false);
    let server = Arc::clone(&running.server);
    nexus_task::spawn(async move {
        let ws = tokio_tungstenite::accept_async(host)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        serve_socket(ws, server, stopped, Peer::Relayed).await;
    });
    let (mut ws, _) = tokio_tungstenite::client_async("ws://relayed/", app)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let hello = json!({ "hello": { "token": "", "protocol": PROTOCOL } });
    ws.send(Message::Text(hello.to_string().into()))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let request = json!({ "id": 7, "call": nexus_workbench::terminal::SERVICE_CALL, "args": list(7).args });
    let mut sent = false;
    while let Some(Ok(message)) = ws.next().await {
        let Message::Text(text) = message else { continue };
        let value: Value = serde_json::from_str(text.as_str()).unwrap_or_else(|e| panic!("{e}"));
        if value.get("hello").is_some() && !sent {
            ws.send(Message::Text(request.to_string().into()))
                .await
                .unwrap_or_else(|e| panic!("{e}"));
            sent = true;
            continue;
        }
        if value.get("id") == Some(&json!(7)) {
            // The session does not exist, so the workbench may refuse it, but the host passed the action on.
            let error = value.get("error").and_then(Value::as_str).unwrap_or_default();
            assert!(
                !error.contains(UNAVAILABLE) && error != NOT_THE_PERSON_TERMINAL,
                "{value}"
            );
            return;
        }
    }
    panic!("no answer to the terminal action");
}

/// A wake writes the machine a fresh token, and the agent that ran before the sleep still runs: its commands still run.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agents_terminal_works_after_a_wake_replaces_the_machines_token() {
    use nexus_host::files::Credentials;
    use nexus_host::gateway::HeadlessHost;
    use nexus_workbench::Host as _;

    let running = start_with("term-wake", true);
    let path = running.root.join("credentials");
    let saved = |token: &str| Credentials {
        gateway: "https://gateway.invalid".into(),
        token: token.into(),
        org: Some("acme".into()),
        label: "box".into(),
    };
    saved("nx_before_the_sleep").save(&path).expect("credentials");
    let machine = Arc::new(HeadlessHost::new(
        Some(&saved("nx_before_the_sleep")),
        running.root.clone(),
        running.hub.clone(),
        nexus_workbench::process::Shell::sh(),
        true,
        nexus_workbench::provider::LocalProvidersOptIn::Disabled,
    ));
    machine.follow_credentials(path.clone());
    assert!(machine.session_choice_identity().is_some());
    assert!(running.host.sign_in.set(machine.clone()).is_ok());

    let call = async |call: &str, args: Value| {
        let request = Request {
            id: 1,
            call: call.into(),
            args,
        };
        match running.server.answer(request, Peer::Local).await.answer {
            Answer::Ok(value) => value,
            Answer::Error(error) => panic!("{call}: {error}"),
        }
    };
    let workbench = running.api.workbench().clone();
    let turns = async |thread: &str, count: usize| {
        let ended = async {
            loop {
                let events = workbench.events(thread, 0).expect("events");
                let ends = events
                    .iter()
                    .filter(|e| matches!(e.event, nexus_workbench::event::WbEvent::TurnEnd { .. }))
                    .count();
                if ends >= count {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(30), ended)
            .await
            .expect("the turn ends");
    };

    let project = call("wb_project_add", json!({ "path": running.repo })).await;
    let create = json!({
        "projectId": project["id"], "agent": "claude", "model": null, "permissionMode": "bypassPermissions",
        "effort": null, "via": "nexus", "text": "hello", "images": [], "worktree": null,
    });
    let thread = call("wb_thread_create", create).await["id"]
        .as_str()
        .expect("thread")
        .to_string();
    turns(&thread, 1).await;

    saved("nx_after_the_wake").save(&path).expect("fresh credentials");
    assert!(machine.reload_credentials(), "the wake's token is taken");

    call(
        "wb_send",
        json!({ "threadId": thread, "text": "terminal classified", "images": [] }),
    )
    .await;
    turns(&thread, 2).await;
    let ran = workbench
        .terminal(&thread, "list", json!({}), true)
        .await
        .expect("command history");
    assert_eq!(ran[0]["command"], "echo hi", "{ran}");
    assert_eq!(ran[0]["exitCode"], 0, "{ran}");

    let _ = running.stop.send(true);
    workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&running.root);
}
