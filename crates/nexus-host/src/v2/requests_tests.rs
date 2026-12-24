//! Who may answer what a session's agent asks for, and what a yes does. The rest is in the shared scenarios.

use nexus_protocol::conformance::AsyncTarget;
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::ui_tests::comes;
use super::watch_tests::{call, frame, host, made};

/// The agent of `a` asks to delete `b`. Answers the request's id.
async fn asks_to_delete(host: &Host) -> String {
    let asked = host.sessions["a"]
        .runs_action("session.delete", &json!({"session_id": "b"}))
        .await;
    let said: Value = serde_json::from_str(asked["content"][0]["text"].as_str().expect("a text")).expect("JSON");
    assert_eq!(said["status"], "pending", "{said}");
    said["request"].as_str().expect("a request").to_owned()
}

fn answer(session: &str, request: &str, kind: &str) -> Value {
    json!({"session": session, "request": request, "answer": {"kind": kind},
        "idempotencyKey": format!("{session}-{request}-{kind}")})
}

/// What an agent holds opens no connection, so it can answer no request of its own.
#[test]
fn an_agents_own_tokens_get_no_connection() {
    on_a_still_clock(async {
        let mut host = made(&["a", "b"], json!({})).await;
        let tokens = host.sessions["a"].holds_tokens();
        let request = asks_to_delete(&host).await;
        for token in tokens {
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": token}})).await;
            let refused = frame(&mut host).await;
            assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        }
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        assert!(frame(&mut host).await["hello"].is_object());
        let now = call(&mut host, "getSession", json!({"session": "a"})).await;
        assert_eq!(now["ok"]["requests"][0]["id"], json!(request), "{now}");
    });
}

#[test]
fn a_request_is_answered_only_in_its_own_session() {
    on_a_still_clock(async {
        let mut host = host(&["a", "b"], json!({})).await;
        let request = asks_to_delete(&host).await;
        for session in ["b", "never"] {
            let refused = call(&mut host, "answerSessionRequest", answer(session, &request, "approve")).await;
            assert!(refused["error"].is_object(), "{refused}");
        }
        let there = call(&mut host, "getSession", json!({"session": "b"})).await;
        assert_eq!(there["ok"]["row"]["id"], "b", "{there}");
        assert_eq!(there["ok"]["requests"], json!([]), "{there}");
    });
}

/// A yes runs the action. The clock runs: the delete waits for more than one job at a time.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_yes_runs_the_action_once() {
    let mut host = made(&["a", "b"], json!({})).await;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    assert!(comes(&mut host).await["hello"].is_object());
    let request = asks_to_delete(&host).await;
    host.send(json!({"id": 1, "call": "answerSessionRequest", "args": answer("a", &request, "approve")}))
        .await;
    let done = comes(&mut host).await;
    assert_eq!(done["ok"], json!({}), "{done}");
    host.send(json!({"id": 2, "call": "getSession", "args": {"session": "b"}}))
        .await;
    assert_eq!(comes(&mut host).await["error"]["code"], "session_not_found");
    host.send(json!({"id": 3, "call": "answerSessionRequest", "args": answer("a", &request, "decline")}))
        .await;
    assert_eq!(comes(&mut host).await["error"]["code"], "prompt_not_open");
}
