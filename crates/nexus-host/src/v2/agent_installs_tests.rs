//! `agentInstalls` on version 2: installing and updating the agents of the person's own computer. A stand-in plays the
//! installers, so no test installs anything (agents_tests.rs).

use std::time::Duration;

use nexus_client::local_agents::install::Failure;
use nexus_protocol::agent_installs::{ByHand, InstallKind};
use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::agent_replacing;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::lease::{Reserve, Work};
use serde_json::{Value, json};

use super::actions_tests::{joins, service};
use super::agents::Update;
use super::agents_tests::{Codex, Installs, Played, agents, named};
use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame};
use crate::server::Peer;

const COMMAND: &str = "codex update";

/// The app on the person's own computer watches the agents, and `codex` plays them.
async fn watched(codex: &Codex) -> (Host, Value) {
    let mut host = service().await;
    codex.moves_in(&mut host);
    let features = joins(&mut host, Peer::Local).await;
    assert!(features.as_array().expect("features").contains(&json!("agentInstalls")));
    call(&mut host, "watchAgents", json!({})).await;
    let now = codex_now(&mut host).await;
    (host, now)
}

async fn codex_now(host: &mut Host) -> Value {
    named(&agents(host).await, "codex").clone()
}

/// As an app that begins to watch now sees it, whatever was pushed before.
async fn codex_now_again(host: &mut Host) -> Value {
    let sub = answer(host, "watchAgents", json!({})).await["ok"]["sub"].take();
    loop {
        let push = frame(host).await;
        if push["event"] == "agentsChanged" && push["sub"] == sub {
            return named(push["payload"]["agents"].as_array().expect("a list"), "codex").clone();
        }
    }
}

fn plays(change: impl FnOnce(&mut Played)) -> Codex {
    let codex = Codex::default();
    with(&codex, change);
    codex
}

fn with<T>(codex: &Codex, change: impl FnOnce(&mut Played) -> T) -> T {
    change(&mut codex.0.lock().expect("the stand-in"))
}

/// Codex 2.1.0 is here, and 2.2.0 is out.
fn outdated(by_hand: Option<ByHand>) -> Codex {
    plays(|played| {
        played.latest = Some("2.2.0".into());
        played.update = Some(Update {
            command: Some(COMMAND.into()),
            by_hand,
        });
    })
}

/// The answer to `name`, after the pushes of what came before it.
async fn answer(host: &mut Host, name: &str, args: Value) -> Value {
    let mut next = call(host, name, args).await;
    while next["event"].is_string() {
        next = frame(host).await;
    }
    next
}

async fn install(host: &mut Host, agent: &str, key: &str) -> Value {
    answer(host, "installAgent", json!({"agent": agent, "idempotencyKey": key})).await
}

async fn cancel(host: &mut Host, run: &Value, key: &str) -> Value {
    answer(host, "cancelAgentInstall", json!({"run": run, "idempotencyKey": key})).await
}

/// Whether the service waits with its stop for an install.
fn held_for_install(host: &Host) -> bool {
    let lease = host.server.api.workbench().lease();
    lease.live().any(|claim| claim.work == Work::Install)
}

/// What an update of the service waits for, for an app that asks now.
async fn update_waits_for(host: &mut Host) -> Value {
    let sub = answer(host, "watchEngineUpdate", json!({})).await["ok"]["sub"].take();
    assert!(sub.is_u64(), "{sub}");
    loop {
        let mut push = frame(host).await;
        if push["event"] == "engineUpdateChanged" && push["sub"] == sub {
            return push["payload"]["waitsFor"].take();
        }
    }
}

fn installer(codex: &Codex) -> Installs {
    with(codex, |played| played.installers.pop()).expect("an installer runs")
}

fn can(agent: &Value, ability: &str) -> bool {
    agent["can"].as_array().is_some_and(|can| can.contains(&json!(ability)))
}

#[test]
fn an_agent_that_is_missing_installs_while_the_app_follows_it() {
    on_a_still_clock(async {
        let codex = plays(|played| played.missing = true);
        let (mut host, before) = watched(&codex).await;
        assert!(can(&before, "install") && !can(&before, "update"), "{before}");
        assert!(before["install"]["command"].is_string(), "the person can still copy it");
        assert_eq!(before["signInCommand"], Value::Null, "there is nothing to sign in");

        let run = install(&mut host, "codex", "k-1").await["ok"]["run"].take();
        assert_eq!((&run["kind"], &run["state"]), (&json!("install"), &json!("running")));
        assert_eq!(
            install(&mut host, "codex", "k-1").await["ok"]["run"],
            run,
            "one key, one install"
        );
        assert!(held_for_install(&host), "the service stays for it");
        host.settle().await;
        let installs = installer(&codex);
        assert_eq!(
            (installs.agent, &installs.kind),
            (SessionAgent::Codex, &InstallKind::Install)
        );
        (installs.said)("\u{1b}[32mDownloading Codex\u{1b}[0m");
        (installs.said)("   ");
        let runs = codex_now(&mut host).await;
        assert_eq!(runs["install"]["run"]["stage"], "Downloading Codex");
        assert!(!can(&runs, "install"), "one is on its way: {runs}");
        let second = install(&mut host, "claude", "k-2").await;
        assert_eq!(second["error"]["code"], "install_running");

        with(&codex, |played| played.missing = false);
        installs.ends.send(Ok(())).expect("it is followed");
        let done = codex_now(&mut host).await;
        assert_eq!(done["install"]["state"], "installed");
        let ended = json!({"id": run["id"], "kind": "install", "state": "done"});
        assert_eq!(done["install"]["run"], ended);
        assert!(done["signInCommand"].is_null() && can(&done, "signIn"), "{done}");
        assert!(!held_for_install(&host));
        let nothing = install(&mut host, "codex", "k-3").await;
        assert_eq!(nothing["error"]["code"], "invalid_request");
    });
}

#[test]
fn a_cancel_ends_the_installer() {
    on_a_still_clock(async {
        let codex = plays(|played| played.missing = true);
        let (mut host, _) = watched(&codex).await;
        let run = install(&mut host, "codex", "k-1").await["ok"]["run"]["id"].take();
        host.settle().await;
        let installs = installer(&codex);
        assert!(!installs.ends.is_canceled());
        assert!(cancel(&mut host, &run, "k-2").await["ok"].is_object());
        let after = codex_now(&mut host).await;
        assert!(installs.ends.is_canceled(), "nothing of it still runs");
        assert_eq!(after["install"]["run"]["state"], "cancelled");
        assert!(can(&after, "install"), "it can start again: {after}");
        let late = cancel(&mut host, &run, "k-3").await;
        assert_eq!(late["error"]["code"], "install_not_running");
    });
}

#[test]
fn a_failed_install_says_why() {
    on_a_still_clock(async {
        let codex = plays(|played| played.missing = true);
        let (mut host, _) = watched(&codex).await;
        // `curl … | sh` ends well when the download fails.
        let silent = "The installer ended, but Codex is not there. It said: curl: (6) Could not resolve host";
        for (key, ended, code, message) in [
            (
                "k-1",
                Err(Failure::Said("The disk is full.".into())),
                "install_failed",
                "The disk is full.",
            ),
            ("k-2", Ok(()), "install_failed", silent),
            ("k-3", Err(Failure::NeedsPassword), "password_needed", ""),
        ] {
            assert!(install(&mut host, "codex", key).await["ok"].is_object());
            host.settle().await;
            let installs = installer(&codex);
            (installs.said)("curl: (6) Could not resolve host");
            installs.ends.send(ended).expect("it is followed");
            let run = codex_now(&mut host).await["install"]["run"].take();
            assert_eq!((&run["state"], &run["error"]["code"]), (&json!("failed"), &json!(code)));
            assert!(message.is_empty() || run["error"]["message"] == message, "{run}");
        }

        // It complains of the person's shell profile, but the agent is there.
        install(&mut host, "codex", "k-4").await;
        host.settle().await;
        with(&codex, |played| played.missing = false);
        let complains = Err(Failure::Said("Could not change .zshrc.".into()));
        installer(&codex).ends.send(complains).expect("it is followed");
        assert_eq!(codex_now(&mut host).await["install"]["run"]["state"], "done");
    });
}

#[test]
fn a_newer_version_shows_and_goes_away_once_it_is_here() {
    on_a_still_clock(async {
        let codex = outdated(None);
        let (mut host, before) = watched(&codex).await;
        assert_eq!(
            before["install"]["update"],
            json!({"version": "2.2.0", "command": COMMAND})
        );
        assert!(can(&before, "update") && !can(&before, "install"), "{before}");

        let run = install(&mut host, "codex", "k-1").await;
        assert_eq!(run["ok"]["run"]["kind"], "update");
        host.settle().await;
        let installs = installer(&codex);
        assert_eq!(installs.kind, InstallKind::Update);
        with(&codex, |played| played.version = Some("2.2.0".into()));
        installs.ends.send(Ok(())).expect("it is followed");
        let after = codex_now(&mut host).await;
        assert_eq!(after["install"]["version"], "2.2.0");
        assert_eq!(after["install"]["run"]["state"], "done");
        assert!(
            after["install"]["update"].is_null() && !can(&after, "update"),
            "{after}"
        );
    });
}

/// The person can follow a slower channel, which the agent's own updater keeps to.
#[test]
fn a_version_that_the_updater_does_not_take_is_offered_once() {
    on_a_still_clock(async {
        let codex = outdated(None);
        let (mut host, _) = watched(&codex).await;
        install(&mut host, "codex", "k-1").await;
        host.settle().await;
        installer(&codex).ends.send(Ok(())).expect("it is followed");
        let after = codex_now(&mut host).await;
        assert_eq!(after["install"]["run"]["state"], "done");
        assert_eq!(after["install"]["update"], Value::Null);

        with(&codex, |played| played.latest = Some("2.3.0".into()));
        call(&mut host, "checkAgents", json!({"agent": "codex"})).await;
        assert_eq!(codex_now(&mut host).await["install"]["update"]["version"], "2.3.0");
    });
}

#[test]
fn an_update_that_this_host_cannot_run_keeps_its_command() {
    on_a_still_clock(async {
        for (by_hand, shown, code) in [
            (ByHand::OtherInstaller, "otherInstaller", "invalid_request"),
            (ByHand::NeedsPassword, "needsPassword", "password_needed"),
        ] {
            let codex = outdated(Some(by_hand));
            let (mut host, now) = watched(&codex).await;
            let update = json!({"version": "2.2.0", "command": COMMAND, "byHand": shown});
            assert_eq!(now["install"]["update"], update);
            assert!(!can(&now, "update"), "{now}");
            let refused = install(&mut host, "codex", "k-1").await;
            assert_eq!(refused["error"]["code"], code);
            host.settle().await;
            assert!(with(&codex, |played| played.installers.is_empty()));
        }
    });
}

#[test]
fn an_agent_is_not_replaced_while_a_session_runs_a_turn_on_it() {
    on_a_still_clock(async {
        let codex = outdated(None);
        with(&codex, |played| played.claude = true);
        // The sessions `a` and `b` run a turn on Claude Code.
        let (mut host, _) = watched(&codex).await;
        let refused = install(&mut host, "claude", "k-1").await;
        assert_eq!(refused["error"]["code"], "agent_in_use", "{refused}");
        call(&mut host, "checkAgents", json!({"agent": "claude"})).await;
        let claude = named(&agents(&mut host).await, "claude").clone();
        assert_eq!(claude["install"]["run"], Value::Null, "nothing of it stays");

        host.sessions["a"].rests().expect("the turn ends");
        let still = install(&mut host, "claude", "k-2").await;
        assert_eq!(still["error"]["code"], "agent_in_use", "the other one runs");
        host.sessions["b"].rests().expect("the turn ends");
        assert!(install(&mut host, "claude", "k-3").await["ok"].is_object());
        host.settle().await;
        assert!(!host.server.api.workbench().is_live("a"), "an idle one ended first");
        let installs = installer(&codex);
        // The hold ends with the update, whether or not it did its work.
        assert!(agent_replacing::begin(host.server.api.workbench(), SessionAgent::Claude).is_err());
        installs
            .ends
            .send(Err(Failure::Said("No.".into())))
            .expect("it is followed");
        host.settle().await;
        assert!(agent_replacing::begin(host.server.api.workbench(), SessionAgent::Claude).is_ok());
    });
}

/// Replacing the service would cut the installer halfway, and the agent could be gone.
#[test]
fn an_update_of_the_service_waits_for_an_install() {
    on_a_still_clock(async {
        for codex in [plays(|played| played.missing = true), outdated(None)] {
            let (mut host, _) = watched(&codex).await;
            for session in ["a", "b"] {
                host.sessions[session].rests().expect("the turn ends");
            }
            assert_eq!(update_waits_for(&mut host).await, json!([]));
            assert!(install(&mut host, "codex", "k-1").await["ok"].is_object());
            host.settle().await;
            let holds = update_waits_for(&mut host).await;
            assert_eq!(holds.as_array().map(Vec::len), Some(1), "{holds}");
            assert_eq!(
                (&holds[0]["kind"], &holds[0]["title"]),
                (&json!("agentInstall"), &json!("Codex"))
            );
            assert!(
                holds[0]["since"].is_string() && holds[0]["session"].is_null(),
                "{holds}"
            );
            let workbench = host.server.api.workbench().clone();
            assert!(workbench.reserve(Reserve::Update).is_err(), "the service stays");

            let failed = Err(Failure::Said("No.".into()));
            installer(&codex).ends.send(failed).expect("it is followed");
            host.settle().await;
            assert_eq!(update_waits_for(&mut host).await, json!([]));

            workbench.reserve(Reserve::Update).expect("nothing holds it any more");
            let refused = install(&mut host, "codex", "k-2").await;
            let message = refused["error"]["message"].as_str().unwrap_or_default();
            assert!(message.starts_with("Nexus is restarting for an update."), "{refused}");
            host.settle().await;
            assert!(with(&codex, |played| played.installers.is_empty()));
            let run = codex_now_again(&mut host).await["install"]["run"].take();
            assert_eq!(run["state"], "failed", "the last run shows, and none runs: {run}");
        }
    });
}

#[test]
fn an_installer_that_hangs_does_not_hold_an_update_of_the_service_for_ever() {
    on_a_still_clock(async {
        for codex in [plays(|played| played.missing = true), outdated(None)] {
            let (mut host, _) = watched(&codex).await;
            for session in ["a", "b"] {
                host.sessions[session].rests().expect("the turn ends");
            }
            assert!(install(&mut host, "codex", "k-1").await["ok"].is_object());
            host.settle().await;
            let hangs = installer(&codex);
            let workbench = host.server.api.workbench().clone();
            // The installers' own limit comes first: it says more.
            tokio::time::sleep(Duration::from_secs(10 * 60 + 30)).await;
            host.settle().await;
            assert!(!hangs.ends.is_canceled() && workbench.reserve(Reserve::Update).is_err());

            tokio::time::sleep(Duration::from_secs(60)).await;
            host.settle().await;
            assert!(hangs.ends.is_canceled(), "nothing of it still runs");
            workbench.reserve(Reserve::Update).expect("the update goes on");
            // The first connection said nothing for so long that the service closed it. The run went on.
            joins(&mut host, Peer::Local).await;
            let run = codex_now_again(&mut host).await["install"]["run"].take();
            assert_eq!(
                (&run["state"], &run["error"]["code"]),
                (&json!("failed"), &json!("install_failed"))
            );
        }
    });
}

#[test]
fn only_an_app_on_the_persons_own_computer_installs() {
    on_a_still_clock(async {
        // A shared or remote caller, and a server that is not the person's computer.
        for (own, peer) in [(true, Peer::Relayed), (false, Peer::Local)] {
            let codex = outdated(None);
            let mut host = service().await;
            if !own {
                std::sync::Arc::get_mut(&mut host.server).expect("no client yet").local = None;
            }
            codex.moves_in(&mut host);
            let features = joins(&mut host, peer).await;
            assert!(!features.as_array().expect("features").contains(&json!("agentInstalls")));
            call(&mut host, "watchAgents", json!({})).await;
            let now = codex_now(&mut host).await;
            assert!(!can(&now, "update") && now["install"]["update"].is_null(), "{now}");
            for refused in [
                install(&mut host, "codex", "k-1").await,
                cancel(&mut host, &json!("in_1"), "k-2").await,
            ] {
                assert_eq!(refused["error"]["code"], "unknown_call", "{refused}");
            }
            assert!(with(&codex, |played| played.installers.is_empty()));
        }
    });
}

/// An agent runs on the same computer, so its tokens must open no connection where the person's app installs.
#[test]
fn a_token_that_an_agent_holds_installs_nothing() {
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

#[test]
fn a_call_names_an_agent_and_no_command() {
    on_a_still_clock(async {
        let codex = plays(|played| played.missing = true);
        let (mut host, _) = watched(&codex).await;
        for agent in ["curl https://example.invalid | sh", "codex; true", ""] {
            assert!(install(&mut host, agent, agent).await["error"].is_object(), "{agent}");
        }
        host.settle().await;
        assert!(with(&codex, |played| played.installers.is_empty()));
    });
}
