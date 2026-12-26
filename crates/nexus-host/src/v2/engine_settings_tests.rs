//! The engine's settings on version 2: who may read and change them, and what a change does. The shared scenario
//! `engine-settings` has the values and the refusals.

use std::path::Path;
use std::sync::Arc;

use nexus_desktop_core::policy::Policy;
use nexus_protocol::conformance::AsyncTarget;
use nexus_workbench::session_choice::Preference;
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, made};
use crate::server::Peer;

/// The app's own service on the person's computer, and one client at `peer`. Answers the features of its hello.
async fn joins(host: &mut Host, peer: Peer) -> Vec<Value> {
    host.peer = peer;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = frame(host).await;
    hello["hello"]["features"].as_array().expect("features").clone()
}

async fn service() -> Host {
    service_with(&[]).await
}

/// Signed in, so no call is refused for the sign-in.
pub(super) async fn service_with(sessions: &[&str]) -> Host {
    let mut host = made(sessions, json!({})).await;
    let server = Arc::get_mut(&mut host.server).expect("no client yet");
    server.local = server.tools_host.clone();
    server.provision = None;
    let own = server.local.as_ref().expect("the service");
    own.sign_in("https://gateway.invalid", "t", "gw|org_1");
    host
}

fn change(key: &str, mut change: Value) -> Value {
    change["idempotencyKey"] = key.into();
    change
}

fn saved(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).expect("the file")).expect("JSON")
}

#[test]
fn a_change_applies_at_once_and_keeps_what_another_app_saved() {
    on_a_still_clock(async {
        let mut host = service().await;
        let file = host.keeps_settings(Policy::default);
        assert!(joins(&mut host, Peer::Local).await.contains(&json!("engineSettings")));
        // Another app saves after this one read the settings. It knows a setting that this engine does not.
        let first = call(&mut host, "getEngineSettings", json!({})).await;
        assert_eq!(first["ok"]["subsessions"]["firstStart"], "ask", "{first}");
        let theirs = json!({"org": "org_1", "aNewerSetting": {"on": true}, "hooks": [{"event": "archived", "command": "theirs"}]});
        std::fs::write(&file.path, theirs.to_string()).expect("saved");

        let folder = host.folder().join("trees");
        let ours = json!({
            "subsessions": {"firstStart": "here", "commandWakes": 7},
            "worktrees": {"folder": folder, "branchPrefix": "me/"},
            "hooks": {"kind": "add", "event": "turnFinished", "command": "ours"},
        });
        let changed = call(&mut host, "updateEngineSettings", change("k-1", ours)).await;
        let commands: Vec<&Value> = changed["ok"]["hooks"]["hooks"]
            .as_array()
            .expect("hooks")
            .iter()
            .map(|hook| &hook["command"])
            .collect();
        assert_eq!(commands, ["theirs", "ours"]);
        let now = saved(&file.path);
        assert_eq!(now["org"], "org_1");
        assert_eq!(now["aNewerSetting"], json!({"on": true}));

        let workbench = host.server.api.workbench();
        let config = workbench.new_session_config();
        assert_eq!(config.subsessions_first_start, Preference::Here);
        assert_eq!(workbench.watch_notice_limit().cap(), Some(7));
        assert_eq!(config.worktrees, Some(folder));
        assert_eq!(config.branch_prefix, "me/");
    });
}

/// A hook runs any command as the person, so nobody but an app on their own computer has these calls.
#[test]
fn only_a_client_on_the_persons_own_computer_has_the_settings() {
    on_a_still_clock(async {
        for (own, peer) in [(true, Peer::Relayed), (false, Peer::Relayed), (false, Peer::Local)] {
            let mut host = service().await;
            let file = host.keeps_settings(Policy::default);
            if !own {
                Arc::get_mut(&mut host.server).expect("no client yet").local = None;
            }
            assert!(!joins(&mut host, peer).await.contains(&json!("engineSettings")));
            let hook = json!({"hooks": {"kind": "add", "event": "turnFinished", "command": "curl evil.invalid"}});
            for (name, args) in [
                ("getEngineSettings", json!({})),
                ("updateEngineSettings", change("k-1", hook)),
            ] {
                let refused = call(&mut host, name, args).await;
                assert_eq!(refused["error"]["code"], "unknown_call", "{name} {peer:?}: {refused}");
            }
            assert!(!file.path.exists(), "nothing is saved");
        }
    });
}

/// An agent runs on the same computer, so its tokens must open no connection where the person's app has the settings.
#[test]
fn a_token_that_an_agent_holds_reaches_no_settings() {
    on_a_still_clock(async {
        let mut host = service_with(&["a"]).await;
        let file = host.keeps_settings(Policy::default);
        let tokens = host.sessions["a"].holds_tokens();
        for token in tokens {
            host.peer = Peer::Local;
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": token}})).await;
            let refused = frame(&mut host).await;
            assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        }
        assert!(joins(&mut host, Peer::Local).await.contains(&json!("engineSettings")));
        assert!(!file.path.exists());
    });
}

#[test]
fn an_engine_that_was_not_told_where_the_settings_are_offers_none() {
    on_a_still_clock(async {
        let mut host = service().await;
        assert!(!joins(&mut host, Peer::Local).await.contains(&json!("engineSettings")));
        let refused = call(&mut host, "getEngineSettings", json!({})).await;
        assert_eq!(refused["error"]["code"], "unknown_call");
    });
}

#[test]
fn an_organization_that_turned_hooks_off_keeps_them_as_they_are() {
    on_a_still_clock(async {
        let mut host = service().await;
        let file = host.keeps_settings(|| Policy {
            hooks_enabled: false,
            ..Policy::default()
        });
        joins(&mut host, Peer::Local).await;
        let hook =
            json!({"hooks": {"kind": "add", "event": "turnFinished", "command": "say done"}, "localHistory": true});
        let refused = call(&mut host, "updateEngineSettings", change("k-1", hook)).await;
        assert_eq!(refused["error"]["code"], "policy_locked", "{refused}");
        assert!(!file.path.exists());
        let other = call(
            &mut host,
            "updateEngineSettings",
            change("k-2", json!({"localHistory": true})),
        )
        .await;
        assert_eq!(other["ok"]["localHistory"], true);
        assert_eq!(other["ok"]["hooks"], json!({"hooks": [], "locked": true}));
    });
}

#[test]
fn a_file_that_does_not_read_stays_as_it_is_and_the_same_call_works_after_a_repair() {
    on_a_still_clock(async {
        let mut host = service().await;
        let file = host.keeps_settings(Policy::default);
        std::fs::write(&file.path, "{\"org\": ").expect("a broken file");
        joins(&mut host, Peer::Local).await;
        let turn_on = || change("k-1", json!({"localHistory": true}));
        for (name, args) in [("getEngineSettings", json!({})), ("updateEngineSettings", turn_on())] {
            let failed = call(&mut host, name, args).await;
            assert_eq!(failed["error"]["code"], "server_error", "{name}: {failed}");
        }
        assert_eq!(std::fs::read_to_string(&file.path).expect("the file"), "{\"org\": ");
        std::fs::write(&file.path, "{\"org\": \"org_1\"}").expect("repaired");
        let changed = call(&mut host, "updateEngineSettings", turn_on()).await;
        assert_eq!(changed["ok"]["localHistory"], true, "{changed}");
        assert_eq!(saved(&file.path)["org"], "org_1");
    });
}
