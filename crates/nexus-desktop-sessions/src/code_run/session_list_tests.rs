//! The sidebar's list from the engine is the one from the store.

use std::path::Path;
use std::time::Duration;

use futures::StreamExt as _;
use nexus_protocol::session::SessionsChanged;
use nexus_protocol_client::transport::Incoming;
use nexus_workbench::core_test::{Facts, PlayedSession};
use nexus_workbench::reply_stream::ReplyStreaming;
use nexus_workbench::snooze::Aside;
use serde_json::{Value, json};

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::session_logs::tests::{App, SCOPE, event, hello};
use super::State;
use crate::code::{CodeProject, CodeSession, CodeStore};
use crate::machines::tests::until;

type Overview = (Result<Vec<CodeProject>, String>, Result<Vec<CodeSession>, String>);

/// What a list shows: of a subsession's summary, the facts that the cards read.
fn shown((projects, archived): Overview) -> (Vec<CodeProject>, Vec<CodeSession>) {
    let (mut projects, mut archived) = (projects.expect("projects"), archived.expect("the archive"));
    let sessions = projects.iter_mut().flat_map(|project| &mut project.sessions);
    for session in sessions.chain(&mut archived) {
        if let Some(linked) = &mut session.linked {
            let linked = std::sync::Arc::make_mut(linked);
            linked.nexus_sessions.clear();
            linked.depth = 0;
            linked.acted_at = Some(linked.acted());
            linked.aside = Aside::default();
            if let Some(worktree) = &mut linked.worktree {
                worktree.path.clear();
                worktree.pull_requests = worktree.pulls().into_iter().map(str::to_owned).collect();
                if let Some(changes) = &mut worktree.changes {
                    changes.seq = 0;
                    changes.uncommitted = false;
                    changes.files.clear();
                }
            }
        }
    }
    (projects, archived)
}

fn plays(app: &App, id: &str, parent: Option<&str>, at: i64, summary: Value) -> PlayedSession {
    plays_in(app.folder(), app, id, parent, at, summary)
}

fn plays_in(folder: &Path, app: &App, id: &str, parent: Option<&str>, at: i64, summary: Value) -> PlayedSession {
    let Value::Object(summary) = summary else {
        panic!("a summary has fields")
    };
    let facts = Facts {
        id: id.into(),
        title: format!("Session {id}"),
        scope: SCOPE.into(),
        parent: parent.map(str::to_owned),
        created_at: at,
        updated_at: at + 5,
        summary,
        folder: folder.to_path_buf(),
    };
    app.api.workbench().play_session(&facts, &[]).expect("a session")
}

fn pull(number: u32) -> String {
    format!("https://github.com/acme/web/pull/{number}")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engines_list_is_the_stores_list() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("list-same");
    let own = json!({"path": "/a/worktree", "branch": "ada/login", "base": "origin/main",
        "pullRequest": pull(9), "pullRequests": [pull(7), pull(9)]});
    let old = json!({"path": "/a/old", "branch": "ada/old", "base": "origin/main", "pullRequest": pull(1)});
    let gone = json!({"path": "/a/gone", "branch": "ada/gone", "base": "origin/main", "removed": true});
    let review = json!({"path": "/a/review", "branch": "pr-4", "base": "origin/main",
        "review": {"number": 4, "url": pull(4)}});
    let changed = json!({"path": "/a/child", "branch": "ada/child", "base": "ada/login",
        "changes": {"files": [], "fileCount": 3, "added": 20, "removed": 4, "seq": 8}});
    let made = [
        (
            "own",
            None,
            json!({"worktree": own, "via": "subscription", "account": "work", "costUsd": 1.5,
            "contextTokens": 40_000, "contextWindow": 200_000, "model": "opus", "effort": "high", "fast": true}),
        ),
        ("old", None, json!({"worktree": old, "pinned": true, "name": "old-one"})),
        ("gone", None, json!({"worktree": gone, "archived": true})),
        (
            "review",
            None,
            json!({"worktree": review, "agent": "codex", "sourceThreadId": "own"}),
        ),
        (
            "folder",
            None,
            json!({"pullRequests": [pull(2), pull(3)], "provider": "local-models",
            "limited": {"resetsAt": 9_000, "scheduled": true}, "status": "error"}),
        ),
        (
            "asleep",
            None,
            json!({"snoozedUntil": 99_000, "actedAt": 70, "listedAt": 80}),
        ),
        (
            "settled",
            None,
            json!({"settledAt": 50, "halt": "person", "orchestration": true,
            "handoffFrom": {"threadId": "own", "title": "Before", "agent": "codex"}}),
        ),
        (
            "child",
            Some("own"),
            json!({"worktree": changed, "spawnedBy": "agent", "groupId": "tu_1",
            "crossProject": true, "status": "interrupted", "permissionMode": "acceptEdits"}),
        ),
        (
            "side",
            None,
            json!({"sideChat": true, "sourceThreadId": "own", "listedAt": 60}),
        ),
        (
            "past-side",
            None,
            json!({"sideChat": true, "sourceThreadId": "own", "archived": true}),
        ),
    ];
    let mut played = Vec::new();
    for (at, (id, parent, summary)) in (10..).step_by(10).zip(made) {
        played.push(plays(&app, id, parent, at, summary));
    }
    // The protocol says no project for a session in this folder, and the sidebar still files it there.
    let own_folder = app.folder().join("nexus");
    std::fs::create_dir(&own_folder).expect("a folder");
    plays_in(&own_folder, &app, "no-project", None, 200, json!({}));
    app.serves(ReplyStreaming::default());
    let overview = || async { shown(app.reader.sidebar_overview(Some(app.logs()), None).await) };
    let told = || app.logs().sessions(|rows| Some(rows.count()));
    // Asking starts the watch, and it may answer before this call reads the list.
    let first = told();
    assert!(matches!(first, None | Some(10)), "a part of the list: {first:?}");
    until("the list", || told() == Some(10)).await;

    let stored = shown(app.reader.overview());
    assert_eq!(stored.0.iter().map(|project| project.sessions.len()).sum::<usize>(), 9);
    assert_eq!(overview().await, stored);

    // A turn of a side chat, and one of a session, show without another read of the whole list.
    let turn = event(json!({"kind": "turnStart", "turnId": "tu_9"}));
    for session in &played[7..9] {
        session.does(turn.clone()).expect("a turn starts");
    }
    let running = || {
        app.logs().sessions(|rows| {
            let mut rows = rows.filter_map(|row| row.details.as_deref());
            Some(rows.any(|row| row.side_chats.iter().any(|side| side.status.as_str() == "running")))
        })
    };
    until("the side chat runs", || running() == Some(true)).await;
    assert_eq!(overview().await, shown(app.reader.overview()));

    // The engine can hear of a switch later than the window. The window then shows its own organization from the store.
    let other = CodeStore::open_in(app.folder(), "gateway|another").expect("the store opens");
    let other = other.expect("a store").reader();
    assert_eq!(told(), Some(10));
    let (projects, archived) = shown(other.sidebar_overview(Some(app.logs()), None).await);
    assert!(projects.iter().all(|project| project.sessions.is_empty()) && archived.is_empty());

    // After a switch of the organization, nothing of the one before stays. `told` would start a new watch here, and the
    // engine of this test still has the organization.
    app.logs().leave();
    let list = app.logs().list.state();
    assert!(!list.live && list.known.is_empty() && list.task.is_none());
}

/// The engine says a long list in pages.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_of_more_than_one_page_is_whole() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("list-pages");
    let stored = || {
        app.reader
            .overview()
            .0
            .expect("projects")
            .iter()
            .map(|project| project.sessions.len())
            .sum::<usize>()
    };
    let before = stored();
    for at in 0..201 {
        plays(&app, &format!("s{at}"), None, at, json!({}));
    }
    assert_eq!(stored(), before + 201);
    app.serves(ReplyStreaming::default());
    let told = || app.logs().sessions(|rows| Some(rows.count()));
    until("a list", || told().is_some()).await;
    assert_eq!(told(), Some(before + 201));
}

/// A connection can drop between two pages.
#[test]
fn a_list_that_was_cut_off_starts_again() {
    let page = |id: &str, more: bool| -> SessionsChanged {
        let row = json!({"id": id, "kind": "code", "title": "T", "state": "ready", "busy": false, "openPrompts": 0,
            "queued": 0, "where": {"kind": "thisComputer"}, "org": null, "project": null, "agent": null, "model": null,
            "parent": null, "archived": false, "createdAt": "2026-12-22T06:30:00Z", "updatedAt": "2026-12-22T06:59:00Z"});
        serde_json::from_value(json!({"reset": true, "more": more, "rows": [row]})).expect("a push")
    };
    let mut state = State::default();
    state.start();
    state.take(page("deleted-while-away", true));
    state.start();
    state.take(page("a", true));
    assert!(!state.live);
    state.take(page("b", false));
    let mut ids: Vec<_> = state.known.keys().map(String::as_str).collect();
    ids.sort_unstable();
    assert_eq!((state.live, ids), (true, vec!["a", "b"]));
}

/// An engine that does not know the details is asked once, and the store stays the source.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_engine_leaves_the_list_to_the_store() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("list-older");
    let mut connections = app.is_served();
    let told = || app.logs().sessions(|rows| Some(rows.count()));
    assert_eq!(told(), None);
    let connection = tokio::time::timeout(Duration::from_secs(5), connections.next()).await;
    let mut side = connection.expect("in time").expect("a connection");
    side.receive().await.expect("the hello");
    side.send(Incoming::Text(hello().to_string()));
    let call: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(
        (&call["call"], &call["args"]),
        (&json!("watchSessions"), &json!({"details": true}))
    );
    side.send(Incoming::Text(json!({"id": call["id"], "ok": {"sub": 1}}).to_string()));
    let end: Value = serde_json::from_str(&side.receive().await.expect("a call")).expect("JSON");
    assert_eq!(end["call"], "unwatch");
    assert_eq!(told(), None);
    let next = tokio::time::timeout(Duration::from_millis(100), side.receive()).await;
    assert!(next.is_err(), "{next:?}");
}
