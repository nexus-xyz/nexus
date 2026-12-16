use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::driver::{Out, Protocol, Say};
use crate::event::{ThreadStatus, ThreadSummary, TurnStatus, Usage};
use crate::store::{Store, ThreadRecord};
use crate::test_live::test_live;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { panic!("the test supplies its own run") })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}
}

impl Protocol for Quiet {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }

    fn say(&mut self, _: Say) -> Vec<Out> {
        panic!("the test never sends input")
    }

    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

#[tokio::test]
async fn a_reaped_run_drains_its_result_without_opening_the_queued_turn() {
    let store = Store::in_memory().expect("store");
    let project = store.add_project(&std::env::temp_dir(), 1).expect("project");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": "t", "projectId": project.id, "title": "Run it", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("summary");
    store
        .insert_thread(&ThreadRecord {
            summary,
            native_id: "native-t".into(),
            native_started: false,
            scope: "scope-a".into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        })
        .expect("session");
    let config = Config {
        scope: "scope-a".into(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, Arc::new(Quiet), config).expect("workbench");
    let (live, _input) = test_live(Quiet);
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
        assert!(!state.has_open_turn());
    }
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    workbench.begin_turn("t", &live, false, None, true).expect("start turn");
    assert!(live.state().has_open_turn());
    workbench.queue("t", "queued message").await.expect("queue message");
    let seq = live
        .state()
        .turns
        .back()
        .and_then(|turn| turn.seq)
        .expect("queued sequence");

    // The reader has reaped the child, but the child's last result is still in stdout.
    live.mark_reaped();
    assert!(
        !workbench
            .begin_turn(
                "t",
                &live,
                true,
                Some((
                    Say::User {
                        text: "late".into(),
                        images: vec![]
                    },
                    seq
                )),
                true
            )
            .expect("check admission")
    );
    assert!(workbench.steer_notice("t", "late notice").is_err());
    workbench
        .handle(
            "t",
            &live,
            Out::Result {
                total_cost_usd: Some(0.01),
                duration_ms: 1,
                error: None,
                interrupted: false,
                context_window: None,
            },
        )
        .expect("drain result");
    {
        let mut state = live.state();
        assert_eq!(state.turns.len(), 1);
        assert!(!state.has_open_turn());
        // A held input remains unopened even before the queue's paused flag changes.
        state.paused = false;
        assert!(!state.has_open_turn());
        state.paused = true;
    }
    workbench.queue_hold("t", seq, false).expect("release rewrite");
    assert!(workbench.queue_steer("t", seq).is_err());
    assert!(!live.state().has_open_turn());

    workbench.finish("t", &live, (0, None), Instant::now()).await;
    let events = workbench.events("t", 0).expect("events");
    let lifecycle: Vec<_> = events
        .into_iter()
        .filter_map(|stored| match stored.event {
            WbEvent::TurnStart { .. } => Some("start".to_string()),
            WbEvent::TurnEnd {
                status: TurnStatus::Completed,
                ..
            } => Some("completed".to_string()),
            WbEvent::TurnEnd { status, .. } => Some(format!("{status:?}")),
            WbEvent::Notice { text } | WbEvent::Error { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(
        lifecycle,
        [
            "start",
            "completed",
            "The agent stopped before it read your last message. Send it again to continue."
        ]
    );
    assert_eq!(
        workbench.record("t").expect("session").summary.status,
        ThreadStatus::Idle
    );
}
