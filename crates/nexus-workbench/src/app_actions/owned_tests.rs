//! `Owned` against a session an earlier build synced.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::json;

use super::super::Targets;
use super::super::{action, run_store};
use super::Owned;
use crate::Workbench;
use crate::event::{ThreadSummary, Usage};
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
