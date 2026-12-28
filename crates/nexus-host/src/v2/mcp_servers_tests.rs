//! The person's own MCP servers on version 2: who may change them, where a secret goes, and what an agent starts with.
//! The shared scenario `mcp-servers` has the changes and the refusals.

use std::sync::Arc;

use nexus_desktop_core::mcp_list::VAULT_ACCOUNT;
use nexus_protocol::conformance::AsyncTarget;
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::watch_tests::{call, frame, made};
use crate::server::Peer;

const SECRET: &str = "s3cret-value";

/// Signed in, so no call is refused for the sign-in.
async fn service(sessions: &[&str]) -> Host {
    let mut host = made(sessions, json!({})).await;
    host.signs_out();
    let own = host.server.local.as_ref().expect("the service");
    own.sign_in("https://gateway.invalid", "t", "gw|org_1");
    host
}

async fn joins(host: &mut Host, peer: Peer) -> Vec<Value> {
    host.peer = peer;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = frame(host).await;
    hello["hello"]["features"].as_array().expect("features").clone()
}

fn add(name: &str, key: &str) -> Value {
    let server = json!({"name": name, "runs": {"kind": "command", "command": "db-server"},
        "secrets": [{"name": "DB_KEY", "value": SECRET}]});
    json!({"change": {"kind": "add", "server": server}, "idempotencyKey": key})
}

#[test]
fn a_secret_goes_to_the_credential_store_alone_and_the_next_agent_gets_it() {
    on_a_still_clock(async {
        let mut host = service(&[]).await;
        let (file, vault) = host.keeps_servers();
        assert!(joins(&mut host, Peer::Local).await.contains(&json!("mcpServers")));
        let added = call(&mut host, "changeMcpServer", add("db", "k-1")).await;
        assert_eq!(
            added["ok"]["servers"][0]["secrets"],
            json!([{"name": "DB_KEY", "saved": true}])
        );
        assert!(!added.to_string().contains(SECRET));
        let saved = std::fs::read_to_string(&file.path).expect("the settings");
        assert!(saved.contains("DB_KEY") && !saved.contains(SECRET));
        assert!(vault.get(VAULT_ACCOUNT).is_some_and(|values| values.contains(SECRET)));

        let own = host.server.local.as_ref().and_then(|host| host.own_servers().cloned());
        let own = own.expect("the list");
        let starts = own.handed();
        assert_eq!(starts.servers.len(), 1);
        assert_eq!(starts.values["db"]["DB_KEY"], SECRET);
        // Another app turns it off: the next agent starts without it.
        file.change(|settings| {
            settings.mcp_servers[0].enabled = false;
            Ok(())
        })
        .expect("saved");
        assert!(own.handed().servers.is_empty());

        let gone = json!({"change": {"kind": "remove", "name": "db"}, "idempotencyKey": "k-2"});
        let gone = call(&mut host, "changeMcpServer", gone).await;
        assert_eq!(gone["ok"]["servers"], json!([]));
        assert_eq!(vault.get(VAULT_ACCOUNT), None);
    });
}

/// A server's command runs as the person, so nobody but an app on their own computer has these calls.
#[test]
fn only_a_client_on_the_persons_own_computer_has_the_list() {
    on_a_still_clock(async {
        for (own, peer) in [(true, Peer::Relayed), (false, Peer::Relayed), (false, Peer::Local)] {
            let mut host = service(&[]).await;
            let (file, vault) = host.keeps_servers();
            if !own {
                Arc::get_mut(&mut host.server).expect("no client yet").local = None;
            }
            assert!(!joins(&mut host, peer).await.contains(&json!("mcpServers")));
            for (name, args) in [
                ("listMcpServers", json!({})),
                ("changeMcpServer", add("db", "k-1")),
                ("startFreshStore", json!({})),
            ] {
                let refused = call(&mut host, name, args).await;
                assert_eq!(refused["error"]["code"], "unknown_call", "{name} {peer:?}: {refused}");
            }
            assert!(
                !file.path.exists() && vault.get(VAULT_ACCOUNT).is_none(),
                "nothing is saved"
            );
        }
    });
}

/// An agent runs on the same computer, so its tokens must open no connection where the person's app has the list.
#[test]
fn a_token_that_an_agent_holds_reaches_no_list() {
    on_a_still_clock(async {
        let mut host = service(&["a"]).await;
        let (file, vault) = host.keeps_servers();
        let tokens = host.sessions["a"].holds_tokens();
        for token in tokens {
            host.peer = Peer::Local;
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": token}})).await;
            let refused = frame(&mut host).await;
            assert_eq!(refused["error"]["code"], "invalid_token", "{refused}");
        }
        assert!(joins(&mut host, Peer::Local).await.contains(&json!("mcpServers")));
        assert!(!file.path.exists() && vault.get(VAULT_ACCOUNT).is_none());
    });
}

#[test]
fn a_name_that_nexus_keeps_is_refused_and_a_saved_one_can_only_be_repaired() {
    on_a_still_clock(async {
        let mut host = service(&[]).await;
        let (file, _) = host.keeps_servers();
        let old = json!({"mcpServers": [{"name": "nexus", "command": "old"}]});
        std::fs::write(&file.path, old.to_string()).expect("saved");
        joins(&mut host, Peer::Local).await;
        let list = call(&mut host, "listMcpServers", json!({})).await;
        assert_eq!(list["ok"]["servers"][0]["problem"], "name");

        let refused = call(&mut host, "changeMcpServer", add("nexus_browser", "k-1")).await;
        assert_eq!(refused["error"]["param"], "change.server.name", "{refused}");
        let turn = json!({"change": {"kind": "turn", "name": "nexus", "on": true}, "idempotencyKey": "k-2"});
        let refused = call(&mut host, "changeMcpServer", turn).await;
        assert_eq!(refused["error"]["param"], "change.name", "{refused}");
        let mut renamed = add("mine", "k-3");
        renamed["change"]["kind"] = "replace".into();
        renamed["change"]["name"] = "nexus".into();
        let renamed = call(&mut host, "changeMcpServer", renamed).await;
        assert_eq!(renamed["ok"]["servers"][0]["name"], "mine", "{renamed}");
        assert!(renamed["ok"]["servers"][0].get("problem").is_none());
    });
}

#[test]
fn credentials_that_do_not_read_stay_as_they_are() {
    on_a_still_clock(async {
        let mut host = service(&[]).await;
        let (file, vault) = host.keeps_servers();
        vault.set(VAULT_ACCOUNT, "{ not JSON").expect("saved");
        joins(&mut host, Peer::Local).await;
        let failed = call(&mut host, "changeMcpServer", add("db", "k-1")).await;
        assert_eq!(failed["error"]["code"], "server_error", "{failed}");
        assert_eq!(vault.get(VAULT_ACCOUNT).as_deref(), Some("{ not JSON"));
        assert!(!file.path.exists());
        vault.delete(VAULT_ACCOUNT).expect("repaired");
        let added = call(&mut host, "changeMcpServer", add("db", "k-1")).await;
        assert_eq!(added["ok"]["servers"][0]["name"], "db", "{added}");
    });
}

/// Nothing is saved, and nothing is replaced, until the person starts a new store.
#[test]
fn a_store_that_does_not_open_says_so_until_the_person_starts_a_new_one() {
    on_a_still_clock(async {
        let mut host = service(&[]).await;
        let folder = tempfile::tempdir().expect("a folder");
        let vault = super::sign_in_tests::broken_store(folder.path());
        let file = host.settings_file();
        let own = crate::own_mcp::OwnServers::new(file.clone(), vault.clone());
        host.server.local.as_ref().expect("the service").set_own_servers(own);
        assert!(joins(&mut host, Peer::Local).await.contains(&json!("freshStore")));

        let list = call(&mut host, "listMcpServers", json!({})).await;
        assert_eq!(list["ok"]["servers"], json!([]), "nothing here needs the store");
        let refused = call(&mut host, "changeMcpServer", add("db", "k-1")).await;
        assert_eq!(refused["error"]["code"], "store_unreadable", "{refused}");
        assert!(!file.path.exists());
        let saved = json!({"mcpServers": [{"name": "old", "command": "old", "secrets": ["KEY"]}]});
        std::fs::write(&file.path, saved.to_string()).expect("saved");
        let refused = call(&mut host, "listMcpServers", json!({})).await;
        assert_eq!(refused["error"]["code"], "store_unreadable", "{refused}");

        for _ in 0..2 {
            let started = call(&mut host, "startFreshStore", json!({})).await;
            assert_eq!(started["ok"], json!({}), "{started}");
        }
        // The same call with the same key runs now.
        let added = call(&mut host, "changeMcpServer", add("db", "k-1")).await;
        assert_eq!(
            added["ok"]["servers"][1]["secrets"],
            json!([{"name": "DB_KEY", "saved": true}]),
            "{added}"
        );
        assert_eq!(
            added["ok"]["servers"][0]["secrets"],
            json!([{"name": "KEY", "saved": false}])
        );
        assert!(vault.get(VAULT_ACCOUNT).is_some_and(|values| values.contains(SECRET)));
        assert_eq!(
            std::fs::read_dir(folder.path()).expect("the folder").count(),
            2,
            "the old file is kept"
        );
    });
}
