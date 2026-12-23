//! Shared commands with real processes, as an app follows and changes them.

use nexus_protocol::terminals::TerminalChange;
use serde_json::{Value, json};

use super::*;
use crate::terminal::pager_tests::workbench;

const SESSION: &str = "pager";

/// What the command prints until `done` says it is enough, or until it ends: the text, the cursor after it, and the
/// exit code when it ended.
async fn read(follow: &mut Follow, mut after: u64, done: &str) -> (String, u64, Option<Option<i32>>) {
    let mut text = String::new();
    loop {
        match follow.next(after, 1024) {
            Next::Output { at, bytes, .. } => {
                after = at + bytes.len() as u64;
                text.push_str(&String::from_utf8_lossy(&bytes));
                if text.contains(done) {
                    return (text, after, None);
                }
            }
            Next::Exit(code) => return (text, after, Some(code)),
            Next::Nothing => {
                let wait = std::time::Duration::from_secs(20);
                let moved = tokio::time::timeout(wait, follow.moved()).await;
                moved.expect("the command prints or ends");
            }
        }
    }
}

async fn agent_reads(wb: &Workbench, id: &str) -> Value {
    let args = json!({"id": id, "after": 0});
    let read = wb.terminal(SESSION, "read", args, false).await;
    read.expect("the agent's read")
}

#[tokio::test]
async fn the_person_types_in_a_shared_command_and_sees_its_end() {
    let wb = workbench("default");
    let command = "stty size; read line; echo \"got $line\"; exit 3";
    let opened = wb
        .open_command(SESSION, (90, 20), Some(command))
        .await
        .expect("it runs");
    assert_eq!((opened.cols, opened.rows, opened.background), (90, 20, true));
    let mut follow = wb.follow_command(SESSION, &opened.id).expect("a follow");
    let (size, after, _) = read(&mut follow, 0, "\n").await;
    assert_eq!(size.trim(), "20 90");
    wb.write_command(SESSION, &opened.id, b"hello\r").expect("typed");
    let (text, _, exit) = read(&mut follow, after, "\0").await;
    assert!(text.contains("got hello"), "{text}");
    assert_eq!(exit, Some(Some(3)));
    let ended = wb.session_command(SESSION, &opened.id).expect("the command");
    assert_eq!((ended.state, ended.exit_code), (TerminalState::Failed, Some(3)));
    assert_eq!(wb.write_command(SESSION, &opened.id, b"x"), Err(Refusal::Ended));
}

#[tokio::test]
async fn the_agent_never_reads_what_a_command_printed_while_it_was_private() {
    let wb = workbench("default");
    let command = "echo a-secret; read line; echo in-the-open; read line";
    let opened = wb
        .open_command(SESSION, (80, 24), Some(command))
        .await
        .expect("it runs");
    let id = opened.id.as_str();
    let change = |change: TerminalChange| wb.change_command(SESSION, id, change);
    change(TerminalChange::Hide).await.expect("hidden");
    let mut follow = wb.follow_command(SESSION, id).expect("a follow");
    // The word can come before the hiding, which forgets it.
    if follow.head() == 0 {
        read(&mut follow, 0, "a-secret").await;
    }
    let shared = change(TerminalChange::Share { result: None }).await.expect("shared");
    assert!(!shared.private);
    let after = follow.head();
    wb.write_command(SESSION, id, b"\r").expect("typed");
    read(&mut follow, after, "in-the-open").await;
    let seen = agent_reads(&wb, id).await;
    let output = seen["output"].as_str().expect("output");
    assert!(output.contains("in-the-open") && !output.contains("a-secret"), "{seen}");
    wb.close_command(SESSION, id).await.expect("closed");
    assert_eq!(wb.session_command(SESSION, id), Err(Refusal::Gone));
}

#[tokio::test]
async fn a_command_the_agents_own_tools_ran_is_only_a_record() {
    let wb = workbench("default");
    let opened = wb.open_command(SESSION, (80, 24), Some("true")).await.expect("it runs");
    let mut info = wb.shared_command(SESSION, &opened.id).expect("the command").info();
    info.route = "externalObserved".into();
    info.status = "providerPending".into();
    info.bypass_reason = Some("Its own shell.".into());
    info.reason = info.bypass_reason.clone();
    let shown = terminal(&info, SIZE, 0);
    assert!(shown.record);
    assert_eq!((shown.state, shown.reason), (TerminalState::Running, None));
    assert_eq!(shown.bypass.as_deref(), Some("Its own shell."));
}
