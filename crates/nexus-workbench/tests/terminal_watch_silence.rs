//! A watched command that prints nothing for a while may be hung: its session hears it once, and the notice takes a
//! wake-up slot only when the session's budget has room.

use crate::support;

use std::time::Duration;

use nexus_workbench::event::{SilentNotice, StoredEvent, WbEvent};
use nexus_workbench::terminal::silent_notice;
use support::watch::*;
use support::*;

fn silence_rows(events: &[StoredEvent]) -> Vec<(String, SilentNotice)> {
    events
        .iter()
        .filter_map(|e| match &e.event {
            WbEvent::Notice { text, .. } => Some((text.clone(), silent_notice(&e.event)?)),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_silent_watched_command_is_named_once() {
    let s = setup_terminal("watch-silence");
    let session = idle_session(&s).await;
    let gate = s.root.join("never");
    let quiet = format!("printf 'Continue? [y/N] '; {}", gated(&gate, "exit 0"));
    let command = run_watched(&s.workbench, &session.id, "quiet", &quiet).await;
    let loud = run_watched(
        &s.workbench,
        &session.id,
        "loud",
        "while :; do echo tick; sleep 0.02; done",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(400)).await;

    s.workbench.sweep_hung_watches(Duration::from_millis(300));
    let events = wait_for(&s.workbench, &session.id, |e| !silence_rows(e).is_empty()).await;
    let rows = silence_rows(&events);
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (text, notice) = &rows[0];
    assert_eq!(notice.id, command, "a command that prints is not hung: {loud}");
    assert_eq!(notice.last.as_deref(), Some("Continue? [y/N]"));
    assert!(notice.delivered);
    assert!(text.contains("It may be waiting for input."), "{text}");

    // Named once: a later sweep says nothing more about it.
    tokio::time::sleep(Duration::from_millis(400)).await;
    s.workbench.sweep_hung_watches(Duration::from_millis(300));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let events = s.workbench.events(&session.id, 0).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(silence_rows(&events).len(), 1);

    open(&gate);
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
