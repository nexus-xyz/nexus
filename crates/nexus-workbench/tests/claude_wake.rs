//! A wake-up Claude Code sets for itself (`ScheduleWakeup`), followed by the workbench: the session shows it, the idle
//! reaper spares the agent that holds it, and a run that ends first says the wake-up will not come. An update keeps it:
//! the next Nexus starts the agent at its time.

use crate::support;

use std::time::Duration;

use nexus_workbench::event::{PermissionMode, StoredEvent, WbEvent};
use nexus_workbench::lease::Reserve;
use nexus_workbench::store::Store;
use nexus_workbench::wake::Timing;
use nexus_workbench::{Config, ThreadPatch, Workbench};
use support::*;

fn notices(events: &[StoredEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.event {
            WbEvent::Notice { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn lost(events: &[StoredEvent]) -> Vec<String> {
    notices(events)
        .into_iter()
        .filter(|text| text.starts_with("The wake-up the agent set for "))
        .collect()
}

#[tokio::test]
async fn the_session_shows_the_wake_up_and_a_stop_says_it_will_not_come() {
    let s = setup_with("wake-stop", bounded(), false, |config| config);
    let before = nexus_workbench::now_ms();
    let session = root(&s, new_root(&s.project, "wakeup")).await;
    let wake = session.wake.clone().expect("the session shows its wake-up");
    assert_eq!(wake.reason, "watching CI run");
    let due = wake.at - wake.set_at;
    assert_eq!(due, 600_000, "ten minutes after the call");
    assert!(wake.set_at >= before);
    assert!(lost(&s.workbench.events(&session.id, 0).unwrap_or_default()).is_empty());
    // The idle agent waits on time: the wake-up keeps the computer awake.
    let holds = s.workbench.holds();
    assert!(
        holds.iter().any(|hold| hold.thread == session.id
            && hold.activity == nexus_workbench::awake::Activity::Wakeup
            && hold.title == "watching CI run"),
        "{holds:?}"
    );

    s.workbench.stop(&session.id).unwrap_or_else(|e| panic!("{e}"));
    until_stopped(&s.workbench, &session.id).await;
    assert!(s.workbench.holds().iter().all(|hold| hold.thread != session.id));
    let events = s.workbench.events(&session.id, 0).unwrap_or_default();
    let lost = lost(&events);
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(
        lost[0].ends_with("will not come: the agent was stopped. Send a message to continue."),
        "{}",
        lost[0]
    );
    assert_eq!(thread(&s.workbench, &session.id).wake, None);
    assert_eq!(shown(&s, &session.id).and_then(|summary| summary.wake), None);
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_refused_call_sets_no_wake_up() {
    let s = setup_with("wake-refused", bounded(), false, |config| config);
    let session = root(&s, new_root(&s.project, "wakeup-refused")).await;
    assert_eq!(session.wake, None);
    s.workbench.stop(&session.id).unwrap_or_else(|e| panic!("{e}"));
    until_stopped(&s.workbench, &session.id).await;
    assert!(lost(&s.workbench.events(&session.id, 0).unwrap_or_default()).is_empty());
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A setup whose wake-ups are due `delay` seconds after the call, with no shortest delay, and come within `grace`.
fn timed(name: &str, delay: &str, grace: Duration) -> Setup {
    let s = setup_with(name, bounded(), false, |config| nexus_workbench::Config {
        wake_timing: nexus_workbench::wake::Timing {
            delays: (Duration::ZERO, Duration::from_secs(3600)),
            grace,
            ..Timing::default()
        },
        ..config
    });
    s.host
        .extra
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert("FAKE_CLAUDE_WAKE_SECONDS".into(), delay.into());
    s
}

/// Its time and grace passed and the agent began no turn: the log says it did not come, once, and the session is
/// shown again without it, with a reply to read. The agent keeps running: the person's next message reaches it.
#[tokio::test]
async fn a_wake_up_that_does_not_come_is_reported_once() {
    let s = timed("wake-missed", "0.2", Duration::from_millis(300));
    let session = root(&s, new_root(&s.project, "wakeup")).await;
    assert!(session.wake.is_some());
    let events = wait_for(&s.workbench, &session.id, |events| !lost(events).is_empty()).await;
    let lost_now = lost(&events);
    assert_eq!(lost_now.len(), 1, "{lost_now:?}");
    assert!(
        lost_now[0].ends_with(" did not come. Send a message to continue."),
        "{}",
        lost_now[0]
    );
    until("the session is shown without its wake-up", || {
        shown(&s, &session.id).is_some_and(|summary| summary.wake.is_none() && summary.updated_at > session.updated_at)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(lost(&s.workbench.events(&session.id, 0).unwrap_or_default()).len(), 1);
    assert!(s.workbench.is_live(&session.id));
    s.workbench.stop(&session.id).unwrap_or_else(|e| panic!("{e}"));
    until_stopped(&s.workbench, &session.id).await;
    let events = s.workbench.events(&session.id, 0).unwrap_or_default();
    assert_eq!(lost(&events).len(), 1, "a stop after the miss says nothing more");
    let _ = std::fs::remove_dir_all(&s.root);
}

/// A turn the agent begins on its own at its wake-up's time is the wake-up: it is no longer shown, and nothing says
/// it was lost. One it begins long before is some other turn, and the wake-up stays.
#[tokio::test]
async fn an_own_turn_at_the_time_is_the_wake_up_and_an_early_one_is_not() {
    for (delay, fired) in [("0.1", true), ("600", false)] {
        let s = timed(&format!("wake-fired-{fired}"), delay, Duration::from_secs(60));
        let session = root(&s, new_root(&s.project, "wakeup autoturn")).await;
        assert!(session.wake.is_some());
        tokio::time::sleep(Duration::from_millis(200)).await;
        let native = nexus_workbench::store::Store::open(&s.root.join("workbench.sqlite3"))
            .unwrap_or_else(|e| panic!("{e}"))
            .thread(&session.id)
            .unwrap_or_else(|e| panic!("{e}"))
            .unwrap_or_else(|| panic!("no session"))
            .native_id;
        trigger(&s, &format!("automatic-{native}"));
        wait_for(&s.workbench, &session.id, |events| {
            events
                .iter()
                .filter(|e| matches!(e.event, WbEvent::TurnStart { .. }))
                .count()
                == 2
        })
        .await;
        trigger(&s, &format!("finish-automatic-{native}"));
        wait_for(&s.workbench, &session.id, |events| turn_ends(events).len() == 2).await;
        assert_eq!(thread(&s.workbench, &session.id).wake.is_none(), fired, "delay {delay}");
        s.workbench.stop(&session.id).unwrap_or_else(|e| panic!("{e}"));
        until_stopped(&s.workbench, &session.id).await;
        let lost = lost(&s.workbench.events(&session.id, 0).unwrap_or_default());
        assert_eq!(lost.len(), usize::from(!fired), "delay {delay}: {lost:?}");
        let _ = std::fs::remove_dir_all(&s.root);
    }
}

/// The wake-up lives in the agent's process: stopping an idle agent would cancel it. Without one, the same agent is
/// stopped.
#[tokio::test]
async fn the_idle_reaper_spares_an_agent_waiting_on_its_wake_up() {
    for (text, spared) in [("wakeup", true), ("hello", false)] {
        let s = setup_with(&format!("wake-idle-{spared}"), bounded(), false, |config| {
            nexus_workbench::Config {
                idle_after: Duration::from_millis(50),
                ..config
            }
        });
        let session = root(&s, new_root(&s.project, text)).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        s.workbench.reap_idle();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(s.workbench.is_live(&session.id), spared, "{text}");
        if spared {
            s.workbench.stop(&session.id).unwrap_or_else(|e| panic!("{e}"));
        }
        until_stopped(&s.workbench, &session.id).await;
        let _ = std::fs::remove_dir_all(&s.root);
    }
}

/// How a Nexus that is updated, or was, takes its wake-ups: with no shortest delay, and at most `late` past their time.
fn updated(config: Config, late: Duration) -> Config {
    Config {
        resume_cut_turns: true,
        wake_timing: Timing {
            delays: (Duration::ZERO, Duration::from_secs(3600)),
            late,
            ..Timing::default()
        },
        ..config
    }
}

/// A session of `updated`'s, whose agent is idle and set a wake-up `delay` seconds on.
async fn waiting(name: &str, delay: &str) -> (Setup, String) {
    let s = setup_with(name, bounded(), false, |config| updated(config, HOUR));
    let set = |name: &str, value: &str| {
        let mut extra = s.host.extra.lock().unwrap_or_else(|p| p.into_inner());
        extra.insert(name.into(), value.into());
    };
    set("FAKE_CLAUDE_WAKE_SECONDS", delay);
    let session = root(&s, new_root(&s.project, "wakeup")).await;
    assert!(session.wake.is_some());
    (s, session.id)
}

const HOUR: Duration = Duration::from_secs(3600);

/// The app replaces the service: it reserves it, then stops it.
async fn update(workbench: &Workbench) {
    workbench.reserve(Reserve::Update).unwrap_or_else(|e| panic!("{e}"));
    workbench.shutdown().await;
}

/// The next Nexus on the same sessions.
fn next(s: &Setup, late: Duration) -> Workbench {
    let store = Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: "gw|org".into(),
        worktrees: Some(s.root.join("worktrees")),
        shell: nexus_workbench::process::Shell::sh(),
        ..Config::default()
    };
    Workbench::new(store, s.host.clone(), updated(config, late)).unwrap_or_else(|e| panic!("{e}"))
}

fn turns(workbench: &Workbench, id: &str) -> usize {
    let events = workbench.events(id, 0).unwrap_or_default();
    let started = events.iter().filter(|e| matches!(e.event, WbEvent::TurnStart { .. }));
    started.count()
}

/// A loop sets a wake-up in each turn: an update that waited for them would never come. It does not lose them either.
#[tokio::test]
async fn an_update_does_not_wait_for_a_wake_up_and_the_next_nexus_starts_it_once() {
    let (s, id) = waiting("wake-update", "3").await;
    let set = thread(&s.workbench, &id).wake;
    assert!(s.workbench.reserve(Reserve::Sleep).is_err(), "it still holds a sleep");
    assert!(s.workbench.update_restart_sessions().expect("sessions").is_empty());
    update(&s.workbench).await;
    let stopped = s.workbench.events(&id, 0).unwrap_or_default();
    assert!(lost(&stopped).is_empty(), "{stopped:?}");
    assert!(
        notices(&stopped)
            .iter()
            .any(|text| text.ends_with(" comes after the update."))
    );

    // The next one shows it, and stays up and awake for it.
    let again = next(&s, HOUR);
    assert_eq!(thread(&again, &id).wake, set);
    assert!(again.lease().held());
    let events = wait_for(&again, &id, |events| turn_ends(events).len() == 2).await;
    let due = set.expect("a wake-up").at;
    let began = events
        .iter()
        .rfind(|e| matches!(e.event, WbEvent::TurnStart { .. }))
        .expect("its turn");
    assert!(began.at >= due, "it came {} ms early", due - began.at);
    until("the session shows no wake-up", || thread(&again, &id).wake.is_none()).await;
    // The agent got the prompt it asked for, with the session's own mode, and no row says that the person wrote it.
    let native = Store::open(&s.root.join("workbench.sqlite3"))
        .and_then(|store| store.thread(&id))
        .expect("store")
        .expect("the session")
        .native_id;
    let heard = std::fs::read_to_string(s.root.join("memory").join(format!("{native}.prompts"))).expect("prompts");
    let heard: Vec<_> = heard.lines().collect();
    assert_eq!((heard.len(), heard.last()), (2, Some(&"check CI")), "{heard:?}");
    let said = events.iter().filter(|e| matches!(e.event, WbEvent::User { .. }));
    assert_eq!(said.count(), 1);
    let modes: Vec<_> = {
        let launches = s.host.launches.lock().unwrap_or_else(|p| p.into_inner());
        let mode = |args: &[String]| {
            let at = args.iter().position(|arg| arg == "--permission-mode")?;
            args.get(at + 1).cloned()
        };
        launches.iter().map(|launch| mode(&launch.args)).collect()
    };
    assert_eq!(modes.len(), 2);
    assert_eq!(modes[0], modes[1]);
    assert_eq!(thread(&again, &id).permission_mode, PermissionMode::AcceptEdits);

    // A second update after it came starts nothing again.
    update(&again).await;
    let third = next(&s, HOUR);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(turns(&third, &id), 2);
    third.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

#[tokio::test]
async fn a_kept_wake_up_whose_time_is_long_past_starts_nothing() {
    let (s, id) = waiting("wake-late", "0.1").await;
    update(&s.workbench).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let again = next(&s, Duration::from_millis(100));
    let events = wait_for(&again, &id, |events| !lost(events).is_empty()).await;
    assert!(
        lost(&events)[0].contains(" did not come: its time was too long ago."),
        "{events:?}"
    );
    assert_eq!(turns(&again, &id), 1);
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// What the person does after the update goes before the wake-up, and a plain quit loses it as it did before.
#[tokio::test]
async fn a_message_a_stop_an_archive_and_a_quit_end_a_kept_wake_up() {
    #[derive(Debug)]
    enum Act {
        Writes,
        Stops,
        Archives,
        Quits,
    }
    let cases = [
        (Act::Writes, ": a message came first."),
        (Act::Stops, ": the agent was stopped. Send a message to continue."),
        (Act::Archives, ": the session was archived or settled."),
        (Act::Quits, ": Nexus quit. Send a message to continue."),
    ];
    let runs = cases.map(|(act, why)| async move {
        let (s, id) = waiting(&format!("wake-kept-{act:?}"), "600").await;
        update(&s.workbench).await;
        let again = next(&s, HOUR);
        assert!(thread(&again, &id).wake.is_some());
        match act {
            Act::Writes => again.send(&id, "hello").await.expect("send"),
            Act::Stops => again.stop(&id).expect("stop"),
            Act::Archives => {
                let archived = ThreadPatch {
                    archived: Some(true),
                    ..ThreadPatch::default()
                };
                again.update(&id, archived).map(drop).expect("archive");
            }
            Act::Quits => again.shutdown().await,
        }
        let events = wait_for(&again, &id, |events| !lost(events).is_empty()).await;
        let lost = lost(&events);
        assert_eq!(lost.len(), 1, "{lost:?}");
        assert!(lost[0].ends_with(why), "{act:?}: {}", lost[0]);
        until("the session shows no wake-up", || {
            shown(&s, &id).is_some_and(|summary| summary.wake.is_none())
        })
        .await;
        again.shutdown().await;
        let _ = std::fs::remove_dir_all(&s.root);
    });
    futures::future::join_all(runs).await;
}
