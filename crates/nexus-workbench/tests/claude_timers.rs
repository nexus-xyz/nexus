//! Repeating timers Claude Code sets for itself (`CronCreate`): they rest once the agent's process ends, and the log says
//! so.

use crate::support;

use std::time::Duration;

use nexus_workbench::Config;
use nexus_workbench::event::WbEvent;
use support::*;

/// How often the session's log says that a repeating timer rests.
fn said(s: &Setup, id: &str) -> usize {
    let events = s.workbench.events(id, 0).unwrap_or_default();
    let rests = |event: &WbEvent| matches!(event, WbEvent::Notice { text, .. } if text.starts_with("The agent has a repeating timer."));
    events.iter().filter(|stored| rests(&stored.event)).count()
}

/// A timer does not hold the agent: the idle reaper stops it. The line comes with the run that set the timer, once.
#[tokio::test]
async fn an_idle_stop_says_that_a_repeating_timer_rests() {
    let s = setup_with("timer-idle", bounded(), false, |config| Config {
        idle_after: Duration::from_millis(50),
        ..config
    });
    let id = root(&s, new_root(&s.project, "repeating-timer")).await.id;
    assert_eq!(said(&s, &id), 0, "the agent still runs");
    for turns in [1, 2] {
        tokio::time::sleep(Duration::from_millis(100)).await;
        s.workbench.reap_idle();
        until_stopped(&s.workbench, &id).await;
        assert_eq!(said(&s, &id), 1, "after run {turns}");
        if turns == 1 {
            s.workbench.send(&id, "hello").await.expect("send");
            wait_for(&s.workbench, &id, |events| turn_ends(events).len() == 2).await;
        }
    }
    let _ = std::fs::remove_dir_all(&s.root);
}

/// After an update the cut turn goes on by itself, and its timers with it. When nothing resumes it, they rest.
#[tokio::test]
async fn a_cut_turn_that_goes_on_by_itself_leaves_no_timer_resting() {
    for goes_on in [true, false] {
        let s = setup_with(&format!("timer-cut-{goes_on}"), bounded(), false, |config| Config {
            resume_cut_turns: goes_on,
            ..config
        });
        let id = root(&s, new_root(&s.project, "repeating-timer")).await.id;
        s.workbench.send(&id, "slow work").await.expect("send");
        // The agent has the message: a stop before that cuts no work of it.
        wait_for(&s.workbench, &id, |events| {
            let read = events.iter().filter(|e| matches!(e.event, WbEvent::Read { .. }));
            read.count() == 2
        })
        .await;
        s.workbench.shutdown().await;
        assert_eq!(said(&s, &id), usize::from(!goes_on), "goes on: {goes_on}");
        let _ = std::fs::remove_dir_all(&s.root);
    }
}
