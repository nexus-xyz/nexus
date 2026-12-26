//! `Owned` against a synced session: with session sync signed in, and with a build that syncs none.

use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::json;

use super::super::Targets;
use super::super::{action, run_store};
use super::Owned;
use crate::Workbench;
use crate::event::{ThreadSummary, Usage};
use crate::linked::OrchCode;
use crate::session_sync::test_backend::SignedIn;
use crate::session_sync::{Backend, Identity};
use crate::store::{Store, ThreadRecord};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Result};

const SCOPE: &str = "gw|org";

/// A desktop app that seals no session.
struct Desktop;

impl Host for Desktop {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no launches here".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

/// A desktop app that syncs, signed in as the person inside.
struct Synced(Arc<SignedIn>);

impl Host for Synced {
    fn session_sync(&self) -> Option<Arc<dyn Backend>> {
        Some(self.0.clone())
    }
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no launches here".into()) })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

fn record(id: &str, project_id: &str) -> ThreadRecord {
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": id, "projectId": project_id, "title": "Synced", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("a summary");
    ThreadRecord {
        summary,
        native_id: "n".into(),
        native_started: false,
        scope: SCOPE.into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    }
}

/// The table an earlier build left in the file, with one row per session it sealed.
const BINDINGS: &str = "create table if not exists session_sync_threads (
  thread_id text primary key, scope text not null, owner text not null, sync_id text not null unique,
  confirmed integer not null default 0, epoch integer, last_attempt integer not null default 0);
insert into session_sync_threads (thread_id, scope, owner, sync_id) values ('a', 'gw|org', 'me', 'sync-a');";

#[test]
fn a_session_that_an_earlier_build_synced_is_still_the_persons() {
    let dir = std::env::temp_dir().join(format!("nexus-owned-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let config = Config {
        scope: SCOPE.into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let file = dir.join("store.sqlite3");
    let store = Store::open(&file).expect("a store");
    let workbench = Workbench::new(store, Arc::new(Desktop), config).expect("a workbench");
    let project = workbench.add_project(&dir).expect("a project");
    let session = record("a", &project.id);
    workbench.store().insert_thread(&session).expect("saved");
    rusqlite::Connection::open(&file)
        .and_then(|earlier| earlier.execute_batch(BINDINGS))
        .expect("the earlier build's row");

    let owned = Owned::new(&workbench);
    let listed = run_store(
        &workbench,
        &owned,
        action("session.list").expect("an action"),
        &json!({}),
    )
    .expect("listed")
    .result;
    let ids: Vec<&str> = listed["sessions"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert_eq!(ids, ["a"], "the signed-in person owns the session");
    assert_eq!(owned.session("a").expect("the session").summary.id, "a");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_synced_session_is_the_persons_only_when_it_syncs_for_them() {
    let dir = std::env::temp_dir().join(format!("nexus-owned-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let me = Identity {
        scope: SCOPE.into(),
        user: "me".into(),
    };
    let config = Config {
        scope: SCOPE.into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    // A file store: an in-memory one is not persistent, and keeps no sync targets.
    let store = Store::open(&dir.join("store.sqlite3")).expect("a store");
    let workbench =
        Workbench::new(store, Arc::new(Synced(Arc::new(SignedIn(me.clone())))), config).expect("a workbench");
    let project = workbench.add_project(&dir).expect("a project");
    workbench
        .store()
        .insert_thread(&record("a", &project.id))
        .expect("saved");
    workbench.store().sync_register("a", &me).expect("registered");
    assert!(
        workbench.store().sync_target("a").expect("read").is_some(),
        "the session is synced"
    );

    // A teammate who signs in to the same organization on this computer has sessions here too.
    let teammate = Identity {
        user: "teammate".into(),
        ..me.clone()
    };
    workbench
        .store()
        .insert_thread(&record("b", &project.id))
        .expect("saved");
    workbench.store().sync_register("b", &teammate).expect("registered");
    assert!(workbench.peer_owned("a").expect("read"));
    assert!(!workbench.peer_owned("b").expect("read"), "a teammate's session");
    let refused = Owned::new(&workbench).session("b").expect_err("a teammate's session");
    assert_eq!(refused.code, OrchCode::NotOwned);

    // On another thread: taking the lock twice blocks forever, so the test must not wait on it.
    let (done, finished) = mpsc::channel();
    let listing = workbench.clone();
    std::thread::spawn(move || {
        let listed = run_store(
            &listing,
            &Owned::new(&listing),
            action("session.list").expect("an action"),
            &json!({}),
        );
        done.send(listed.map(|outcome| outcome.result)).ok();
    });
    let listed = finished
        .recv_timeout(Duration::from_secs(10))
        .expect("session.list ends: it waited on the store lock its own thread held")
        .expect("listed");
    let ids: Vec<&str> = listed["sessions"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    assert_eq!(ids, ["a"], "only the signed-in person's session");
    std::fs::remove_dir_all(&dir).ok();
}
