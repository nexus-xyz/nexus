//! `agentAccounts` on version 2: signing in, out and picking an account. A stand-in plays Codex and its login, so no
//! test signs in anywhere (agents_tests.rs).

use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::agent_login::{Command, Event, Exit, Mode};
use nexus_workbench::event::SessionAgent;
use nexus_workbench::plans::ResetOutcome;
use serde_json::{Value, json};

use super::actions_tests::{joins, service};
use super::agents_tests::{Codex, Kept, agents, named, plan};
use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, made};
use crate::server::Peer;

/// A host whose app watches the agents, and Codex as it is then.
async fn watched(codex: &Codex) -> (Host, Value) {
    let mut host = made(&[], json!({})).await;
    codex.0.lock().expect("the stand-in").folder = Some(host.folder().join("own"));
    codex.moves_in(&mut host);
    let features = joins(&mut host, Peer::Local).await;
    assert!(features.as_array().expect("features").contains(&json!("agentAccounts")));
    call(&mut host, "watchAgents", json!({})).await;
    let now = codex_now(&mut host).await;
    (host, now)
}

async fn codex_now(host: &mut Host) -> Value {
    named(&agents(host).await, "codex").clone()
}

fn with_settings() -> (Codex, Arc<Kept>) {
    let (codex, kept) = (Codex::default(), Arc::new(Kept::default()));
    codex.0.lock().expect("the stand-in").settings = Some(kept.clone());
    (codex, kept)
}

fn sign_in(key: &str, more: Value) -> Value {
    let mut args = json!({"agent": "codex", "idempotencyKey": key});
    let more = more.as_object().expect("fields").clone();
    args.as_object_mut().expect("fields").extend(more);
    args
}

fn step(sign_in: &Value, step: Value, key: &str) -> Value {
    json!({"signIn": sign_in, "step": step, "idempotencyKey": key})
}

fn change(change: Value, key: &str) -> Value {
    json!({"agent": "codex", "change": change, "idempotencyKey": key})
}

/// The answer to `changeAgent`, after the pushes of what came before it.
async fn changed(host: &mut Host, args: Value) -> Value {
    let mut next = call(host, "changeAgent", args).await;
    while next["event"].is_string() {
        next = frame(host).await;
    }
    next
}

fn login_says(codex: &Codex, event: Event) {
    let played = codex.0.lock().expect("the stand-in");
    let login = played.logins.last().expect("a login");
    login.says.unbounded_send(event).expect("it is followed");
}

/// The folder of the account that the last login is for.
fn added(codex: &Codex) -> (String, std::path::PathBuf) {
    let played = codex.0.lock().expect("the stand-in");
    let login = &played.logins.last().expect("a login").login;
    let account = login.account.clone().expect("an account of its own");
    (account, login.dir.clone().expect("its folder"))
}

#[test]
fn a_person_signs_in_on_a_server_with_no_browser() {
    on_a_still_clock(async {
        let codex = Codex::default();
        let mut out = plan(None, "", &[]);
        (out.email, out.plan, out.signed_in) = (None, None, false);
        codex.says(vec![out]);
        let (mut host, before) = watched(&codex).await;
        assert_eq!(
            before["can"],
            json!(["signIn", "signOut", "deviceCode", "useReset"]),
            "this host may not change the person's settings"
        );

        // Its browser page would call back to the server, so it gets the device code.
        let answer = call(&mut host, "signInAgent", sign_in("k-1", json!({"mode": "browser"}))).await;
        let id = answer["ok"]["signIn"].clone();
        assert!(id.is_string(), "{answer}");
        host.settle().await;
        assert_eq!(
            codex.0.lock().expect("the stand-in").logins[0].login.mode,
            Mode::DeviceCode
        );
        assert!(host.server.hub.agents.signs_in(), "the service stays for it");
        login_says(&codex, Event::Started(Mode::DeviceCode));
        login_says(&codex, Event::Link("https://auth.openai.com/codex/device".into()));
        login_says(
            &codex,
            Event::Code {
                code: "ABCD-12345".into(),
                expires_at: Instant::now() + Duration::from_secs(900),
            },
        );
        let waits = codex_now(&mut host).await["signIn"].take();
        assert_eq!(
            (&waits["id"], &waits["state"], &waits["mode"]),
            (&id, &json!("waiting"), &json!("deviceCode"))
        );
        assert_eq!(
            (&waits["link"], &waits["code"]),
            (&json!("https://auth.openai.com/codex/device"), &json!("ABCD-12345"))
        );
        assert!(waits["codeEndsAt"].is_string() && waits["opened"].is_null(), "{waits}");

        // One at a time. The same key is the same sign-in.
        let second = call(&mut host, "signInAgent", sign_in("k-2", json!({}))).await;
        assert_eq!(second["error"]["code"], "sign_in_running");
        let again = call(&mut host, "signInAgent", sign_in("k-1", json!({"mode": "browser"}))).await;
        assert_eq!(again["ok"]["signIn"], id);
        let out = call(
            &mut host,
            "changeAgent",
            change(json!({"kind": "signOut", "account": ""}), "k-3"),
        )
        .await;
        assert_eq!(out["error"]["code"], "sign_in_running");

        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        login_says(&codex, Event::Exited(Exit::Status(Some(0))));
        let done = codex_now(&mut host).await;
        assert_eq!(done["signIn"]["state"], "done", "{done}");
        assert_eq!(done["signIn"]["link"], Value::Null, "a link that is used up is no use");
        assert_eq!(done["accounts"][0]["email"], "ana@example.com");
        assert!(!host.server.hub.agents.signs_in());
        let late = call(
            &mut host,
            "continueAgentSignIn",
            step(&id, json!({"kind": "cancel"}), "k-4"),
        )
        .await;
        assert_eq!(late["error"]["code"], "sign_in_not_open");
    });
}

#[test]
fn a_new_account_shows_once_it_is_signed_in_and_leaves_nothing_when_it_is_not() {
    on_a_still_clock(async {
        let (codex, _) = with_settings();
        let own = plan(None, "ana@example.com", &[4.0]);
        codex.says(vec![own.clone()]);
        let (mut host, before) = watched(&codex).await;
        assert!(before["can"].as_array().expect("can").contains(&json!("addAccount")));
        let list = |host: &Host| host.server.api.workbench().accounts(SessionAgent::Codex);

        // Cancelled.
        let answer = call(&mut host, "signInAgent", sign_in("k-1", json!({"new": true}))).await;
        host.settle().await;
        let (first, folder) = added(&codex);
        assert!(folder.is_dir());
        let mut empty = plan(Some(&first), "", &[]);
        (empty.email, empty.signed_in) = (None, false);
        codex.says(vec![own.clone(), empty]);
        call(&mut host, "checkAgents", json!({"agent": "codex"})).await;
        let during = codex_now(&mut host).await;
        assert_eq!(during["accounts"].as_array().map(Vec::len), Some(1), "{during}");
        assert_eq!(during["signIn"]["account"], Value::Null);
        let cancel = step(&answer["ok"]["signIn"], json!({"kind": "cancel"}), "k-2");
        assert_eq!(call(&mut host, "continueAgentSignIn", cancel).await["ok"], json!({}));
        let after = codex_now(&mut host).await;
        assert_eq!(after["signIn"]["state"], "cancelled");
        assert_eq!(after["accounts"].as_array().map(Vec::len), Some(1), "{after}");
        assert!(!folder.exists() && list(&host).is_empty());

        // The account that is there already.
        call(&mut host, "signInAgent", sign_in("k-3", json!({"new": true}))).await;
        host.settle().await;
        let (copy, folder) = added(&codex);
        codex.says(vec![own.clone(), plan(Some(&copy), "ANA@example.com", &[4.0])]);
        login_says(&codex, Event::Exited(Exit::Status(Some(0))));
        let after = codex_now(&mut host).await;
        assert_eq!(
            (&after["signIn"]["state"], &after["signIn"]["account"]),
            (&json!("duplicate"), &json!(""))
        );
        assert_eq!(after["accounts"].as_array().map(Vec::len), Some(1), "{after}");
        assert!(!folder.exists());

        // Another one. A read finds it before the login ends.
        codex.says(vec![own.clone()]);
        call(&mut host, "signInAgent", sign_in("k-4", json!({"new": true}))).await;
        host.settle().await;
        let (new, folder) = added(&codex);
        codex.says(vec![own, plan(Some(&new), "ben@example.com", &[1.0])]);
        host.advance(3_100).await;
        let after = codex_now(&mut host).await;
        assert_eq!(
            (&after["signIn"]["state"], &after["signIn"]["account"]),
            (&json!("done"), &json!(new))
        );
        assert_eq!(after["accounts"][1]["email"], "ben@example.com");
        assert_eq!(
            after["accounts"][0]["starts"], true,
            "the person did not pick the new one"
        );
        assert!(folder.is_dir());
    });
}

/// Nothing may stay of it: a sign-in that never ends would keep the service up and refuse every later one.
#[test]
fn a_sign_in_that_cannot_start_leaves_nothing() {
    on_a_still_clock(async {
        let (codex, _) = with_settings();
        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        let (mut host, _) = watched(&codex).await;
        let workbench = host.server.api.workbench().clone();
        let own = host.folder().join("own");

        // The account goes away just after the host found it.
        let ben = workbench.add_account(SessionAgent::Codex, &own).expect("an account");
        let folder = workbench.account_dir(SessionAgent::Codex, &ben).expect("its folder");
        codex.0.lock().expect("the stand-in").loses = Some(folder);
        let lost = call(&mut host, "signInAgent", sign_in("k-1", json!({"account": ben}))).await;
        assert_eq!(lost["error"]["code"], "server_error", "{lost}");
        assert!(!host.server.hub.agents.signs_in());

        // So another one starts. One that adds an account takes its folder with it.
        let next = call(&mut host, "signInAgent", sign_in("k-2", json!({"new": true}))).await;
        assert!(next["ok"]["signIn"].is_string(), "{next}");
        host.settle().await;
        let (_, folder) = added(&codex);
        assert!(folder.is_dir());
        let agents = host.server.hub.agents.clone();
        agents.gives_up(&host.server, SessionAgent::Codex).await;
        assert!(!agents.signs_in() && !folder.exists());
    });
}

#[test]
fn a_login_that_fails_says_why() {
    on_a_still_clock(async {
        let codex = Codex::default();
        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        let (mut host, _) = watched(&codex).await;
        for (key, exit, line, state, message) in [
            (
                "k-1",
                Exit::Status(Some(1)),
                "The port is in use.",
                "failed",
                json!("The port is in use."),
            ),
            ("k-2", Exit::Status(Some(1)), "access_denied", "cancelled", Value::Null),
            ("k-3", Exit::TimedOut, "", "timedOut", Value::Null),
            (
                "k-4",
                Exit::NotStarted("Codex is gone.".into()),
                "",
                "failed",
                json!("Codex is gone."),
            ),
        ] {
            call(&mut host, "signInAgent", sign_in(key, json!({}))).await;
            host.settle().await;
            if !line.is_empty() {
                login_says(&codex, Event::Line(line.into()));
            }
            login_says(&codex, Event::Exited(exit));
            let ended = codex_now(&mut host).await["signIn"].take();
            assert_eq!(
                (&ended["state"], &ended["message"]),
                (&json!(state), &message),
                "{ended}"
            );
        }
    });
}

#[test]
fn a_step_that_the_sign_in_does_not_take_is_refused() {
    on_a_still_clock(async {
        let codex = Codex::default();
        codex.0.lock().expect("the stand-in").browser = true;
        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        let (mut host, _) = watched(&codex).await;
        let answer = call(&mut host, "signInAgent", sign_in("k-1", json!({}))).await;
        let id = answer["ok"]["signIn"].clone();
        host.settle().await;
        login_says(&codex, Event::Started(Mode::Browser));
        let opens = codex_now(&mut host).await["signIn"].take();
        assert_eq!((&opens["mode"], &opens["opened"]), (&json!("browser"), &json!(true)));

        // Codex shows no code to paste.
        let code = step(&id, json!({"kind": "code", "code": "SECRET-CODE"}), "k-2");
        let refused = call(&mut host, "continueAgentSignIn", code).await;
        assert_eq!(
            (&refused["error"]["code"], &refused["error"]["param"]),
            (&json!("invalid_request"), &json!("step"))
        );
        assert!(!refused.to_string().contains("SECRET"));

        let device = step(&id, json!({"kind": "deviceCode"}), "k-3");
        assert_eq!(call(&mut host, "continueAgentSignIn", device).await["ok"], json!({}));
        let told = codex.0.lock().expect("the stand-in").logins[0].told.try_recv();
        assert!(matches!(told, Ok(Command::DeviceCode)), "{told:?}");
        assert_eq!(codex_now(&mut host).await["signIn"]["mode"], "deviceCode");
    });
}

#[test]
fn the_person_picks_where_sessions_start_and_signs_out() {
    on_a_still_clock(async {
        let (codex, kept) = with_settings();
        let (mut host, _) = {
            codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
            watched(&codex).await
        };
        call(&mut host, "signInAgent", sign_in("k-0", json!({"new": true}))).await;
        host.settle().await;
        let (ben, _) = added(&codex);
        codex.says(vec![
            plan(None, "ana@example.com", &[4.0]),
            plan(Some(&ben), "ben@example.com", &[1.0]),
        ]);
        login_says(&codex, Event::Exited(Exit::Status(Some(0))));
        let mut now = codex_now(&mut host).await;

        for (args, key) in [
            (json!({"kind": "startOn", "account": ben}), "k-1"),
            (json!({"kind": "switchAccounts", "on": true}), "k-2"),
            (json!({"kind": "skipAccount", "account": "", "skip": true}), "k-3"),
        ] {
            let done = call(&mut host, "changeAgent", change(args, key)).await;
            assert_eq!(done["ok"], json!({}), "the answer comes before the push: {done}");
            now = codex_now(&mut host).await;
        }
        assert_eq!(now["switchesAccounts"], true);
        assert_eq!(
            (&now["accounts"][0]["skipped"], &now["accounts"][1]["starts"]),
            (&json!(true), &json!(true)),
            "{now}"
        );
        {
            let settings = kept.0.lock().expect("settings");
            assert_eq!(settings.codex_account.as_ref(), Some(&ben));
            assert_eq!(settings.rotate_codex_accounts, Some(true));
            assert_eq!(settings.claude_account, None, "the other agent's stay");
        }

        let unknown = json!({"kind": "startOn", "account": "a_none"});
        let refused = call(&mut host, "changeAgent", change(unknown, "k-4")).await;
        assert_eq!(refused["error"]["param"], "account", "{refused}");

        // Its sessions start on the account that is left.
        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        let out = json!({"kind": "signOut", "account": ben});
        assert_eq!(
            call(&mut host, "changeAgent", change(out, "k-5")).await["ok"],
            json!({})
        );
        assert_eq!(codex.0.lock().expect("the stand-in").signed_out, [Some(ben)]);
        let now = codex_now(&mut host).await;
        assert_eq!(now["accounts"].as_array().map(Vec::len), Some(1), "{now}");
        assert_eq!(now["accounts"][0]["starts"], true);
        assert_eq!(kept.0.lock().expect("settings").codex_account, None);
    });
}

#[test]
fn a_retry_uses_no_second_reset() {
    on_a_still_clock(async {
        let codex = Codex::default();
        codex.says(vec![plan(None, "ana@example.com", &[100.0])]);
        let (mut host, _) = watched(&codex).await;
        let resets = || codex.0.lock().expect("the stand-in").resets.clone();
        let next = |answer| codex.0.lock().expect("the stand-in").reset = Some(answer);
        let args = |key| change(json!({"kind": "useReset", "account": ""}), key);

        next(Err("The connection was lost.".into()));
        let lost = changed(&mut host, args("k-1")).await;
        assert_eq!(lost["error"]["code"], "server_error");
        assert_eq!(changed(&mut host, args("k-1")).await["ok"], json!({}));
        assert_eq!(resets().len(), 2);
        assert_eq!(resets()[0], resets()[1], "Codex counts both as one");
        changed(&mut host, args("k-1")).await;
        assert_eq!(resets().len(), 2, "the first answer again");

        next(Ok(ResetOutcome::NoneLeft));
        let none = changed(&mut host, args("k-2")).await;
        assert_eq!(none["error"]["code"], "no_reset_left");
        assert_ne!(resets()[2], resets()[0]);
    });
}

/// The plans on a person's computer are changed at that computer. Gateway gets no say there.
#[test]
fn an_app_through_gateway_changes_no_account_on_a_persons_computer() {
    on_a_still_clock(async {
        let mut host = service().await;
        let codex = Codex::default();
        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        codex.moves_in(&mut host);
        let features = joins(&mut host, Peer::Relayed).await;
        assert!(
            !features.as_array().expect("features").contains(&json!("agentAccounts")),
            "{features}"
        );
        call(&mut host, "watchAgents", json!({})).await;
        assert_eq!(codex_now(&mut host).await["can"], Value::Null);
        for (name, args) in [
            ("signInAgent", sign_in("k-1", json!({}))),
            (
                "continueAgentSignIn",
                step(&json!("si_1"), json!({"kind": "cancel"}), "k-2"),
            ),
            ("changeAgent", change(json!({"kind": "signOut", "account": ""}), "k-3")),
        ] {
            let refused = call(&mut host, name, args).await;
            assert_eq!(refused["error"]["code"], "unknown_call", "{name}: {refused}");
        }
        let played = codex.0.lock().expect("the stand-in");
        assert!(played.logins.is_empty() && played.signed_out.is_empty());
    });
}

/// `moveSession` and the call that moves a session say the same of each agent. An app through Gateway changes no
/// account, but it configures sessions.
#[test]
fn an_agent_can_move_a_session_when_the_call_that_moves_one_takes_it() {
    on_a_still_clock(async {
        let mut host = service().await;
        let sessions = ["claude", "codex"].map(|agent| {
            json!({"events": [], "row": {"id": agent, "title": agent, "parent": null, "agent": agent,
                "createdAt": "2026-12-21T06:30:00Z", "updatedAt": "2026-12-21T06:59:00Z",
                "details": {"provider": format!("subscription:{agent}")}}})
        });
        let setup = serde_json::from_value(json!({"sessions": sessions})).expect("a setup");
        host.setup(&setup).await;
        let codex = Codex::default();
        codex.0.lock().expect("the stand-in").claude = true;
        codex.says(vec![plan(None, "ana@example.com", &[4.0])]);
        codex.moves_in(&mut host);
        joins(&mut host, Peer::Relayed).await;
        call(&mut host, "watchAgents", json!({})).await;
        let agents = agents(&mut host).await;

        for (agent, moves) in [("claude", true), ("codex", false)] {
            let can = named(&agents, agent)["can"].as_array().cloned().unwrap_or_default();
            assert_eq!(can.contains(&json!("moveSession")), moves, "{agent}: {can:?}");
            let args = json!({"session": agent, "account": "", "idempotencyKey": format!("k-{agent}")});
            let mut answer = call(&mut host, "configureSession", args).await;
            while answer["event"].is_string() {
                answer = frame(&mut host).await;
            }
            assert_eq!(answer["ok"].is_object(), moves, "{agent}: {answer}");
        }
    });
}
