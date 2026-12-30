//! Watched commands Nexus closed on: the next start ends them `interrupted`, and their sessions hear it. A subsession's
//! agent is started with the notice; any other session's transcript says it, and its agent hears it next time.

use crate::support;

use nexus_workbench::event::{PermissionMode, SessionAgent, WbEvent};
use nexus_workbench::{Config, NewThread, Workbench};
use serde_json::json;
use support::watch::*;
use support::*;

const RESTARTED: &str = "ended when Nexus restarted";

/// The workbench over the same store after a restart, with the shared terminal.
fn restart(s: &Setup) -> Workbench {
    restart_in(s, "gw|org")
}

/// As [`restart`], signed in to the organization of `scope`.
fn restart_in(s: &Setup, scope: &str) -> Workbench {
    let store =
        nexus_workbench::store::Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: scope.into(),
        worktrees: Some(s.root.join("worktrees")),
        orchestration: bounded(),
        terminal: true,
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    Workbench::new(store, s.host.clone(), config).unwrap_or_else(|e| panic!("{e}"))
}

async fn status_of(wb: &Workbench, thread: &str, id: &str) -> String {
    let listed = wb
        .terminal(thread, "list", json!({}), true)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    listed
        .as_array()
        .and_then(|rows| rows.iter().find(|row| row["id"] == id))
        .and_then(|row| row["status"].as_str())
        .unwrap_or_default()
        .to_string()
}

fn restart_rows(events: &[nexus_workbench::event::StoredEvent]) -> usize {
    events
        .iter()
        .filter(|e| matches!(&e.event, WbEvent::Notice { text, .. } if text.contains(RESTARTED)))
        .count()
}

#[tokio::test]
async fn a_watched_command_nexus_closed_on_ends_interrupted_and_the_session_is_told() {
    let s = setup_terminal("watch-restart-root");
    let session = idle_session(&s).await;
    let gate = s.root.join("never");
    let command = run_watched(&s.workbench, &session.id, "w1", &gated(&gate, "exit 0")).await;
    let plain = s
        .workbench
        .terminal(
            &session.id,
            "run",
            json!({"command": gated(&gate, "exit 0"), "request_id": "plain"}),
            false,
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let plain = plain["id"].as_str().unwrap_or_default().to_string();
    s.workbench.shutdown().await;

    let reopened = restart(&s);
    assert_eq!(status_of(&reopened, &session.id, &command).await, "interrupted");
    let events = reopened.events(&session.id, 0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(restart_rows(&events), 1, "one row, for the watched command only");
    let row = events
        .iter()
        .find_map(|e| match &e.event {
            WbEvent::Notice { text, .. } if text.contains(RESTARTED) => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default();
    assert!(row.contains(&command) && !row.contains(&plain), "{row}");

    // A second start says nothing more: the command was told once.
    reopened.shutdown().await;
    let again = restart(&s);
    let events = again.events(&session.id, 0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(restart_rows(&events), 1);
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The agent hears of it with the session's next message, also when Nexus restarts again before that message.
#[tokio::test]
async fn a_second_restart_keeps_the_notice_for_the_next_message() {
    let s = setup_terminal("watch-restart-twice");
    let session = idle_session(&s).await;
    let gate = s.root.join("never");
    let command = run_watched(&s.workbench, &session.id, "w1", &gated(&gate, "exit 0")).await;
    s.workbench.shutdown().await;
    restart(&s).shutdown().await;

    let again = restart(&s);
    let native = nexus_workbench::store::Store::open(&s.root.join("workbench.sqlite3"))
        .and_then(|store| store.thread(&session.id))
        .expect("store")
        .expect("the session")
        .native_id;
    for (message, turns) in [("Go on", 2), ("And then", 3)] {
        again.send(&session.id, message).await.expect("sent");
        wait_for(&again, &session.id, |events| turn_ends(events).len() == turns).await;
        let heard = std::fs::read_to_string(s.host.memory.join(format!("{native}.prompts"))).expect("prompts");
        assert_eq!(heard.matches(RESTARTED).count(), 1, "after {message}: {heard}");
        assert!(heard.contains(&command) && heard.contains(message), "{heard}");
    }
    assert_eq!(restart_rows(&again.events(&session.id, 0).expect("events")), 1);
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// The app's background service starts with no sign-in, and the app signs it in after that.
#[tokio::test]
async fn a_session_is_told_when_the_service_is_signed_in_after_the_restart() {
    let s = setup_terminal("watch-restart-sign-in");
    let session = idle_session(&s).await;
    let gate = s.root.join("never");
    let command = run_watched(&s.workbench, &session.id, "w1", &gated(&gate, "exit 0")).await;
    s.workbench.shutdown().await;

    let reopened = restart_in(&s, "|");
    let rows = || restart_rows(&reopened.events(&session.id, 0).unwrap_or_default());
    assert_eq!(rows(), 0, "nobody is signed in");
    reopened.set_scope("gw|org");
    reopened.resume_cut_turns();
    let events = reopened.events(&session.id, 0).expect("events");
    assert_eq!(restart_rows(&events), 1);
    assert!(events.iter().any(
        |e| matches!(&e.event, WbEvent::Notice { text, .. } if text.contains(RESTARTED) && text.contains(&command))
    ));
    // The next sign-in says nothing more.
    reopened.resume_cut_turns();
    assert_eq!(rows(), 1);
    reopened.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_subsession_is_started_to_hear_that_its_watched_command_ended_with_nexus() {
    let s = setup_with("watch-restart-child", bounded(), true, |config| Config {
        terminal: true,
        shell: nexus_workbench::process::Shell::sh(),
        ..config
    });
    let lead = root_at_work(
        &s,
        NewThread {
            permission_mode: PermissionMode::BypassPermissions,
            ..new_root(&s.project, "slow Lead")
        },
    )
    .await;
    let child = start(&s, &lead.id, SessionAgent::Claude, "Runner", "relay Build").await;
    wait_for(&s.workbench, &child.id, |events| {
        events.iter().any(|e| matches!(e.event, WbEvent::TurnStart { .. }))
    })
    .await;
    let gate = s.root.join("never");
    let command = run_watched(&s.workbench, &child.id, "w1", &gated(&gate, "exit 0")).await;
    end_relay(&s, &child.id).await;
    let ends = turn_ends(&s.workbench.events(&child.id, 0).unwrap_or_default()).len();
    s.workbench.shutdown().await;

    let reopened = restart(&s);
    let events = wait_for(&reopened, &child.id, |e| {
        let told = e.iter().position(
            |row| matches!(&row.event, WbEvent::Notice { text, .. } if text.contains(RESTARTED) && text.contains(&command)),
        );
        told.is_some_and(|at| e[at..].iter().any(|row| matches!(row.event, WbEvent::TurnEnd { .. })))
    })
    .await;
    assert!(turn_ends(&events).len() > ends, "the child ran a turn on the notice");
    assert_eq!(restart_rows(&events), 1, "one notice says it");
    // Nexus started the turn: no row in anyone's name says it, so the transcript shows no message nobody wrote.
    assert!(
        !events
            .iter()
            .any(|e| matches!(&e.event, WbEvent::User { text, .. } if text.contains(RESTARTED))),
        "{events:#?}"
    );
    reopened.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
