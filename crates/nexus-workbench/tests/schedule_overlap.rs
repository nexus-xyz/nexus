//! A schedule's runs stay in bounds: a timed run while a run it started still works is skipped or queued as the
//! schedule says, a run past its time limit is stopped and failed, and the person hears only about the runs that did
//! not run as expected, at most once an hour. Only the turn the schedule started counts: the person's own later turns
//! in that session are never stopped, and never hold a run back. An agent's change to these limits turns an approved
//! schedule off.

use crate::support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_workbench::event::{PermissionMode, SessionAgent, Via};
use nexus_workbench::hooks::{Hooks, Source};
use nexus_workbench::schedules::overlap::{Queued, boot};
use nexus_workbench::schedules::{
    Clock, Overlap, RunStatus, STILL_RUNNING, Schedule, ScheduleInput, ScheduleView, Step, When,
};
use support::*;

const MINUTE: i64 = 60_000;
/// The shortest interval a schedule takes.
const EVERY: u32 = 10;
const EVERY_MS: i64 = EVERY as i64 * MINUTE;
/// A prompt the stand-in works on for a while.
const SLOW: &str = "Build it slow";
/// A prompt the stand-in answers at once.
const QUICK: &str = "Triage the new issues";

/// The notifications the app would show, as (session, body).
#[derive(Default)]
struct Alerts(Mutex<Vec<(Option<String>, String)>>);

impl Alerts {
    fn taken(&self) -> Vec<(Option<String>, String)> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

impl Source for Alerts {
    fn hooks(&self) -> Hooks {
        Hooks::default()
    }

    fn schedule_alert(&self, thread_id: Option<&str>, _title: &str, body: &str) {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((thread_id.map(str::to_string), body.to_string()));
    }
}

/// A workbench whose schedules read `clock`, with the notifications it would show.
fn setup_at(name: &str, clock: &Clock) -> (Setup, Arc<Alerts>) {
    let s = setup_with(name, bounded(), true, |config| nexus_workbench::Config {
        schedule_clock: clock.clone(),
        ..config
    });
    let alerts = Arc::new(Alerts::default());
    s.workbench.set_hooks(alerts.clone());
    (s, alerts)
}

/// A turned-on schedule every [`EVERY`] minutes with `prompt`.
fn input_with(project: &str, prompt: &str, overlap: Overlap, timeout_minutes: Option<u32>) -> ScheduleInput {
    ScheduleInput {
        project_id: project.into(),
        title: Some("Long build".into()),
        prompt: prompt.into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Subscription,
        worktree: false,
        repo: None,
        when: When::Interval { minutes: EVERY },
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap,
        timeout_minutes,
    }
}

/// A schedule whose runs stay busy for a while (the stand-in's `slow`).
fn input(project: &str, overlap: Overlap, timeout_minutes: Option<u32>) -> ScheduleInput {
    input_with(project, SLOW, overlap, timeout_minutes)
}

fn add(s: &Setup, input: ScheduleInput) -> String {
    s.workbench
        .save_schedule(None, input, None)
        .unwrap_or_else(|e| panic!("{e}"))
        .schedule
        .id
}

fn saved(s: &Setup, id: &str) -> Schedule {
    s.workbench
        .schedules()
        .unwrap_or_default()
        .into_iter()
        .map(|view: ScheduleView| view.schedule)
        .find(|schedule| schedule.id == id)
        .unwrap_or_else(|| panic!("no schedule {id}"))
}

async fn busy_until(s: &Setup, thread_id: &str, busy: bool) {
    for _ in 0..400 {
        if thread(&s.workbench, thread_id).status.busy() == busy {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{thread_id} never became {}", if busy { "busy" } else { "idle" });
}

/// Ticks at `at` with the schedules' clock there too, so a run started now is stamped `at`.
async fn tick(s: &Setup, clock: &Clock, at: i64) {
    clock.set(at);
    s.workbench.run_schedules(at).await;
}

/// Ticks at the schedule's first time: its first run starts. Answers the time and the run's session.
async fn first_run(s: &Setup, clock: &Clock, id: &str) -> (i64, String) {
    let due = saved(s, id).next_run_at.unwrap_or_else(|| panic!("no next run"));
    tick(s, clock, due).await;
    let run = saved(s, id).runs.first().cloned().unwrap_or_else(|| panic!("no run"));
    assert_eq!(run.status, RunStatus::Started, "{run:?}");
    (due, run.thread_id.unwrap_or_default())
}

async fn done(s: Setup) {
    s.workbench.shutdown().await;
    let _ = std::fs::remove_dir_all(&s.root);
}

/// Skips are kept with the runs and push old ones out, and the run that still works is still known: every due run
/// is skipped, and the person hears of it once an hour, not every ten minutes.
#[tokio::test]
async fn runs_due_while_the_last_still_works_are_skipped_and_said_once_an_hour() {
    let clock = Clock::fixed(chrono::Utc::now().timestamp_millis());
    let (s, alerts) = setup_at("schedule-overlap-skip", &clock);
    let id = add(&s, input(&s.project, Overlap::Skip, None));
    let (due, running) = first_run(&s, &clock, &id).await;
    busy_until(&s, &running, true).await;
    // A run that starts as expected says nothing.
    assert!(alerts.taken().is_empty());

    tick(&s, &clock, due + EVERY_MS).await;
    let heard = alerts.taken();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0].0.as_deref(), Some(running.as_str()));
    assert!(heard[0].1.contains("still running"), "{heard:?}");
    // Twenty-one more: more than the runs it keeps, all skipped, and said only once an hour.
    for k in 2..=22 {
        tick(&s, &clock, due + k * EVERY_MS).await;
    }
    let after = saved(&s, &id);
    assert_eq!(after.runs.len(), 20);
    assert!(after.runs.iter().all(|run| run.note.as_deref() == Some(STILL_RUNNING)));
    assert_eq!(after.active.len(), 1);
    assert_eq!(s.workbench.threads().unwrap_or_default().len(), 1);
    assert_eq!(after.runs_on_day, 1, "a skip is not counted against the cap");
    // Three hours and a half after the first: one at 1h10, 2h10 and 3h10.
    let heard = alerts.taken();
    assert_eq!(heard.len(), 3, "one an hour: {heard:?}");
    done(s).await;
}

#[tokio::test]
async fn a_queued_schedule_holds_one_run_until_the_last_ends() {
    let clock = Clock::fixed(chrono::Utc::now().timestamp_millis());
    let (s, alerts) = setup_at("schedule-overlap-queue", &clock);
    let id = add(&s, input(&s.project, Overlap::Queue, None));
    let (due, running) = first_run(&s, &clock, &id).await;
    busy_until(&s, &running, true).await;

    // The next time is held, silently: no run yet.
    tick(&s, &clock, due + EVERY_MS).await;
    let held = saved(&s, &id);
    assert_eq!(held.queued.as_ref().map(|queued| queued.slot), Some(due + EVERY_MS));
    assert_eq!(held.runs.len(), 1);
    assert!(alerts.taken().is_empty());
    // One more while one waits: skipped, and said.
    tick(&s, &clock, due + 2 * EVERY_MS).await;
    let held = saved(&s, &id);
    assert_eq!(held.queued.as_ref().map(|queued| queued.slot), Some(due + EVERY_MS));
    assert_eq!(held.runs[0].note.as_deref(), Some(STILL_RUNNING));
    assert_eq!(alerts.taken().len(), 1);

    // The last run ends: the held run starts at the next tick, once.
    s.workbench.stop(&running).unwrap_or_else(|e| panic!("{e}"));
    busy_until(&s, &running, false).await;
    tick(&s, &clock, due + 2 * EVERY_MS + MINUTE).await;
    let after = saved(&s, &id);
    assert_eq!(after.queued, None);
    assert_eq!(after.runs[0].status, RunStatus::Started);
    assert_ne!(after.runs[0].thread_id.as_deref(), Some(running.as_str()));
    assert_eq!(s.workbench.threads().unwrap_or_default().len(), 2);
    assert!(alerts.taken().is_empty());
    done(s).await;
}

/// A run held before the app restarted starts only when the schedule catches up missed runs.
#[test]
fn a_run_queued_before_a_restart_runs_only_when_the_schedule_catches_up() {
    let mut schedule = Schedule::build(
        input("p", Overlap::Queue, None),
        "s_q".into(),
        None,
        None,
        0,
        &chrono::Utc,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let held = |boot: &str| {
        Some(Queued {
            slot: 5 * MINUTE,
            boot: boot.into(),
        })
    };
    schedule.queued = held("an earlier process");
    assert_eq!(
        schedule.clone().tick_while(6 * MINUTE, &chrono::Utc, false),
        Some(Step::Start { slot: 5 * MINUTE })
    );
    schedule.catch_up = false;
    let mut skipping = schedule.clone();
    assert!(matches!(
        skipping.tick_while(6 * MINUTE, &chrono::Utc, false),
        Some(Step::Skip { .. })
    ));
    assert_eq!(skipping.queued, None);
    // Held by this process: it runs whatever the schedule says of missed runs.
    schedule.queued = held(boot());
    assert_eq!(
        schedule.tick_while(6 * MINUTE, &chrono::Utc, false),
        Some(Step::Start { slot: 5 * MINUTE })
    );
}

#[tokio::test]
async fn a_run_past_its_time_limit_is_stopped_and_failed() {
    let clock = Clock::fixed(chrono::Utc::now().timestamp_millis());
    let (s, alerts) = setup_at("schedule-timeout", &clock);
    let id = add(&s, input(&s.project, Overlap::Skip, Some(1)));
    let (due, running) = first_run(&s, &clock, &id).await;
    busy_until(&s, &running, true).await;
    // Not yet.
    tick(&s, &clock, due + MINUTE - 1).await;
    assert_eq!(saved(&s, &id).runs[0].status, RunStatus::Started);
    assert!(alerts.taken().is_empty());

    tick(&s, &clock, due + MINUTE).await;
    let after = saved(&s, &id);
    let run = after.runs[0].clone();
    assert_eq!(run.status, RunStatus::Failed, "{run:?}");
    assert!(
        run.note.as_deref().is_some_and(|note| note.contains("timed out")),
        "{run:?}"
    );
    assert!(after.active.is_empty());
    busy_until(&s, &running, false).await;
    let heard = alerts.taken();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0].0.as_deref(), Some(running.as_str()));
    assert!(heard[0].1.contains("timed out"), "{heard:?}");
    // Stopped once: the next tick finds nothing more to stop.
    tick(&s, &clock, due + 2 * MINUTE).await;
    assert!(alerts.taken().is_empty());
    done(s).await;
}

/// The run ends; the person keeps working in its session long past the time limit. Nothing stops their turn, marks
/// the run failed or holds the next run back.
#[tokio::test]
async fn the_persons_own_turns_after_a_run_are_never_stopped_or_counted() {
    let clock = Clock::fixed(chrono::Utc::now().timestamp_millis());
    let (s, alerts) = setup_at("schedule-overlap-person", &clock);
    let id = add(&s, input_with(&s.project, QUICK, Overlap::Skip, Some(1)));
    let (due, session) = first_run(&s, &clock, &id).await;
    wait_for(&s.workbench, &session, |e| turn_ends(e).len() == 1).await;
    tick(&s, &clock, due + MINUTE / 2).await;
    assert!(saved(&s, &id).active.is_empty(), "the run ended with its first turn");

    s.workbench.send(&session, SLOW).await.unwrap_or_else(|e| panic!("{e}"));
    busy_until(&s, &session, true).await;
    // Past the limit, and at the next time: the person's turn runs on, and the next run starts.
    tick(&s, &clock, due + 5 * MINUTE).await;
    tick(&s, &clock, due + EVERY_MS).await;
    assert!(
        thread(&s.workbench, &session).status.busy(),
        "the person's turn was stopped"
    );
    let after = saved(&s, &id);
    assert_eq!(after.runs.len(), 2, "{:?}", after.runs);
    assert!(
        after.runs.iter().all(|run| run.status == RunStatus::Started),
        "{:?}",
        after.runs
    );
    assert_eq!(s.workbench.threads().unwrap_or_default().len(), 2);
    assert!(alerts.taken().is_empty());
    s.workbench.stop(&session).unwrap_or_else(|e| panic!("{e}"));
    done(s).await;
}

/// A row saved before these limits existed runs as it did (`allow`, no limit); a new schedule skips by default.
#[test]
fn an_older_row_without_the_limits_keeps_running_as_before() {
    let built = Schedule::build(
        input("p", Overlap::Queue, Some(30)),
        "s_old".into(),
        None,
        None,
        0,
        &chrono::Utc,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut row = serde_json::to_value(&built).unwrap_or_else(|e| panic!("{e}"));
    let fields = row.as_object_mut().unwrap_or_else(|| panic!("an object"));
    for key in ["overlap", "timeoutMinutes", "queued", "active", "alertedAt"] {
        fields.remove(key);
    }
    let old: Schedule = serde_json::from_value(row).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        (old.overlap, old.timeout_minutes, old.queued, old.active.len()),
        (Overlap::Allow, None, None, 0)
    );
    let mut sent = serde_json::to_value(input("p", Overlap::Allow, Some(5))).unwrap_or_else(|e| panic!("{e}"));
    let fields = sent.as_object_mut().unwrap_or_else(|| panic!("an object"));
    fields.remove("overlap");
    fields.remove("timeoutMinutes");
    let new: ScheduleInput = serde_json::from_value(sent).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((new.overlap, new.timeout_minutes), (Overlap::Skip, None));
}

/// A row a newer Nexus wrote keeps its limits: one this build cannot read whole still shows them, and one with a field
/// this build does not know reads whole, with the limits and the unknown field kept.
#[test]
fn a_newer_rows_limits_stay_readable() {
    use nexus_workbench::schedules::newer::read;
    let built = Schedule::build(
        input("p", Overlap::Queue, Some(30)),
        "s_new".into(),
        None,
        None,
        0,
        &chrono::Utc,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let mut row = serde_json::to_value(&built).unwrap_or_else(|e| panic!("{e}"));
    row["when"] = serde_json::json!({ "kind": "lunar", "phase": "full" });
    let picked = read("s_new", "p", &row.to_string());
    assert!(picked.newer);
    assert_eq!((picked.overlap, picked.timeout_minutes), (Overlap::Queue, Some(30)));

    let mut row = serde_json::to_value(&built).unwrap_or_else(|e| panic!("{e}"));
    row["futureField"] = serde_json::json!(7);
    let whole = read("s_new", "p", &row.to_string());
    assert!(!whole.newer);
    assert_eq!((whole.overlap, whole.timeout_minutes), (Overlap::Queue, Some(30)));
    assert_eq!(whole.extra.get("futureField"), Some(&serde_json::json!(7)));
}

/// Runs beside a busy run, or a longer time limit, loosen what the person approved: an agent's change turns it off.
#[tokio::test]
async fn an_agents_change_to_overlap_or_time_limit_turns_the_schedule_off() {
    let s = setup("schedule-overlap-approval", bounded());
    let approved = || input(&s.project, Overlap::Skip, Some(30));
    let id = add(&s, approved());
    let agent = || Some("t_agent".to_string());
    let save = |input: ScheduleInput, by: Option<String>| {
        s.workbench
            .save_schedule(Some(&id), input, by)
            .unwrap_or_else(|e| panic!("{e}"))
            .schedule
    };
    // Unchanged: still on.
    assert!(save(approved(), agent()).enabled);
    for changed in [
        input(&s.project, Overlap::Allow, Some(30)),
        input(&s.project, Overlap::Skip, Some(600)),
        input(&s.project, Overlap::Skip, None),
    ] {
        let off = save(changed, agent());
        assert!(!off.enabled && off.next_run_at.is_none(), "{off:?}");
        // The person turns it on again.
        assert!(save(approved(), None).enabled);
    }
    let _ = std::fs::remove_dir_all(&s.root);
}
