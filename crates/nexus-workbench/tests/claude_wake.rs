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
    waiting_to(name, delay, "check CI").await
}

/// As [`waiting`], with what the wake-up is to say.
async fn waiting_to(name: &str, delay: &str, prompt: &str) -> (Setup, String) {
    let s = setup_with(name, bounded(), false, |config| updated(config, HOUR));
    let set = |name: &str, value: &str| {
        let mut extra = s.host.extra.lock().unwrap_or_else(|p| p.into_inner());
        extra.insert(name.into(), value.into());
    };
    set("FAKE_CLAUDE_WAKE_SECONDS", delay);
    set("FAKE_CLAUDE_WAKE_PROMPT", prompt);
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
    next_in(s, "gw|org", late)
}

/// As [`next`], signed in to the organization of `scope`.
fn next_in(s: &Setup, scope: &str, late: Duration) -> Workbench {
    let store = Store::open(&s.root.join("workbench.sqlite3")).unwrap_or_else(|e| panic!("{e}"));
    let config = Config {
        scope: scope.into(),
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

/// What the session's agent was told, message by message.
fn heard(s: &Setup, id: &str) -> Vec<String> {
    let native = Store::open(&s.root.join("workbench.sqlite3"))
        .and_then(|store| store.thread(id))
        .expect("store")
        .expect("the session")
        .native_id;
    let prompts = s.root.join("memory").join(format!("{native}.prompts"));
    let prompts = std::fs::read_to_string(prompts).expect("prompts");
    prompts.lines().map(str::to_owned).collect()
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
    let heard = heard(&s, &id);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert_eq!(heard[1], "check CI");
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

/// Nexus is killed, or the computer loses power, while the idle agent waits: no run's end says that the wake-up is
/// lost. The next Nexus says it, once.
#[tokio::test]
async fn a_wake_up_lost_in_a_crash_is_reported_once() {
    let (s, id) = waiting("wake-crash", "600").await;
    // The store as it is at that moment, for the Nexus after it.
    let after = s.root.join("after");
    std::fs::create_dir_all(&after).expect("folder");
    for part in ["workbench.sqlite3", "workbench.sqlite3-wal"] {
        std::fs::copy(s.root.join(part), after.join(part)).expect("the store at that moment");
    }
    let start = || {
        let store = Store::open(&after.join("workbench.sqlite3")).expect("store");
        let config = Config {
            scope: "gw|org".into(),
            worktrees: Some(s.root.join("worktrees")),
            shell: nexus_workbench::process::Shell::sh(),
            ..Config::default()
        };
        Workbench::new(store, s.host.clone(), updated(config, HOUR)).expect("start again")
    };
    for run in ["the next start", "the start after it"] {
        let again = start();
        let lost = lost(&again.events(&id, 0).expect("events"));
        assert_eq!(lost.len(), 1, "{run}: {lost:?}");
        assert!(
            lost[0].ends_with("will not come: the agent's process ended. Send a message to continue."),
            "{}",
            lost[0]
        );
        assert_eq!(thread(&again, &id).wake, None);
        assert_eq!(turns(&again, &id), 1, "it starts nothing");
        again.shutdown().await;
    }
    s.workbench.shutdown().await;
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

/// The machine shuts down under the host, as a cloud machine that sleeps does: the line for the lost wake-up says so,
/// and not that Nexus quit. So it is for an idle agent's wake-up, and for one kept over an update.
#[tokio::test]
async fn a_wake_up_lost_when_the_machine_stops_says_so() {
    for kept in [false, true] {
        let (s, id) = waiting(&format!("wake-machine-stop-{kept}"), "600").await;
        let workbench = if kept {
            update(&s.workbench).await;
            next(&s, HOUR)
        } else {
            s.workbench.clone()
        };
        assert!(thread(&workbench, &id).wake.is_some());
        workbench.shutdown_machine().await;
        let events = wait_for(&workbench, &id, |events| !lost(events).is_empty()).await;
        let lost = lost(&events);
        assert_eq!(lost.len(), 1, "{lost:?}");
        assert!(
            lost[0].ends_with(": this machine shut down. Send a message to continue."),
            "kept: {kept}: {}",
            lost[0]
        );
        let _ = std::fs::remove_dir_all(&s.root);
    }
}

/// Someone else who uses the computer starts nothing in the session. Its own person gets the wake-up when they are
/// back, or a line that says it did not come.
#[tokio::test]
async fn a_kept_wake_up_waits_for_its_own_person_and_organization() {
    #[derive(Debug, Clone, Copy)]
    enum Else {
        /// Nexus starts in another organization.
        Organization,
        /// The person goes to another organization while the wake-up waits.
        Moves,
        /// Another person of the same organization signs in.
        Person,
    }
    let cases = [Else::Organization, Else::Moves, Else::Person];
    let cases = cases.into_iter().flat_map(|who| [(who, true), (who, false)]);
    let runs = cases.map(|(who, in_time)| async move {
        let (s, id) = waiting(&format!("wake-{who:?}-{in_time}"), "0.5").await;
        let signs_in = |person: &str| {
            *s.host.choice_identity.lock().unwrap_or_else(|p| p.into_inner()) = Some(person.into());
        };
        s.host.person.store(true, std::sync::atomic::Ordering::SeqCst);
        update(&s.workbench).await;
        let late = if in_time { HOUR } else { Duration::from_secs(1) };
        let again = match who {
            Else::Organization => next_in(&s, "gw|other", late),
            Else::Moves => {
                let again = next(&s, late);
                again.set_scope("gw|other");
                again
            }
            Else::Person => {
                signs_in("another-person");
                next(&s, late)
            }
        };
        // Past its time, and past the next look at it.
        tokio::time::sleep(Duration::from_millis(2_600)).await;
        assert_eq!(turns(&again, &id), 1, "{who:?} started it");
        if in_time {
            let events = again.events(&id, 0).unwrap_or_default();
            assert!(lost(&events).is_empty(), "{who:?}: {events:?}");
            // What keeps the computer awake is there for everyone who uses it.
            let claims = serde_json::to_string(again.lease().claims()).expect("claims");
            assert_eq!(
                claims.contains("\"wakeup\""),
                !matches!(who, Else::Organization),
                "{claims}"
            );
            for private in [id.as_str(), "watching CI run", "check CI"] {
                assert!(!claims.contains(private), "{who:?} reads {private:?}: {claims}");
            }
        }

        signs_in("test-person");
        again.set_scope("gw|org");
        again.resume_cut_turns();
        if in_time {
            wait_for(&again, &id, |events| turn_ends(events).len() == 2).await;
        } else {
            let events = wait_for(&again, &id, |events| !lost(events).is_empty()).await;
            let lost = lost(&events);
            assert_eq!(lost.len(), 1, "{who:?}: {lost:?}");
            assert!(
                lost[0].contains(" did not come: its time was too long ago."),
                "{lost:?}"
            );
            assert_eq!(turns(&again, &id), 1);
        }
        again.shutdown().await;
        let _ = std::fs::remove_dir_all(&s.root);
    });
    futures::future::join_all(runs).await;
}

/// Another session's message can start the agent before the wake-up comes. The agent that runs gets a prompt like
/// `/review` as its message, and the log does not say that the person ran that command.
#[tokio::test]
async fn a_slash_command_reaches_the_running_agent_and_is_not_the_persons() {
    const PROMPT: &str = "/review the checks";
    let (s, id) = waiting_to("wake-command", "5", PROMPT).await;
    let peer = root(&s, new_root(&s.project, "Lead")).await.id;
    update(&s.workbench).await;
    let again = next(&s, HOUR);
    let sent = again.message_session(&peer, &id, "Read the summary.").await;
    sent.expect("the message of another session");
    wait_for(&again, &id, |events| turn_ends(events).len() == 2).await;
    assert!(again.is_live(&id));
    let launches = || s.host.launches.lock().unwrap_or_else(|p| p.into_inner()).len();
    let before = launches();

    let events = wait_for(&again, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!(launches(), before, "the agent that ran took it");
    assert_eq!(heard(&s, &id).last().map(String::as_str), Some(PROMPT));
    let said = events
        .iter()
        .filter(|e| matches!(e.event, WbEvent::User { from: None, .. }));
    assert_eq!(said.count(), 1, "{events:?}");
    let told = notices(&events);
    assert!(
        told.iter().any(|text| text.starts_with("The agent goes on now:")),
        "{told:?}"
    );
    again.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}
