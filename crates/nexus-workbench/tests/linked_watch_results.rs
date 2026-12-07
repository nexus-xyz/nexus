//! A linked session that ends its turn while a watched command runs is still at work: its parent gets the result of
//! the turn the exit notice starts, not the "it is running" turn before. With no notice to come (the wake-up limit is
//! spent, the agent read the exit, the person stopped the session), the result goes at the turn's end. Each test
//! replays one scenario with the stand-in `claude`: the lead runs a `slow` turn, the child a `relay` turn that ends on
//! the test's word.
#![cfg(unix)]

mod support;

use std::path::Path;
use std::time::Duration;

use nexus_workbench::event::{PermissionMode, SessionAgent, ThreadSummary, WbEvent};
use nexus_workbench::{Config, NewThread, Wait, WaitAnswer, WaitMode, WatchNoticeLimit};
use serde_json::json;
use support::watch::*;
use support::*;

/// A workbench with a repository, for the child's worktree, and the shared terminal.
fn linked_setup(name: &str) -> Setup {
    linked_setup_with(name, WatchNoticeLimit::default())
}

fn linked_setup_with(name: &str, limit: WatchNoticeLimit) -> Setup {
    setup_with(name, bounded(), true, |config| Config {
        terminal: true,
        shell: nexus_workbench::process::Shell::sh(),
        watch_notice_limit: limit,
        ..config
    })
}

fn wait(ids: &[&str], timeout: Duration) -> Wait {
    Wait {
        session_ids: Some(ids.iter().map(|id| id.to_string()).collect()),
        timeout,
        mode: WaitMode::All,
    }
}

async fn wait_on(s: &Setup, lead: &str, child: &str, timeout: Duration) -> WaitAnswer {
    s.workbench
        .wait_children(lead, wait(&[child], timeout))
        .await
        .unwrap_or_else(|e| panic!("{e}"))
}

/// A Full access lead in a `slow` turn and its Claude child in a `relay` turn.
async fn lead_and_child(s: &Setup) -> (ThreadSummary, ThreadSummary) {
    let lead = root_at_work(
        s,
        NewThread {
            permission_mode: PermissionMode::BypassPermissions,
            ..new_root(&s.project, "slow Lead")
        },
    )
    .await;
    let child = start(s, &lead.id, SessionAgent::Claude, "Runner", "relay Build").await;
    wait_for(&s.workbench, &child.id, |events| {
        events.iter().any(|e| matches!(e.event, WbEvent::TurnStart { .. }))
    })
    .await;
    (lead, child)
}

/// The child's turn is over and no result went to the lead: it is at work in the background.
async fn assert_held(s: &Setup, lead: &str, child: &str) {
    until("the child shows as at work in the background", || {
        shown(s, child).is_some_and(|summary| summary.in_background)
    })
    .await;
    assert!(!has_result(&s.workbench, lead, child), "no result is owed yet");
    let answer = wait_on(s, lead, child, Duration::from_secs(1)).await;
    assert!(answer.timed_out && answer.results.is_empty(), "{answer:?}");
    assert!(
        answer.running.iter().any(|r| r.session_id == child && r.background),
        "{answer:?}"
    );
}

fn gate(s: &Setup) -> std::path::PathBuf {
    s.root.join("gate")
}

async fn watched_gate(s: &Setup, child: &str, request: &str, gate: &Path) -> String {
    run_watched(&s.workbench, child, request, &gated(gate, "exit 0")).await
}

/// The sequence this fix is for: the child ends its turn on a watched command, and the notice wakes it.
#[tokio::test]
async fn the_turn_a_watch_notice_starts_delivers_the_result() {
    let s = linked_setup("wake-result");
    let (lead, child) = lead_and_child(&s).await;
    let gate = gate(&s);
    let command = watched_gate(&s, &child.id, "w1", &gate).await;
    end_relay(&s, &child.id).await;
    let first_end = last_end(&s, &child.id);

    assert_held(&s, &lead.id, &child.id).await;

    open(&gate);
    wait_command_ended(&s.workbench, &child.id, &command).await;
    let events = wait_for(&s.workbench, &child.id, |e| turn_ends(e).len() == 2).await;
    assert_eq!(watch_notices(&events).len(), 1);

    let answer = wait_on(&s, &lead.id, &child.id, Duration::from_secs(20)).await;
    assert_eq!(answer.results.len(), 1, "{answer:?}");
    let second_end = last_end(&s, &child.id);
    assert_ne!(first_end, second_end);
    assert_eq!(answer.results[0].seq, second_end, "the result is the notice's turn");
    // The stand-in answers the notice's turn as the session's second message.
    assert!(
        answer.results[0].last_message.contains("Message 2"),
        "{:?}",
        answer.results[0].last_message
    );
    until("the child no longer shows as working", || {
        shown(&s, &child.id).is_some_and(|summary| !summary.in_background)
    })
    .await;
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// With the wake-up limit spent, no notice will come, so the turn's end is the result.
#[tokio::test]
async fn a_spent_wake_up_limit_delivers_at_the_turn_end() {
    let s = linked_setup_with(
        "wake-limit",
        WatchNoticeLimit::try_from(Some(1)).unwrap_or_else(|e| panic!("{e}")),
    );
    let (lead, child) = lead_and_child(&s).await;
    // The only notice the session may get goes out now.
    marker(&s.workbench, &child.id, "spend").await;
    watched_gate(&s, &child.id, "w1", &gate(&s)).await;
    end_relay(&s, &child.id).await;

    let answer = wait_on(&s, &lead.id, &child.id, Duration::from_secs(20)).await;
    assert_eq!(answer.results.len(), 1, "{answer:?}");
    assert_eq!(answer.results[0].seq, last_end(&s, &child.id));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A command the agent read to its end sends no notice, so the turn's end is the result.
#[tokio::test]
async fn a_command_read_to_its_exit_delivers_at_the_turn_end() {
    let s = linked_setup("wake-read");
    let (lead, child) = lead_and_child(&s).await;
    let command = run_watched(&s.workbench, &child.id, "w1", "printf done").await;
    loop {
        let read = s
            .workbench
            .terminal(&child.id, "read", json!({"id": command, "wait_ms": 5000}), false)
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        if !read["terminal"]["exitCode"].is_null() {
            break;
        }
    }
    end_relay(&s, &child.id).await;

    let answer = wait_on(&s, &lead.id, &child.id, Duration::from_secs(20)).await;
    assert_eq!(answer.results.len(), 1, "{answer:?}");
    let events = s.workbench.events(&child.id, 0).unwrap_or_default();
    assert!(
        watch_notices(&events).is_empty(),
        "no notice for a command the agent read"
    );
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The lead stops the waiting child: its result is delivered and nothing hangs, though the command still runs.
#[tokio::test]
async fn stopping_a_child_held_for_a_notice_delivers_its_result() {
    let s = linked_setup("wake-stop");
    let (lead, child) = lead_and_child(&s).await;
    watched_gate(&s, &child.id, "w1", &gate(&s)).await;
    end_relay(&s, &child.id).await;
    assert_held(&s, &lead.id, &child.id).await;

    assert_eq!(s.workbench.stop_child(&lead.id, &child.id).ok(), Some(true));
    until_stopped(&s.workbench, &child.id).await;
    let answer = wait_on(&s, &lead.id, &child.id, Duration::from_secs(20)).await;
    assert_eq!(answer.results.len(), 1, "{answer:?}");
    assert!(answer.running.is_empty(), "{answer:?}");
    open(&gate(&s));
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

fn last_end(s: &Setup, id: &str) -> i64 {
    turn_end_seqs(&s.workbench.events(id, 0).unwrap_or_default())
        .pop()
        .unwrap_or_else(|| panic!("{id} ended no turn"))
}
