//! Who may make another app's folders the sessions' own, and which locks say that the other app runs. The workbench's
//! tests (`session_sync/tests/own_worktrees.rs`) have what it does to a repository.

use std::path::Path;

use nexus_protocol::conformance::AsyncTarget;
use nexus_protocol::ops::{self, Level, Operation};
use serde_json::{Value, json};

use super::conformance_tests::{Host, on_a_still_clock};
use super::engine_settings_tests::service_with;
use super::watch_tests::{call, frame, made};
use crate::files::Lock;
use crate::server::Peer;

/// A client at `peer`. `own`: the host is the service on the person's own computer.
async fn joins(own: bool, peer: Peer) -> (Host, bool) {
    let mut host = match own {
        true => service_with(&["a"]).await,
        false => made(&["a"], json!({})).await,
    };
    host.peer = peer;
    host.connect().await;
    host.send(json!({"hello": {"protocol": 2, "token": "t"}})).await;
    let hello = frame(&mut host).await;
    let features = hello["hello"]["features"].as_array().expect("features");
    let offered = features.contains(&json!("ownWorktrees"));
    (host, offered)
}

async fn own(host: &mut Host, data: &Path, key: &str) -> Value {
    let args = json!({"otherData": data, "sessions": [{"session": "a"}], "idempotencyKey": key});
    call(host, "ownSessionWorktrees", args).await
}

#[test]
fn only_the_persons_app_on_their_computer_may_ask() {
    let info = ops::OwnSessionWorktrees::INFO;
    assert_eq!(
        (info.level, info.scope),
        (Level::Internal, None),
        "no token of an agent"
    );
    on_a_still_clock(async {
        for (service, peer) in [(true, Peer::Relayed), (false, Peer::Relayed), (false, Peer::Local)] {
            let (mut host, offered) = joins(service, peer).await;
            assert!(!offered, "{peer:?}");
            let data = host.folder().to_path_buf();
            let refused = own(&mut host, &data, "k-1").await;
            assert_eq!(refused["error"]["code"], "unknown_call", "{peer:?}: {refused}");
        }
    });
}

/// The lock is the one that this service takes when it starts.
#[test]
fn a_service_that_runs_in_the_other_folder_refuses_the_call() {
    on_a_still_clock(async {
        let (mut host, offered) = joins(true, Peer::Local).await;
        assert!(offered);
        let data = host.folder().join("other-app");
        std::fs::create_dir_all(data.join("run")).expect("run");
        let running = Lock::take(&data.join("run/host.lock")).expect("the other service");
        let refused = own(&mut host, &data, "k-1").await;
        assert_eq!(refused["error"]["code"], "other_app_running", "{refused}");
        drop(running);
        let done = own(&mut host, &data, "k-2").await;
        assert_eq!(done["ok"], json!({"owned": ["a"], "left": []}), "{done}");
    });
}
