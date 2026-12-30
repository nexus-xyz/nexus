use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::driver::{Out, Protocol, Say};
use crate::event::{PermissionMode, Usage};
use crate::store::{Store, ThreadRecord};
use crate::test_live::test_live;
use crate::{Change, Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

#[test]
fn a_position_counts_the_other_messages() {
    let waiting = [10, 11, 12];
    assert_eq!(before(&waiting, 12, 1), Some(10));
    assert_eq!(before(&waiting, 10, 2), Some(12));
    assert_eq!(before(&waiting, 10, 3), None, "last");
    assert_eq!(before(&waiting, 10, 9), None, "past the end is last too");
}

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { panic!("no agent starts here") })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

struct Silent;

impl Protocol for Silent {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }
    fn say_with_seq(&mut self, _: Say, _seq: Option<i64>) -> Vec<Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

/// Else the answer of `configureSession` has the old setting for a moment.
#[test]
fn a_change_waits_until_its_save_can_start() {
    let store = Store::in_memory().expect("a store");
    let project = store.add_project(&std::env::temp_dir(), 1).expect("a project");
    let summary = json!({
        "id": "t", "projectId": project.id, "title": "Run it", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    });
    let record = ThreadRecord {
        summary: serde_json::from_value(summary).expect("a summary"),
        native_id: "native-t".into(),
        native_started: true,
        scope: "scope".into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    };
    store.insert_thread(&record).expect("a session");
    let config = Config {
        scope: "scope".into(),
        ..Config::default()
    };
    let wb = Workbench::new(store, Arc::new(Quiet), config).expect("a workbench");
    let (live, _input) = test_live(Silent);
    let agents = &wb.inner.live;
    agents.lock().expect("the agents").insert("t".into(), live.clone());
    let plan = (1, Change::Mode(PermissionMode::Plan));
    live.state().changes.insert("r".into(), plan);

    let saving = live.status_lock();
    std::thread::scope(|threads| {
        let taken = threads.spawn(|| {
            let request_id = "r".into();
            wb.handle(
                "t",
                &live,
                Out::Ack {
                    request_id,
                    error: None,
                },
            )
        });
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(5));
            assert!(wb.pending("t").is_some(), "not saved yet");
        }
        drop(saving);
        taken.join().expect("no panic").expect("a save");
    });
    assert_eq!(wb.pending("t"), None);
    let saved = wb.record("t").expect("the session").summary;
    assert_eq!(saved.permission_mode, PermissionMode::Plan);
}

/// What the compare card folds together is not compared: one turn's subsessions with one task, whatever their titles.
#[test]
fn only_attempts_at_one_task_share_their_mark() {
    let store = Store::in_memory().expect("a store");
    let project = store.add_project(&std::env::temp_dir(), 1).expect("a project");
    let child = |id: &str, title: &str| {
        let summary = json!({
            "id": id, "projectId": project.id, "title": title, "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
            "parentThreadId": "lead", "groupId": "turn",
            "worktree": { "path": format!("/tmp/{id}"), "branch": id, "base": "main" },
        });
        ThreadRecord {
            summary: serde_json::from_value(summary).expect("a summary"),
            native_id: format!("native-{id}"),
            native_started: true,
            scope: "scope".into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        }
    };
    for (id, title) in [("a", "Fix with Claude"), ("b", "Fix with Codex"), ("c", "Docs")] {
        store.insert_thread(&child(id, title)).expect("a session");
    }
    let config = Config {
        scope: "scope".into(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, Arc::new(Quiet), config).expect("a workbench");
    for (id, task) in [("a", "Fix the test"), ("b", "Fix the test"), ("c", "Write the docs")] {
        let said = serde_json::from_value(json!({"kind": "user", "text": task})).expect("a message");
        workbench.append(id, said).expect("saved");
    }
    let marks: Vec<_> = workbench
        .conflict_candidates(&["a".into(), "b".into(), "c".into()])
        .expect("candidates")
        .into_iter()
        .map(|candidate| candidate.attempt_of)
        .collect();
    assert_eq!(marks.len(), 3);
    assert!(marks[0].is_some() && marks[0] == marks[1], "one task");
    assert_ne!(marks[0], marks[2], "another task of the same turn");
}
