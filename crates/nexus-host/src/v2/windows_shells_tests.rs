//! Programs in real shells on Windows: they hold an update of the service, and they keep an unused shell open.
//! `engine_update_tests.rs` has the same for a shell of Mac and Linux.

use std::sync::Arc;
use std::time::Duration;

use nexus_workbench::Workbench;
use nexus_workbench::lease::{Reserve, Work};
use nexus_workbench::process::Shell;
use nexus_workbench::shell_pty::{Limits, OpenArgs, Shells};
use serde_json::json;

use super::watch_tests::made;

/// A cold runner can need 20 s to start a shell. A hang fails here.
const SLOW: Duration = Duration::from_secs(90);

/// The terminals with a program that an update waits for.
fn holding(workbench: &Workbench) -> Vec<String> {
    let lease = workbench.lease();
    let claims = lease.holding(Reserve::Update).filter(|claim| claim.work == Work::Shell);
    claims.filter_map(|claim| claim.terminal.clone()).collect()
}

/// Waits until an update waits for these terminals, and for no other.
async fn holds(workbench: &Workbench, terminals: &[&str]) {
    let done = async {
        while holding(workbench) != terminals {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let done = tokio::time::timeout(SLOW, done).await;
    assert!(done.is_ok(), "{:?}, not {terminals:?}", holding(workbench));
}

/// Answers the question that a shell's terminal asks before the shell runs, then waits for the prompt.
async fn reaches_its_prompt(screen: impl AsyncFn() -> String, types: impl AsyncFn(&str)) {
    for (shows, keys) in [("\x1b[6n", "\x1b[1;1R"), (">", "")] {
        let shown = async {
            while !screen().await.contains(shows) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let shown = tokio::time::timeout(SLOW, shown).await;
        assert!(shown.is_ok(), "no {shows:?}: {:?}", screen().await);
        if !keys.is_empty() {
            types(keys).await;
        }
    }
}

#[tokio::test]
async fn a_program_in_the_persons_shell_keeps_the_shell_and_holds_an_update() {
    let host = made(&["a"], json!({})).await;
    let workbench = host.server.api.workbench();
    let path = Arc::new(|| std::env::var("PATH").unwrap_or_default());
    // Every shell counts as unused at once.
    let limits = Limits {
        orphan: Duration::ZERO,
        ..Limits::default()
    };
    let shells = Shells::new(Shell::Login, path, limits);
    shells.claim_in(workbench);
    let args = OpenArgs {
        cols: 80,
        rows: 24,
        ..OpenArgs::default()
    };
    let id = shells.open(std::env::temp_dir(), &args).expect("a shell");
    let screen = async || {
        let read = shells.read(&id, 0, Duration::ZERO).await.expect("read");
        String::from_utf8_lossy(&read.bytes()).into_owned()
    };
    let types = async |keys: &str| shells.input(&id, keys.as_bytes()).expect("typed");
    reaches_its_prompt(&screen, &types).await;
    holds(workbench, &[]).await;

    // A second shell in the first: it runs until the test ends it.
    types("cmd /d\r").await;
    holds(workbench, &[&id]).await;
    shells.reap();
    assert_eq!(shells.len(), 1, "a shell with a program in it was closed");
    types("exit\r").await;
    holds(workbench, &[]).await;
    shells.reap();
    assert!(shells.is_empty(), "an unused shell at its prompt stayed");
}

#[tokio::test]
async fn a_program_in_a_shared_shell_holds_an_update() {
    let host = made(&["a"], json!({})).await;
    let workbench = host.server.api.workbench();
    workbench.start_commands();
    let opened = workbench
        .terminal("a", "open", json!({"request_id": "one"}), true)
        .await;
    let id = opened.expect("a shell")["id"].as_str().expect("an id").to_owned();
    let screen = async || {
        let read = workbench.terminal("a", "read", json!({"id": id}), true).await;
        read.expect("read")["output"].as_str().unwrap_or_default().to_owned()
    };
    let types = async |keys: &str| {
        let args = json!({"id": id, "data": keys});
        workbench.terminal("a", "input", args, true).await.expect("typed");
    };
    reaches_its_prompt(&screen, &types).await;
    holds(workbench, &[]).await;

    types("cmd /d\r").await;
    holds(workbench, &[&id]).await;
    types("exit\r").await;
    holds(workbench, &[]).await;
    let stop = json!({"id": id});
    workbench.terminal("a", "stop", stop, true).await.expect("stopped");
}
