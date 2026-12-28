//! The subscriptions, which are kept in memory, and the sessions that they name.

use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::event::Usage;
use crate::store::Store;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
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

/// Without this, a session that is started again with the same id has the subscribers of the deleted one, and each of
/// those subscriptions counts towards its subscriber's limit until Nexus restarts.
#[tokio::test]
async fn a_deleted_session_leaves_no_subscription() {
    let store = Store::in_memory().expect("a store");
    let project = store.add_project(&std::env::temp_dir(), 1).expect("a project");
    let summary = serde_json::from_value(json!({
        "id": "gone", "projectId": project.id, "title": "Run it", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("a summary");
    let record = ThreadRecord {
        summary,
        native_id: "native".into(),
        native_started: false,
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
    for (target, subscriber) in [("gone", "a"), ("b", "gone"), ("c", "gone"), ("c", "a")] {
        let mut subs = wb.subscriptions();
        subs.by_target
            .entry(target.into())
            .or_default()
            .insert(subscriber.into(), 0);
    }

    wb.delete_thread_with_options("gone", true).await.expect("delete");

    let left = std::mem::take(&mut wb.subscriptions().by_target);
    assert_eq!(left, HashMap::from([("c".into(), HashMap::from([("a".into(), 0)]))]));
}
