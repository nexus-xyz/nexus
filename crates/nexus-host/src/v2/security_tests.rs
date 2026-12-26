//! Who gets into a session's folder and terminals on this host, and who gets in at all. The calls come from the
//! protocol's own table, so a new one is held to the same rules. Paths and links are in the shared scenarios.

use nexus_protocol::conformance::AsyncTarget;
use nexus_protocol::ops::{self, Operation};
use nexus_workbench::core_test::Facts;
use serde_json::{Value, json};

use super::conformance_tests::{SCOPE, on_a_still_clock};
use super::played_folder::write;
use super::watch_tests::{call, frame, host, made};
use crate::server::Peer;

/// The arguments of a call, by its name, on a session.
type ArgsOf = fn(&str, &str) -> Value;

/// Arguments of `name` on `session`. They would do something in a session that this host shows.
fn args(name: &str, session: &str) -> Value {
    let mut args = match name {
        "listSessionFiles" | "getSessionGit" | "listTerminals" => json!({}),
        "searchSessionFiles" => json!({"query": "one", "by": "text"}),
        "readSessionFile" => json!({"path": "a.txt"}),
        "getSessionChanges" | "watchSessionChanges" => json!({"against": {"kind": "head"}}),
        "getSessionDiff" => json!({"path": "a.txt", "against": {"kind": "head"}}),
        "writeSessionFile" => json!({"path": "new.txt", "content": "x", "encoding": "utf8", "baseSha256": null}),
        "deleteSessionFile" => {
            json!({"path": "a.txt", "baseSha256": "2c8b08da5ce60398e1f19af0e5dccc744df274b826abe585eaba68c525434806"})
        }
        "runSessionGit" => json!({"action": {"kind": "commit", "message": "x"}}),
        "openTerminal" => json!({"cols": 80, "rows": 24}),
        "watchTerminal" => json!({"terminal": "tm_1", "after": 0}),
        "writeTerminal" => json!({"terminal": "tm_1", "data": "eA=="}),
        "resizeTerminal" => json!({"terminal": "tm_1", "cols": 1, "rows": 1}),
        "closeTerminal" | "listAgentInputs" => json!({"terminal": "tm_1"}),
        "changeTerminal" => json!({"terminal": "tm_1", "change": {"kind": "rename", "title": "x"}}),
        name => panic!("{name} is new: say here what it takes"),
    };
    args["session"] = json!(session);
    if ops::find(name).expect("in the table").info.changes_state {
        args["idempotencyKey"] = json!(format!("{name}-{session}"));
    }
    args
}

/// The computer keeps the sessions of every account that signed in on it. One of another account is not there, in the
/// same words as one that never was, and no call reaches its folder or its shell.
#[test]
fn another_accounts_session_gives_nothing() {
    on_a_still_clock(async {
        let mut host = host(&["mine"], json!({})).await;
        write(host.folder(), "a.txt", "one\n");
        let theirs = Facts {
            id: "theirs".into(),
            title: "Theirs".into(),
            scope: "gw|org_2".into(),
            parent: None,
            created_at: 1,
            updated_at: 1,
            summary: serde_json::Map::new(),
            folder: host.folder().to_path_buf(),
        };
        let _played = host
            .server
            .api
            .workbench()
            .play_session(&theirs, &[])
            .expect("a session");
        let server = host.server.clone();
        let shells = server.shells.as_ref().expect("shells");
        shells.play("theirs", "tm_1", "a secret");
        let before = serde_json::to_value(shells.terminals("theirs")).expect("terminals");

        let of_a_folder = ops::TABLE
            .iter()
            .filter(|entry| matches!(entry.info.feature, Some("workspace" | "deleteFile" | "terminals")));
        let mut calls = 0;
        for name in of_a_folder.map(|entry| entry.info.name) {
            let refused = call(&mut host, name, args(name, "theirs")).await;
            assert_eq!(refused["error"]["code"], "session_not_found", "{name}: {refused}");
            let never = call(&mut host, name, args(name, "never")).await;
            let words = never["error"].to_string().replace("never", "theirs");
            assert_eq!(refused["error"].to_string(), words, "{name}");
            calls += 1;
        }
        assert!(calls >= 16, "{calls}");

        assert!(!host.folder().join("new.txt").exists());
        assert_eq!(shells.len(), 1, "no shell opened, and theirs is there");
        let after = serde_json::to_value(shells.terminals("theirs")).expect("terminals");
        assert_eq!(after, before);
        // The same calls do something in the person's own session.
        let read = call(&mut host, "readSessionFile", args("readSessionFile", "mine")).await;
        assert_eq!(read["ok"]["content"], "one\n", "{read}");
    });
}

/// A service that has no organization now cannot tell its session of an organization from one that never was. It says
/// so, and an app can ask again with the same key once the service has its sign-in.
#[test]
fn a_signed_out_service_calls_no_session_gone() {
    on_a_still_clock(async {
        let mut host = made(&["theirs"], json!({})).await;
        write(host.folder(), "a.txt", "one\n");
        host.signs_out();
        let server = host.server.clone();
        let workbench = server.api.workbench();
        let own = Facts {
            id: "own".into(),
            title: "Made without an account".into(),
            scope: "|".into(),
            parent: None,
            created_at: 1,
            updated_at: 1,
            summary: serde_json::Map::new(),
            folder: host.folder().to_path_buf(),
        };
        let _played = workbench.play_session(&own, &[]).expect("a session");
        workbench.set_scope("|");
        host.connect().await;
        host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
        assert!(frame(&mut host).await["hello"].is_object());

        let of_a_folder = ops::TABLE
            .iter()
            .filter(|entry| matches!(entry.info.feature, Some("workspace" | "deleteFile" | "terminals")));
        let calls: Vec<(&str, ArgsOf)> = of_a_folder
            .map(|entry| (entry.info.name, args as ArgsOf))
            .chain(["getSession", "watchSession", "deleteSession"].map(|name| {
                let plain = |name: &str, id: &str| json!({"session": id, "idempotencyKey": format!("{name}-{id}")});
                (name, plain as ArgsOf)
            }))
            .collect();
        for (name, args) in calls {
            let refused = call(&mut host, name, args(name, "theirs")).await;
            assert_eq!(refused["error"]["code"], "engine_signed_out", "{name}: {refused}");
            let never = call(&mut host, name, args(name, "never")).await;
            assert_eq!(refused["error"], never["error"], "{name}");
        }
        let there = call(&mut host, "getSession", json!({"session": "own"})).await;
        assert_eq!(there["ok"]["row"]["id"], "own", "{there}");

        workbench.set_scope(SCOPE);
        let write = call(&mut host, "writeSessionFile", args("writeSessionFile", "theirs")).await;
        assert!(write["ok"].is_object(), "the same key works now: {write}");
        let watched = call(&mut host, "watchSession", json!({"session": "theirs"})).await;
        assert!(watched["ok"]["sub"].is_number(), "{watched}");
    });
}

/// A service nobody signed in belongs to who sits at the computer. An app that comes through Gateway gets nothing from
/// any call, with no word about what is there.
#[test]
fn a_signed_out_service_answers_no_app_from_outside() {
    on_a_still_clock(async {
        let mut host = made(&["mine"], json!({})).await;
        host.signs_out();
        for (peer, refused) in [(Peer::Relayed, true), (Peer::Local, false)] {
            host.peer = peer;
            host.connect().await;
            host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
            assert!(frame(&mut host).await["hello"].is_object());
            if !refused {
                let there = call(&mut host, "getSession", json!({"session": "mine"})).await;
                assert_eq!(there["ok"]["row"]["id"], "mine", "{there}");
                continue;
            }
            for entry in ops::TABLE {
                // It ends a subscription of this connection, and there is none.
                if entry.info.name == ops::Unwatch::INFO.name {
                    continue;
                }
                let answer = call(&mut host, entry.info.name, json!({"session": "mine"})).await;
                assert_eq!(answer["error"]["code"], "engine_signed_out", "{answer}");
            }
        }
    });
}
