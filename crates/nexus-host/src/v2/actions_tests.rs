//! The app actions on version 2: who may run them, what the person sees, and what comes back.

use std::sync::Arc;

use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::app_actions;
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, made};
use crate::server::Peer;

/// The features of a host's hello to a client at `peer`.
pub(super) async fn joins(host: &mut Host, peer: Peer) -> Value {
    host.peer = peer;
    host.connect().await;
    let client = json!({"name": "A script", "version": "1"});
    host.send(json!({"hello": {"protocol": 2, "token": "t", "client": client}}))
        .await;
    frame(host).await["hello"]["features"].take()
}

/// The app's own service on the person's computer, signed in, with the sessions `a` and `b`.
pub(super) async fn service() -> Host {
    let mut host = made(&["a", "b"], json!({})).await;
    let server = Arc::get_mut(&mut host.server).expect("no client yet");
    server.local = server.tools_host.clone();
    server.provision = None;
    let own = server.local.as_ref().expect("the service");
    own.sign_in("https://gateway.invalid", "t", "gw|org_1");
    host
}

fn run(action: &str, args: Value, key: &str) -> Value {
    json!({"action": action, "args": args, "idempotencyKey": key})
}

async fn pinned(host: &mut Host, session: &str) -> bool {
    let answer = call(host, "getSession", json!({"session": session})).await;
    answer["ok"]["row"]["listing"]["pinned"] == true
}

#[test]
fn an_action_changes_the_app_once_and_the_person_sees_who_did_it() {
    on_a_still_clock(async {
        let mut host = service().await;
        assert!(
            joins(&mut host, Peer::Local)
                .await
                .as_array()
                .expect("features")
                .contains(&json!("actions"))
        );
        let mut notices = host.server.hub.subscribe();
        let pin = || run("session.pin", json!({"session_ids": ["a"]}), "k-1");
        let done = call(&mut host, "runAppAction", pin()).await;
        let id = done["ok"]["run"].as_str().expect("a run to undo").to_owned();
        assert!(pinned(&mut host, "a").await);
        let mut notice = || {
            std::iter::from_fn(|| notices.try_recv().ok())
                .map(|push| serde_json::from_str::<Value>(&push).expect("JSON"))
                .filter(|push| push["event"] == "wb:app_action")
                .map(|push| push["payload"].clone())
                .collect::<Vec<_>>()
        };
        let seen = notice();
        assert_eq!(seen.len(), 1, "{seen:?}");
        assert_eq!(seen[0]["text"], "“A script” pinned 1 session.");
        assert_eq!(seen[0]["undo"], json!(id), "the person can undo it too");
        assert_eq!(
            call(&mut host, "runAppAction", pin()).await,
            done,
            "a retry runs nothing"
        );
        assert!(notice().is_empty());

        let undo = |key: &str| json!({"run": id, "idempotencyKey": key});
        assert_eq!(call(&mut host, "undoAppAction", undo("k-2")).await["ok"], json!({}));
        assert!(!pinned(&mut host, "a").await);
        assert_eq!(notice().len(), 1);
        let again = call(&mut host, "undoAppAction", undo("k-3")).await;
        assert_eq!(again["error"]["code"], "invalid_request", "an undo works once: {again}");
        assert_eq!(again["error"]["param"], "run");
    });
}

#[test]
fn a_refused_action_says_why_and_changes_nothing() {
    on_a_still_clock(async {
        let mut host = service().await;
        joins(&mut host, Peer::Local).await;
        let mut notices = host.server.hub.subscribe();
        let one = json!({"session_id": "a"});
        for (at, (action, args, code)) in [
            ("nope", json!({}), "action_not_found"),
            // These need Nexus itself.
            (app_actions::mcp::ADD, json!({}), "action_not_found"),
            (app_actions::acp_setup::PROPOSE, json!({}), "action_not_found"),
            (app_actions::acp_setup::LIST_PROFILES, json!({}), "action_not_found"),
            (app_actions::UNDO, json!({"token": "u_1"}), "action_not_found"),
            ("session.delete", one, "confirmation_required"),
            ("session.pin", json!({"session_ids": ["a", "gone"]}), "invalid_request"),
            ("session.pin", json!({}), "invalid_request"),
            ("window.read", json!({}), "ui_unavailable"),
        ]
        .into_iter()
        .enumerate()
        {
            let mut asked = run(action, args, &format!("k-{at}"));
            asked["confirm"] = json!("a token that this host never gave");
            let refused = call(&mut host, "runAppAction", asked).await;
            assert_eq!(refused["error"]["code"], code, "{action}: {refused}");
        }
        let none = call(&mut host, "runAppAction", json!({"action": "session.list"})).await;
        assert_eq!(none["error"]["code"], "idempotency_key_required", "{none}");
        assert!(notices.try_recv().is_err(), "nothing changed");
        assert!(!pinned(&mut host, "a").await);
        assert!(call(&mut host, "getSession", json!({"session": "a"})).await["ok"].is_object());
    });
}

#[test]
fn the_list_has_what_a_client_may_run_and_the_tier_of_each() {
    on_a_still_clock(async {
        let mut host = service().await;
        joins(&mut host, Peer::Local).await;
        let listed = call(&mut host, "listAppActions", json!({})).await;
        let actions = listed["ok"]["actions"].as_array().expect("actions").clone();
        let find = |id: &str| actions.iter().find(|action| action["id"] == id);
        let archive = find("session.archive").expect("archive");
        assert_eq!(
            (&archive["title"], &archive["tier"]),
            (&json!("Archive session"), &json!("reversible"))
        );
        assert_eq!(archive["args"]["type"], "object");
        assert_eq!(find("session.list").expect("a read")["tier"], "read");
        assert_eq!(find("session.delete").expect("one that asks")["tier"], "confirm");
        for id in [app_actions::UNDO, app_actions::mcp::ADD, app_actions::acp_setup::HELP] {
            assert!(find(id).is_none(), "{id}");
        }
        let read = call(&mut host, "runAppAction", run("session.list", json!({}), "k-1")).await;
        assert_eq!(
            read["ok"]["result"]["sessions"].as_array().map(Vec::len),
            Some(2),
            "{read}"
        );
        assert!(read["ok"].get("run").is_none(), "a read has no undo");
    });
}

/// A client that Gateway relays, and any client of a server or a cloud machine: no feature, and no action runs.
#[test]
fn only_a_client_on_the_persons_own_computer_has_the_actions() {
    on_a_still_clock(async {
        for (local, peer) in [(true, Peer::Relayed), (false, Peer::Relayed), (false, Peer::Local)] {
            let mut host = match local {
                true => service().await,
                false => made(&["a", "b"], json!({})).await,
            };
            let features = joins(&mut host, peer).await;
            assert!(
                !features.as_array().expect("features").contains(&json!("actions")),
                "{features}"
            );
            let mut notices = host.server.hub.subscribe();
            for (name, args) in [
                ("listAppActions", json!({})),
                ("runAppAction", run("session.pin", json!({"session_ids": ["a"]}), "k-1")),
                ("undoAppAction", json!({"run": "u_1", "idempotencyKey": "k-2"})),
            ] {
                let refused = call(&mut host, name, args).await;
                assert_eq!(refused["error"]["code"], "unknown_call", "{name} {peer:?}: {refused}");
            }
            assert!(!pinned(&mut host, "a").await);
            assert!(notices.try_recv().is_err());
            if local {
                // The refusal took no key: the person's own client can use it.
                joins(&mut host, Peer::Local).await;
                let done = call(
                    &mut host,
                    "runAppAction",
                    run("session.pin", json!({"session_ids": ["a"]}), "k-1"),
                );
                assert!(done.await["ok"].is_object());
            }
        }
    });
}

#[test]
fn a_notice_never_shows_a_name_that_is_no_name() {
    for name in [
        json!(null),
        json!(""),
        json!("  "),
        json!("a\nb"),
        json!("x".repeat(65)),
        json!(7),
    ] {
        let hello = json!({"hello": {"client": {"name": name, "version": "1"}}});
        assert_eq!(super::actions::named(&hello), "Another app", "{name}");
    }
    assert_eq!(
        super::actions::named(&json!({"hello": {"client": {"name": " Raycast "}}})),
        "Raycast"
    );
}
