//! What an update of the service waits for: who hears it, and what an app may not see. The shared scenario
//! `engine-update` has the list, its changes and a stop. `custom_agents_tests.rs` has the turns of the person's own
//! agents.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
use base64::{Engine, engine::general_purpose::STANDARD};
use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::lease::{Claim, Work};
#[cfg(unix)]
use nexus_workbench::process::Shell;
#[cfg(unix)]
use nexus_workbench::shell_pty::{Limits, Shells};
use serde_json::{Value, json};

use super::conformance_tests::{Host, SCOPE, on_a_still_clock};
use super::terminals_tests::until;
use super::watch_tests::{call, frame, made};
use crate::server::Peer;

/// The app's own service, with session `a` at work.
async fn service() -> Host {
    let mut host = made(&["a"], json!({})).await;
    host.signs_out();
    let own = host.server.local.as_ref().expect("the service");
    own.sign_in("https://gateway.invalid", "t", SCOPE);
    host
}

/// An app at `peer` says hello. Answers the features.
async fn joins(host: &mut Host, peer: Peer) -> Vec<Value> {
    host.peer = peer;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = frame(host).await;
    hello["hello"]["features"].as_array().expect("features").clone()
}

/// What holds an update, for an app that opens its watch now.
async fn holds(host: &mut Host) -> Vec<Value> {
    let opened = call(host, "watchEngineUpdate", json!({})).await;
    assert!(opened["ok"]["sub"].is_u64(), "{opened}");
    let push = frame(host).await;
    assert_eq!(push["event"], "engineUpdateChanged", "{push}");
    push["payload"]["waitsFor"].as_array().expect("a list").clone()
}

/// That app replaces the service. No other one can.
#[test]
fn only_an_app_on_the_services_own_computer_hears_what_an_update_waits_for() {
    on_a_still_clock(async {
        let offers = json!("engineUpdate");
        let mut host = service().await;
        assert!(joins(&mut host, Peer::Local).await.contains(&offers));
        assert_eq!(holds(&mut host).await.len(), 1);

        for (own, peer) in [(true, Peer::Relayed), (false, Peer::Relayed), (false, Peer::Local)] {
            let mut host = service().await;
            if !own {
                Arc::get_mut(&mut host.server).expect("no client yet").local = None;
            }
            assert!(!joins(&mut host, peer).await.contains(&offers), "{own} {peer:?}");
            let refused = call(&mut host, "watchEngineUpdate", json!({})).await;
            assert_eq!(refused["error"]["code"], "unknown_call", "{own} {peer:?}: {refused}");
        }
    });
}

#[test]
fn a_token_that_an_agent_holds_hears_nothing() {
    on_a_still_clock(async {
        let mut host = service().await;
        for token in host.sessions["a"].holds_tokens() {
            host.peer = Peer::Local;
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": token}})).await;
            let refused = frame(&mut host).await;
            assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        }
    });
}

/// The person learns that something of theirs holds the update, and not what: it belongs to another organization.
#[test]
fn work_of_another_organization_shows_its_kind_only() {
    on_a_still_clock(async {
        let mut host = service().await;
        host.server.api.workbench().add_lease_claims(Box::new(|| {
            let mut command = Claim::new("a", Work::Command);
            command.title = "./secret-plan.sh".into();
            command.task = Some("b1".into());
            command.terminal = Some("tc_1".into());
            vec![command]
        }));
        joins(&mut host, Peer::Local).await;
        let shown = holds(&mut host).await;
        let command = json!({"kind": "command", "session": "a", "title": "./secret-plan.sh", "task": "b1",
            "terminal": "tc_1"});
        assert!(shown.contains(&command), "{shown:?}");

        host.server.api.workbench().set_scope("gw|org_2");
        joins(&mut host, Peer::Local).await;
        let mut shown = holds(&mut host).await;
        for hold in &mut shown {
            // When it started says nothing about it.
            hold.as_object_mut().expect("a hold").remove("since");
        }
        assert_eq!(shown, [json!({"kind": "turn"}), json!({"kind": "command"})]);
    });
}

/// An app shows what the update waits for until it hears that nothing holds it. Here the last work ends without a
/// change of any session, as a program in a terminal does. The clock runs, as in the service.
#[tokio::test]
async fn an_app_hears_that_the_last_work_ended() {
    let mut host = service().await;
    let runs = Arc::new(AtomicBool::new(true));
    let command = runs.clone();
    let claims = move || match command.load(Ordering::Relaxed) {
        true => vec![Claim::new("a", Work::Shell)],
        false => Vec::new(),
    };
    host.server.api.workbench().add_lease_claims(Box::new(claims));
    host.peer = Peer::Local;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    host.send(json!({"id": 1, "call": "watchEngineUpdate", "args": {}}))
        .await;
    let (turn, program) = (
        json!({"kind": "turn", "session": "a"}),
        json!({"kind": "terminal", "session": "a"}),
    );
    let waits_for = |all: Value| move |frame: &Value| frame["payload"]["waitsFor"] == all;
    until(&mut host, waits_for(json!([turn, program]))).await;

    host.sessions["a"].rests().expect("stored");
    until(&mut host, waits_for(json!([program]))).await;
    runs.store(false, Ordering::Relaxed);
    until(&mut host, waits_for(json!([]))).await;
}

/// A push where the update waits for a program in these terminals, and for no other.
#[cfg(unix)]
fn waits_in(frame: &Value, terminals: &[&Value]) -> bool {
    let Some(holds) = frame["payload"]["waitsFor"].as_array() else {
        return false;
    };
    let programs = holds.iter().filter(|hold| hold["kind"] == "terminal");
    let mut found: Vec<&Value> = programs.map(|hold| &hold["terminal"]).collect();
    let mut expected = terminals.to_vec();
    found.sort_by_key(|id| id.to_string());
    expected.sort_by_key(|id| id.to_string());
    found == expected
}

/// Real shells: how a computer knows that one runs something differs per system. The shell here is `sh`, so not Windows.
#[cfg(unix)]
#[tokio::test]
async fn an_update_waits_for_a_program_in_a_terminal_and_not_for_its_shell() {
    let mut host = service().await;
    let path = Arc::new(|| std::env::var("PATH").unwrap_or_default());
    let shells = Shells::new(Shell::sh(), path, Limits::default());
    let workbench = host.server.api.workbench().clone();
    shells.claim_in(&workbench);
    workbench.start_commands();
    Arc::get_mut(&mut host.server).expect("no client yet").shells = Some(shells);
    host.peer = Peer::Local;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    until(&mut host, |frame| frame["hello"].is_object()).await;

    let args = json!({"session": "a", "cols": 80, "rows": 24, "idempotencyKey": "k-1"});
    host.send(json!({"id": 1, "call": "openTerminal", "args": args})).await;
    let opened = until(&mut host, |frame| frame["id"] == 1).await;
    let mine = opened["ok"]["terminal"]["id"].clone();
    let shared = workbench
        .terminal("a", "open", json!({"request_id": "one"}), true)
        .await;
    let shared = shared.expect("a shared shell")["id"].clone();
    host.send(json!({"id": 2, "call": "watchEngineUpdate", "args": {}}))
        .await;
    until(&mut host, |frame| waits_in(frame, &[])).await;

    let mut types = 2;
    for (keys, waits) in [("sleep 300\n", vec![&mine]), ("\u{3}", vec![])] {
        types += 1;
        let args = json!({"session": "a", "terminal": mine, "data": STANDARD.encode(keys),
            "idempotencyKey": format!("k-{types}")});
        host.send(json!({"id": types, "call": "writeTerminal", "args": args}))
            .await;
        until(&mut host, |frame| waits_in(frame, &waits)).await;
    }
    for (keys, waits) in [("sleep 300\n", vec![&shared]), ("\u{3}", vec![])] {
        let args = json!({"id": shared, "data": keys});
        workbench.terminal("a", "input", args, true).await.expect("typed");
        until(&mut host, |frame| waits_in(frame, &waits)).await;
    }
    host.server.shells.as_ref().expect("shells").close_all();
    let stop = json!({"id": shared});
    workbench.terminal("a", "stop", stop, true).await.expect("stopped");
}
