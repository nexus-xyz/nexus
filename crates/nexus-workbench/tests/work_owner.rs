//! Work that starts by itself on a person's own computer goes on for the person who ran it: a turn a stop cut, with the
//! messages behind it, a message between sessions, "Continue at reset" and a timed schedule. Two people of one
//! organization share the computer here. A small Gateway names each sign-in.

use crate::support;

use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use nexus_workbench::event::{NoticeKind, PermissionMode, SessionAgent, StoredEvent, TurnStatus, Via, WbEvent};
use nexus_workbench::schedules::{CUT_RUN_WAITS, RunStatus, ScheduleInput, When};
use nexus_workbench::session_choice::sign_in_identity;
use nexus_workbench::store::Store;
use nexus_workbench::{Config, NewThread, Workbench};
use support::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long nothing starts, for a step that must start nothing.
const QUIET: Duration = Duration::from_millis(400);

/// Two people, whose tokens start with their names, and the computer they share.
pub(crate) struct Shared {
    pub(crate) s: Setup,
    gateway: String,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.s.root);
    }
}

/// Answers whose the token is: `ada_2` is Ada's.
async fn gateway() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    nexus_task::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            nexus_task::spawn(async move {
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    match stream.read_u8().await {
                        Ok(byte) => head.push(byte),
                        Err(_) => return,
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                let token = head.split_once("Bearer ").map_or("", |(_, rest)| rest);
                let person = token.split('_').next().unwrap_or_default();
                let body = format!(r#"{{"kind":"person","userId":"{person}"}}"#);
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            });
        }
    });
    url
}

impl Shared {
    pub(crate) async fn new(name: &str) -> Shared {
        let s = setup(name, bounded());
        s.workbench.shutdown().await;
        s.host.person.store(true, SeqCst);
        let shared = Shared {
            s,
            gateway: gateway().await,
        };
        shared.hold_slow_turns(false);
        shared
    }

    /// Whether a `slow` turn works on until something stops it. Off, it ends by itself 1.5 s in, so a resumed turn ends
    /// without help. On, a turn that a shutdown must cut is still at work however long the test takes to get there.
    pub(crate) fn hold_slow_turns(&self, hold: bool) {
        let ms = if hold { "600000" } else { "1500" };
        let mut extra = self.s.host.extra.lock().expect("extra");
        extra.insert("FAKE_CLAUDE_SLOW_MS".to_owned(), ms.to_owned());
    }

    /// Nexus starts with the sign-in `token`, as after an update, and Gateway has named it when this returns.
    pub(crate) async fn start(&self, token: &str) -> Workbench {
        let identity = sign_in_identity(token);
        *self.s.host.choice_identity.lock().expect("identity") = Some(identity.clone());
        *self.s.host.gateway.lock().expect("gateway") = Some(nexus_client::Client::new(nexus_client::ClientOptions {
            api_key: Some(token.into()),
            ..nexus_client::ClientOptions::new(&self.gateway)
        }));
        let config = Config {
            scope: "gw|org".into(),
            worktrees: Some(self.s.root.join("worktrees")),
            orchestration: bounded(),
            shell: nexus_workbench::process::Shell::sh(),
            resume_cut_turns: true,
            trigger_port: Some(0),
            ..Config::default()
        };
        let store = Store::open(&self.s.root.join("workbench.sqlite3")).expect("store");
        let workbench = Workbench::new(store, self.s.host.clone(), config).expect("workbench");
        let names = workbench.clone();
        nexus_task::spawn(async move { names.delete_copies_until_shutdown().await });
        until("Gateway names the sign-in", || {
            let named = "select count(*) from sign_in_people where identity = ?1";
            let named: i64 = self
                .db()
                .query_row(named, [&identity], |row| row.get(0))
                .expect("reads");
            named == 1
        })
        .await;
        workbench
    }

    pub(crate) fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.s.root.join("workbench.sqlite3")).expect("database")
    }

    pub(crate) fn launches(&self) -> usize {
        self.s.host.launches.lock().expect("launches").len()
    }

    /// Schedule `id` is from before a schedule named its person.
    fn names_nobody(&self, id: &str) {
        let forget = "delete from schedule_people where schedule_id = ?1";
        assert_eq!(self.db().execute(forget, [id]).expect("forgets"), 1);
    }

    /// Nexus's credits pay `text`'s session, whose turn is under way when this returns.
    async fn at_work(&self, workbench: &Workbench, text: &str) -> String {
        let new = NewThread {
            via: Via::Nexus,
            ..new_root(&self.s.project, text)
        };
        let id = workbench.create_thread(new).await.expect("session").id;
        wait_for(workbench, &id, |events| reads(events) == 1).await;
        id
    }

    /// Nexus stops in the middle of Ada's turn, with a message that waits behind it. The session.
    async fn cut(&self) -> String {
        let workbench = self.start("ada_1").await;
        self.hold_slow_turns(true);
        let id = self.at_work(&workbench, "slow work").await;
        workbench
            .queue_message(&id, "and then this", vec![])
            .await
            .expect("queued");
        workbench.shutdown().await;
        self.hold_slow_turns(false);
        id
    }
}

/// An hourly schedule with `prompt`, which Nexus's credits pay.
pub(crate) fn schedule(shared: &Shared, prompt: &str) -> ScheduleInput {
    ScheduleInput {
        project_id: shared.s.project.clone(),
        title: Some("Triage".into()),
        prompt: prompt.into(),
        agent: SessionAgent::Claude,
        model: None,
        permission_mode: PermissionMode::AcceptEdits,
        effort: None,
        via: Via::Nexus,
        worktree: false,
        repo: None,
        when: When::Interval { minutes: 60 },
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    }
}

/// Waits until every run of `schedules` has ended its first turn. A stop before that makes it a failed run.
pub(crate) async fn runs_end(workbench: &Workbench, schedules: &[&str]) {
    for id in schedules {
        let view = workbench.schedule_view_of(id).expect("schedule");
        for session in view.schedule.runs.iter().filter_map(|run| run.thread_id.as_deref()) {
            wait_for(workbench, session, |events| !turn_ends(events).is_empty()).await;
        }
    }
}

fn reads(events: &[StoredEvent]) -> usize {
    let read = |event: &&StoredEvent| matches!(event.event, WbEvent::Read { .. });
    events.iter().filter(read).count()
}

fn resumes(events: &[StoredEvent]) -> usize {
    let resumed = |event: &&StoredEvent| matches!(event.event.notice_kind(), Some(NoticeKind::Resumed { .. }));
    events.iter().filter(resumed).count()
}

/// How often the agent read the message that waited.
fn waited_read(events: &[StoredEvent]) -> usize {
    let mut said = events.iter().filter_map(|event| match &event.event {
        WbEvent::User { text, .. } if text == "and then this" => Some(event.seq),
        _ => None,
    });
    let seq = said.next().expect("the message is in the log");
    assert_eq!(said.next(), None, "the message is there once");
    let read = |event: &&StoredEvent| matches!(event.event, WbEvent::Read { seq: read } if read == seq);
    events.iter().filter(read).count()
}

#[tokio::test]
async fn a_cut_turn_goes_on_when_its_own_person_is_back() {
    let shared = Shared::new("owner-cut").await;
    let id = shared.cut().await;
    let before = shared.launches();

    // Bea signs in to the same organization: nothing starts on Bea's credits.
    let bea = shared.start("bea_1").await;
    tokio::time::sleep(QUIET).await;
    let events = bea.events(&id, 0).expect("events");
    assert_eq!((resumes(&events), waited_read(&events)), (0, 0));
    assert_eq!(shared.launches(), before);
    bea.shutdown().await;

    // Ada signs in anew: the turn goes on, then the message, once each.
    let ada = shared.start("ada_2").await;
    let events = wait_for(&ada, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!((resumes(&events), waited_read(&events)), (1, 1));
    let done = TurnStatus::Completed;
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted, done, done]);
    ada.shutdown().await;

    let ada = shared.start("ada_2").await;
    tokio::time::sleep(QUIET).await;
    let events = ada.events(&id, 0).expect("events");
    assert_eq!(
        (resumes(&events), waited_read(&events)),
        (1, 1),
        "nothing is left to go on"
    );
    ada.shutdown().await;
}

/// The agent had not read Ada's message when Nexus stopped, so Ada's agent gets it again. Bea's never does.
#[tokio::test]
async fn a_message_the_agent_never_read_goes_again_for_its_own_person() {
    let shared = Shared::new("owner-unread").await;
    let path = |name: &str| shared.s.root.join(name).to_string_lossy().into_owned();
    let read_log = ("FAKE_READ_LOG".to_owned(), path("read"));
    let gate = ("FAKE_READ_GATE".to_owned(), path("never"));
    shared.s.host.extra.lock().expect("extra").extend([read_log, gate]);
    let read = || {
        let text = std::fs::read_to_string(shared.s.root.join("read")).unwrap_or_default();
        text.lines().filter(|line| line.contains("gated hello")).count()
    };
    let ada = shared.start("ada_1").await;
    let new = NewThread {
        via: Via::Nexus,
        ..new_root(&shared.s.project, "gated hello")
    };
    let id = ada.create_thread(new).await.expect("session").id;
    let started = |events: &[StoredEvent]| events.iter().any(|e| matches!(e.event, WbEvent::Session { .. }));
    wait_for(&ada, &id, started).await;
    ada.shutdown().await;
    shared.s.host.extra.lock().expect("extra").remove("FAKE_READ_GATE");
    let before = shared.launches();

    let bea = shared.start("bea_1").await;
    tokio::time::sleep(QUIET).await;
    assert_eq!((shared.launches(), read()), (before, 0));
    assert!(!bea.holds_session(&id).expect("reads"));
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    let events = wait_for(&ada, &id, |events| turn_ends(events).len() == 2).await;
    assert_eq!(turn_ends(&events), [TurnStatus::Interrupted, TurnStatus::Completed]);
    assert_eq!((resumes(&events), read()), (1, 1), "once, in place of Continue");
    ada.shutdown().await;
}

#[tokio::test]
async fn a_cut_turn_of_nobody_known_waits_for_a_press() {
    let shared = Shared::new("owner-unknown").await;
    let id = shared.cut().await;
    shared
        .db()
        .execute("update threads set owner_identity = null", [])
        .expect("an earlier version's row");
    let ada = shared.start("ada_1").await;
    tokio::time::sleep(QUIET).await;
    let events = ada.events(&id, 0).expect("events");
    assert_eq!((resumes(&events), waited_read(&events)), (0, 0));

    ada.resume(&id).await.expect("the press");
    let events = wait_for(&ada, &id, |events| turn_ends(events).len() == 3).await;
    assert_eq!((resumes(&events), waited_read(&events)), (0, 1));
    ada.shutdown().await;
}

#[tokio::test]
async fn a_message_between_sessions_waits_for_their_person() {
    let shared = Shared::new("owner-inbox").await;
    let ada = shared.start("ada_1").await;
    let lead = ada
        .create_thread(new_root(&shared.s.project, "Lead"))
        .await
        .expect("lead")
        .id;
    wait_for(&ada, &lead, |events| turn_ends(events).len() == 1).await;
    let worker = shared.at_work(&ada, "slow work").await;
    ada.message_session(&lead, &worker, "Review the summary.")
        .await
        .expect("queued");
    ada.shutdown().await;
    let before = shared.launches();

    let bea = shared.start("bea_1").await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(shared.launches(), before);
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    answered(&ada, &worker, "Review the summary.").await;
    ada.shutdown().await;
}

#[tokio::test]
async fn continue_at_reset_waits_for_its_person() {
    let shared = Shared::new("owner-reset").await;
    let ada = shared.start("ada_1").await;
    let new = NewThread {
        via: Via::Subscription,
        ..new_root(&shared.s.project, "hitlimit")
    };
    let id = ada.create_thread(new).await.expect("session").id;
    let stop = || thread(&ada, &id).limited.filter(|stop| stop.scheduled);
    until("the plan's limit stops it", || stop().is_some()).await;
    let after = stop().and_then(|stop| stop.resets_at).expect("a reset") + 3_600_000;
    ada.shutdown().await;
    let before = shared.launches();

    let bea = shared.start("bea_1").await;
    bea.continue_at_resets(after).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(shared.launches(), before);
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    ada.continue_at_resets(after).await;
    until("it goes on", || shared.launches() == before + 1).await;
    ada.shutdown().await;
}

/// The schedules here are from before a schedule named its person.
#[tokio::test]
async fn a_timed_schedule_runs_for_the_person_who_keeps_it() {
    let shared = Shared::new("owner-schedule").await;
    let input = || schedule(&shared, "Triage the new issues");
    // The runs that started, and those that wait.
    let ran = |workbench: &Workbench, id: &str| {
        let view = workbench.schedule_view_of(id).expect("schedule");
        assert_eq!(view.schedule.kept_by, None, "no view has the sign-in");
        let count = |status| view.schedule.runs.iter().filter(|run| run.status == status).count();
        (count(RunStatus::Started), count(RunStatus::Skipped))
    };
    let ada = shared.start("ada_1").await;
    let kept = ada.save_schedule(None, input(), None).expect("saved").schedule;
    let earlier = ada.save_schedule(None, input(), None).expect("saved").schedule;
    shared.names_nobody(&kept.id);
    let unnamed = |id: &str| {
        shared.names_nobody(id);
        let forget = "update schedules set body = json_remove(body, '$.keptBy') where id = ?1";
        shared.db().execute(forget, [id]).expect("an earlier version's row");
    };
    unnamed(&earlier.id);
    let due = earlier.next_run_at.expect("a time");

    // One person uses this computer: a schedule from before Nexus kept that runs on.
    ada.run_schedules(due).await;
    assert_eq!([ran(&ada, &kept.id), ran(&ada, &earlier.id)], [(1, 0); 2]);
    runs_end(&ada, &[&kept.id, &earlier.id]).await;
    ada.shutdown().await;

    let bea = shared.start("bea_1").await;
    let due = due + 3 * 3_600_000;
    bea.run_schedules(due).await;
    bea.run_schedules(due + 3_600_000).await;
    let waits = [(1, 1); 2];
    assert_eq!(
        [ran(&bea, &kept.id), ran(&bea, &earlier.id)],
        waits,
        "each says it once"
    );
    // Nobody known keeps this one, and two people use this computer: it waits until Bea saves it.
    let taken = bea.save_schedule(None, input(), None).expect("saved").schedule;
    unnamed(&taken.id);
    bea.run_schedules(due + 7_200_000).await;
    assert_eq!(ran(&bea, &taken.id), (0, 1));
    let saved = bea
        .save_schedule(Some(&taken.id), input(), None)
        .expect("saved")
        .schedule;
    bea.run_schedules(saved.next_run_at.expect("a time")).await;
    assert_eq!(ran(&bea, &taken.id), (1, 1));
    // Run now makes Bea the keeper of one without, and takes none from Ada: the end of this test runs hers.
    let pressed = bea.save_schedule(None, input(), None).expect("saved").schedule;
    let keeper = |id: &str| -> Option<String> {
        let kept_by = "select json_extract(body, '$.keptBy') from schedules where id = ?1";
        shared.db().query_row(kept_by, [id], |row| row.get(0)).expect("reads")
    };
    unnamed(&pressed.id);
    let adas = keeper(&kept.id);
    for id in [&pressed.id, &kept.id] {
        bea.run_schedule_now(id).await.expect("runs now");
    }
    assert_eq!(keeper(&pressed.id), Some(sign_in_identity("bea_1")));
    assert_eq!(keeper(&kept.id), adas);
    runs_end(&bea, &[&pressed.id, &kept.id, &taken.id]).await;
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    ada.run_schedules(due + 7_200_000).await;
    ada.run_schedules(due + 7_200_000).await;
    assert_eq!(
        [ran(&ada, &kept.id), ran(&ada, &earlier.id)],
        [(3, 1), (2, 1)],
        "caught up, once, after Bea's Run now of the first"
    );
    ada.shutdown().await;
}

/// A restart cuts two runs. The one whose turn goes on keeps its place and gets that turn's result; the one that
/// somebody took over by hand did not complete.
#[tokio::test]
async fn a_cut_scheduled_run_ends_with_the_turn_that_goes_on() {
    let shared = Shared::new("owner-cut-run").await;
    let ada = shared.start("ada_1").await;
    let save = || {
        ada.save_schedule(None, schedule(&shared, "slow work"), None)
            .expect("saved")
            .schedule
    };
    let (goes_on, taken) = (save(), save());
    // Bea sees both.
    for id in [&goes_on.id, &taken.id] {
        shared.names_nobody(id);
    }
    let due = taken.next_run_at.expect("a time");
    shared.hold_slow_turns(true);
    ada.run_schedules(due).await;
    let session = |id: &str| {
        let run = ada.schedule_view_of(id).expect("schedule").schedule.runs.remove(0);
        run.thread_id.expect("a session")
    };
    let sessions = [session(&goes_on.id), session(&taken.id)];
    for id in &sessions {
        wait_for(&ada, id, |events| reads(events) == 1).await;
    }
    ada.shutdown().await;
    shared.hold_slow_turns(false);

    // What the run says after a tick, and whether the schedule still counts it as at work.
    let run = |workbench: &Workbench, id: &str| {
        let mut schedule = workbench.schedule_view_of(id).expect("schedule").schedule;
        let run = schedule.runs.remove(schedule.runs.len() - 1);
        (run.status, run.note, !schedule.active.is_empty())
    };
    let bea = shared.start("bea_1").await;
    bea.send(&sessions[1], "go on for me").await.expect("sent");
    bea.run_schedules(due).await;
    let waits = Some(CUT_RUN_WAITS.to_owned());
    assert_eq!(run(&bea, &goes_on.id), (RunStatus::Started, waits, true));
    let (status, _, at_work) = run(&bea, &taken.id);
    assert_eq!((status, at_work), (RunStatus::Failed, false));
    wait_for(&bea, &sessions[1], |events| turn_ends(events).len() == 2).await;
    bea.shutdown().await;

    let ada = shared.start("ada_2").await;
    ada.run_schedules(due).await;
    let (status, note, _) = run(&ada, &goes_on.id);
    assert_eq!((status, note), (RunStatus::Started, None), "it waits no more");
    wait_for(&ada, &sessions[0], |events| turn_ends(events).len() == 2).await;
    ada.run_schedules(due).await;
    assert_eq!(
        run(&ada, &goes_on.id),
        (RunStatus::Started, None, false),
        "it completed"
    );
    ada.shutdown().await;
}
