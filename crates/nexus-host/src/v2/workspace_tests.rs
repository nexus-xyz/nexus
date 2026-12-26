//! A session's folder beyond the shared scenarios: the changes of one turn, and a folder with no repository.

use std::time::Duration;

use futures::{SinkExt, StreamExt};
use nexus_protocol::conformance::{AsyncTarget, SetupWorkspace};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use super::conformance_tests::{Host, on_a_still_clock};
use super::played_folder::{git, make, write};
use super::watch_tests::{call, frame, host, made};

/// The changed files' paths.
async fn changed(host: &mut Host, against: Value) -> Vec<Value> {
    let answer = call(host, "getSessionChanges", json!({"session": "a", "against": against})).await;
    let files = answer["ok"]["files"].as_array();
    let files = files.unwrap_or_else(|| panic!("files, not {answer}"));
    files.iter().map(|file| file["path"].clone()).collect()
}

fn event(value: Value) -> nexus_workbench::event::WbEvent {
    serde_json::from_value(value).expect("an event")
}

fn turn_end(turn: &str) -> nexus_workbench::event::WbEvent {
    event(
        json!({"kind": "turnEnd", "turnId": turn, "status": "completed", "costUsd": null, "durationMs": 1,
        "error": null}),
    )
}

#[test]
fn a_turns_changes_are_its_own() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        make(&folder, &SetupWorkspace::default());
        let checkpoint = |seq: i64| {
            let name = nexus_workbench::changes_source::checkpoint_prefix("a");
            nexus_workbench::git::checkpoint(&folder, &format!("{name}{seq:010}")).expect("a checkpoint");
        };
        let turn = |id: &str| json!({"kind": "turn", "turn": id});
        checkpoint(0);
        write(&folder, "one.txt", "1\n");
        assert_eq!(changed(&mut host, turn("tu_1")).await, ["one.txt"], "while it runs");

        host.sessions["a"].does(turn_end("tu_1")).expect("stored");
        assert_eq!(
            changed(&mut host, turn("tu_1")).await,
            ["one.txt"],
            "before its checkpoint"
        );
        checkpoint(3);
        write(&folder, "between.txt", "2\n");
        let start = event(json!({"kind": "turnStart", "turnId": "tu_2"}));
        host.sessions["a"].does(start).expect("stored");
        write(&folder, "two.txt", "2\n");
        assert_eq!(changed(&mut host, turn("tu_1")).await, ["one.txt"]);
        assert_eq!(changed(&mut host, turn("tu_2")).await, ["between.txt", "two.txt"]);
        assert_eq!(changed(&mut host, json!({"kind": "base"})).await.len(), 3);

        // The second turn ends and leaves no checkpoint, and a third one starts: nobody knows what the second did.
        host.sessions["a"].does(turn_end("tu_2")).expect("stored");
        let start = event(json!({"kind": "turnStart", "turnId": "tu_3"}));
        host.sessions["a"].does(start).expect("stored");
        let lost = call(
            &mut host,
            "getSessionChanges",
            json!({"session": "a", "against": turn("tu_2")}),
        )
        .await;
        assert_eq!(lost["error"]["code"], "invalid_request", "{lost}");
    });
}

#[test]
fn a_renamed_file_keeps_its_old_path() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let text = "one\ntwo\nthree\nfour\n";
        let setup = json!({"files": {"old name.txt": {"text": text}}});
        make(&folder, &serde_json::from_value(setup).expect("a setup"));
        std::fs::rename(folder.join("old name.txt"), folder.join("new.txt")).expect("renamed");
        write(&folder, "new.txt", format!("{text}five\n"));
        for path in ["new.txt", "old name.txt"] {
            let args = json!({"session": "a", "path": path, "against": {"kind": "head"}});
            let diff = call(&mut host, "getSessionDiff", args).await;
            let file = json!({"path": "new.txt", "from": "old name.txt", "status": "renamed", "added": 1,
                "removed": 0});
            assert_eq!(diff["ok"]["file"], file, "{diff}");
            assert_eq!(
                diff["ok"]["hunks"][0]["lines"],
                json!([" two", " three", " four", "+five"])
            );
        }
    });
}

#[test]
fn a_folder_with_no_repository_has_files_and_no_changes() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let setup = json!({"repository": false, "files": {"notes/a.txt": {"text": "hello\n"}}});
        make(&folder, &serde_json::from_value(setup).expect("a setup"));
        let args = json!({"session": "a", "query": "HELLO", "by": "text"});
        let found = call(&mut host, "searchSessionFiles", args).await;
        assert_eq!(found["ok"]["matches"][0]["path"], "notes/a.txt", "{found}");
        assert!(changed(&mut host, json!({"kind": "head"})).await.is_empty());
        let git = call(&mut host, "getSessionGit", json!({"session": "a"})).await;
        assert_eq!(git["ok"]["repository"], false, "{git}");
        let args = json!({"session": "a", "action": {"kind": "fetch"}, "idempotencyKey": "k"});
        let failed = call(&mut host, "runSessionGit", args).await;
        assert_eq!(failed["error"]["code"], "git_failed", "{failed}");
    });
}

#[test]
fn an_edit_that_keeps_the_line_counts_sends_the_list_again() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        let setup = json!({"files": {"a.txt": {"text": "old\n"}}});
        make(&folder, &serde_json::from_value(setup).expect("a setup"));
        write(&folder, "a.txt", "new\n");
        let args = json!({"session": "a", "against": {"kind": "head"}});
        call(&mut host, "watchSessionChanges", args).await;
        let first = frame(&mut host).await["payload"].take();
        assert_eq!(first["total"], json!({"files": 1, "added": 1, "removed": 1}));
        write(&folder, "a.txt", "newer\n");
        host.advance(3_000).await;
        assert_eq!(frame(&mut host).await["payload"], first);
        // Written again with nothing new in it: the next frame is the answer to another call.
        write(&folder, "a.txt", "newer\n");
        host.advance(3_000).await;
        assert!(call(&mut host, "ping", json!({})).await["ok"].is_object());
    });
}

/// The agent and a shell run git themselves, and tell the host nothing.
#[test]
fn gits_own_state_sends_the_list_again() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        let folder = host.folder().to_path_buf();
        make(&folder, &SetupWorkspace::default());
        let checkpoint = |seq: i64| {
            let name = nexus_workbench::changes_source::checkpoint_prefix("a");
            nexus_workbench::git::checkpoint(&folder, &format!("{name}{seq:010}")).expect("a checkpoint");
        };
        checkpoint(0);
        write(&folder, "one.txt", "1\n");
        host.sessions["a"].does(turn_end("tu_1")).expect("stored");
        checkpoint(3);
        // What the turn did stays the same, whatever git does.
        let against = json!({"kind": "turn", "turn": "tu_1"});
        call(
            &mut host,
            "watchSessionChanges",
            json!({"session": "a", "against": against}),
        )
        .await;
        let first = frame(&mut host).await["payload"].take();
        assert_eq!(first["files"][0]["path"], "one.txt", "{first}");
        for args in [
            ["add", "one.txt"].as_slice(),
            &["commit", "--quiet", "-m", "One"],
            &["switch", "--quiet", "-c", "next"],
        ] {
            git(&folder, args);
            host.advance(3_000).await;
            if args[0] != "add" {
                assert_eq!(frame(&mut host).await["payload"], first, "git {args:?}");
            }
        }
        host.advance(3_000).await;
        assert!(call(&mut host, "ping", json!({})).await["ok"].is_object());
    });
}

#[test]
fn a_watch_of_changes_ends_with_its_session() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        make(host.folder(), &SetupWorkspace::default());
        let args = json!({"session": "a", "against": {"kind": "head"}});
        let answer = call(&mut host, "watchSessionChanges", args).await;
        assert!(answer["ok"]["sub"].is_u64(), "{answer}");
        assert_eq!(frame(&mut host).await["event"], "sessionChanges");
        host.send(json!({"id": 2, "call": "deleteSession", "args": {"session": "a", "idempotencyKey": "k"}}))
            .await;
        assert_eq!(frame(&mut host).await["id"], 2);
        host.advance(3_000).await;
        let end = frame(&mut host).await;
        assert_eq!(end["event"], "subscriptionEnded", "{end}");
        assert_eq!(end["payload"]["error"]["code"], "session_deleted");
    });
}

/// A file system takes 255 bytes in a name. A longer one is the caller's mistake, not a fault of this computer.
#[cfg(unix)]
#[test]
fn a_name_that_is_too_long_is_refused() {
    on_a_still_clock(async {
        let mut host = host(&["a"], json!({})).await;
        make(host.folder(), &SetupWorkspace::default());
        let path = "x".repeat(300);
        let read = json!({"session": "a", "path": path});
        let write = json!({"session": "a", "path": path, "content": "", "encoding": "utf8", "baseSha256": null,
            "idempotencyKey": "k"});
        for (name, args) in [("readSessionFile", read), ("writeSessionFile", write)] {
            let answer = call(&mut host, name, args).await;
            assert_eq!(answer["error"]["code"], "invalid_request", "{answer}");
            assert_eq!(answer["error"]["param"], "path", "{answer}");
        }
    });
}

/// A hook that says it began, then waits for the test, but not for ever.
const WAITS: &str = "#!/bin/sh
touch .git/began
n=0
while [ ! -e .git/go ] && [ $n -lt 600 ]; do n=$((n+1)); sleep 0.1; done
";

/// An app ends a connection that leaves its `ping` without an answer for some seconds. So a slow git, on a runtime with
/// one thread too, holds back none.
#[tokio::test]
async fn a_ping_has_its_answer_while_git_still_works() {
    let host = made(&["a"], json!({})).await;
    let folder = host.folder().to_path_buf();
    make(&folder, &SetupWorkspace::default());
    host.sessions["a"].does(turn_end("tu_1")).expect("stored");
    write(&folder, "one.txt", "1\n");
    write(&folder, ".git/hooks/pre-commit", WAITS);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(folder.join(".git/hooks/pre-commit"), runs).expect("a program");
    }

    let (near, far) = tokio::io::duplex(1 << 16);
    let (_running, stop) = tokio::sync::watch::channel(false);
    nexus_task::spawn(crate::server::connection(far, host.server.clone(), stop));
    let (mut app, _) = tokio_tungstenite::client_async("ws://localhost/", near)
        .await
        .expect("a socket");
    let commit = json!({"session": "a", "action": {"kind": "commit", "message": "One"}, "idempotencyKey": "k"});
    for frame in [
        json!({"hello": {"protocol": 2, "token": "t"}}),
        json!({"id": 1, "call": "runSessionGit", "args": commit}),
    ] {
        app.send(Message::text(frame.to_string())).await.expect("sent");
    }
    let mut answers = Vec::new();
    let works = async {
        while !folder.join(".git/began").exists() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        for id in 2..=4 {
            let ping = json!({"id": id, "call": "ping"});
            app.send(Message::text(ping.to_string())).await.expect("sent");
        }
        while let Some(Ok(message)) = app.next().await {
            let Message::Text(text) = message else { continue };
            let answer: Value = serde_json::from_str(&text).expect("JSON");
            answers.extend(answer["id"].as_u64().map(|id| (id, answer["ok"].is_object())));
            match answers.len() {
                3 => write(&folder, ".git/go", ""),
                4 => break,
                _ => {}
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(60), works)
        .await
        .expect("in time");
    assert_eq!(answers, [(2, true), (3, true), (4, true), (1, true)]);
}
