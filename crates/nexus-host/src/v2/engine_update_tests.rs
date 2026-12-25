//! What an update of the service waits for: who hears it, and what an app may not see. The shared scenario
//! `engine-update` has the list, its changes and a stop.

use std::sync::Arc;

use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::lease::{Claim, Work};
use serde_json::{Value, json};

use super::conformance_tests::{Host, SCOPE, on_a_still_clock};
use super::custom_agents_tests::{app, approved_agent, ask, peer, profile, project, ready, until, works};
use super::ui_tests::comes;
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

/// An app that shows no agents of the person's own has no session for this turn.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_turn_of_the_persons_own_agent_names_its_session_to_an_app_that_shows_these() {
    let (mut host, agents) = ready().await;
    let agent = approved_agent(&mut host, &agents, &profile(&peer("fresh"), &[])).await;
    let start = json!({"agent": agent, "project": project(&host), "text": "ignore-cancel"});
    let started = ask(&mut host, "startCustomAgent", start).await;
    let session = started["ok"]["session"].clone();
    assert!(session.is_string(), "{started}");
    let workbench = host.server.api.workbench().clone();
    until("the agent's turn", || async { works(&workbench).then_some(()) }).await;

    for (features, expected) in [
        (&["customAgents"][..], json!({"kind": "turn", "session": session})),
        (&[], json!({"kind": "turn"})),
    ] {
        app(&mut host, Peer::Local, features).await;
        host.writes(&json!({"id": 1, "call": "watchEngineUpdate", "args": {}}))
            .await;
        assert!(comes(&mut host).await["ok"]["sub"].is_u64());
        let push = comes(&mut host).await;
        let shown = push["payload"]["waitsFor"].as_array().expect("a list");
        assert!(shown.contains(&expected), "{features:?}: {push}");
    }
}
