use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::driver::{Out, Protocol, Say};
use crate::event::{ThreadSummary, Usage};
use crate::idle_hold;
use crate::store::{Store, ThreadRecord};
use crate::test_live::test_live;
use crate::{Asked, Config, Emit, Host, Launch, LaunchRequest, Live, ProcessEnd, UpdateActivity};

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { panic!("no agent starts here") })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, _: Emit) {}
}

struct Silent;

impl Protocol for Silent {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }
    fn say_with_seq(&mut self, _: Say, _: Option<i64>) -> Vec<Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

/// Session `t`, whose agent runs and has nothing to do.
fn fixture() -> (Workbench, Arc<Live>) {
    let store = Store::in_memory().expect("a store");
    let project = store.add_project(&std::env::temp_dir(), 1).expect("a project");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": "t", "projectId": project.id, "title": "Run it", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("a summary");
    store
        .insert_thread(&ThreadRecord {
            summary,
            native_id: "native-t".into(),
            native_started: false,
            scope: "scope".into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        })
        .expect("a session");
    let config = Config {
        scope: "scope".into(),
        terminal: true,
        ..Config::default()
    };
    let wb = Workbench::new(store, Arc::new(Quiet), config).expect("a workbench");
    let (live, _input) = test_live(Silent);
    live.state().initialized = true;
    wb.inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    (wb, live)
}

fn works(lease: &Lease) -> Vec<Work> {
    lease.claims().iter().map(|claim| claim.work).collect()
}

/// A cloud machine slept under a turn that waited for the person, and the approval expired. The approval is work:
/// it holds the machine, a stop is refused, and the idle reaper keeps the session.
#[test]
fn a_turn_waiting_for_an_approval_holds_the_machine() {
    let (wb, live) = fixture();
    assert!(!wb.lease().held(), "an idle agent holds nothing");
    live.state().pending.insert(
        "r1".into(),
        Asked {
            deny_only: false,
            tool: "Bash".into(),
            input: json!({ "command": "make deploy" }),
            owner: None,
            tool_use_id: None,
            at: now_ms(),
            ui: None,
            nexus: None,
        },
    );
    let lease = wb.lease();
    assert_eq!(works(&lease), vec![Work::Approval]);
    assert_eq!(lease.claims()[0].thread, "t");
    assert!(lease.held_past_setup());
    let refused = wb
        .reserve(Reserve::Sleep)
        .expect_err("a stop would expire the approval");
    // The same claims. The refusal reads the clock again, so its `now` may be a millisecond later.
    assert_eq!(refused.0.claims(), lease.claims());
    assert_eq!(
        refused.to_string(),
        "busy: This machine is still in use: an agent waits for your answer."
    );
    assert_eq!(wb.idle_holds().get("t"), Some(&idle_hold::Hold::Working));
    // The app's keep-awake reads it as its session's turn, as before.
    let holds = wb.holds();
    assert_eq!(holds.len(), 1);
    assert_eq!(
        (holds[0].activity, holds[0].session.as_str()),
        (Activity::Turn, "Run it")
    );
}

/// On a cloud machine, a question to the person holds the machine for the person's answer wait only; after it the
/// machine may sleep, but its session still works: the reaper keeps it, and an update still waits for it. A keep-awake
/// hold holds the machine against a sleep until its end.
#[test]
fn a_question_holds_a_cloud_machine_for_its_answer_wait_and_a_hold_until_its_end() {
    use crate::machine_awake::{HeldBy, MachineAwake, Settings};
    let (wb, live) = fixture();
    let dir = tempfile::tempdir().expect("a folder");
    let awake = Arc::new(MachineAwake::load(&dir.path().join("keep-awake.json")));
    awake
        .set_settings(Settings::with_answer_wait(Some(0)).expect("valid"))
        .expect("saved");
    wb.set_machine_awake(awake.clone());
    let asked = now_ms() - 1;
    live.state().pending.insert(
        "r1".into(),
        Asked {
            deny_only: false,
            tool: "Bash".into(),
            input: json!({ "command": "make deploy" }),
            owner: None,
            tool_use_id: None,
            at: asked,
            ui: None,
            nexus: None,
        },
    );
    let lease = wb.lease();
    assert!(!lease.held(), "the answer wait ran out: {lease:?}");
    assert!(lease.holds("t", Work::is_turn));
    assert_eq!(lease.asking(), vec![("t".to_string(), asked)]);
    assert_eq!(wb.idle_holds().get("t"), Some(&idle_hold::Hold::Working));
    assert!(
        wb.reserve(Reserve::Update).is_err(),
        "an update would expire the question"
    );
    let hold = awake
        .keep_awake(Duration::from_secs(3600), HeldBy::Person, "", "", now_ms())
        .expect("held");
    let lease = wb.lease();
    assert_eq!(lease.held_until(), Some(hold.until));
    // The person who pressed Sleep is told what holds the machine for a sleep: the hold, not the question past its
    // answer wait.
    let refused = wb.reserve(Reserve::Sleep).expect_err("the hold refuses a sleep");
    assert_eq!(
        refused.to_string(),
        "busy: This machine is still in use: someone asked to keep it awake."
    );
    awake.release(now_ms()).expect("released");
    assert!(wb.reserve(Reserve::Sleep).is_ok());
}

/// A bot's conversation holds its host against an update between turns, so no app swaps the host Gateway checked (G38).
/// It does not hold a sleep, and a conversation Gateway fenced holds nothing.
#[test]
fn a_bots_conversation_refuses_an_update_between_turns() {
    let (wb, _live) = fixture();
    wb.set_gateway_owner("t").expect("Gateway owns t");
    let refused = wb
        .reserve(Reserve::Update)
        .expect_err("the conversation holds the host");
    assert_eq!(
        refused.to_string(),
        "busy: This machine is still in use: a bot runs on it."
    );
    wb.fence_thread("t").expect("fenced");
    wb.reserve(Reserve::Update)
        .expect("a fenced conversation holds nothing");
}

/// A fresh bot machine (G42): Gateway's own stream joined, and the bot's first turn has not come yet. An app's
/// update would replace the host Gateway checked, so only Gateway reserves it for one; a sleep stays anyone's.
#[test]
fn once_gateway_joined_only_gateway_reserves_the_host_for_an_update() {
    let (wb, _live) = fixture();
    wb.reserve_from(Reserve::Update, Origin::Client)
        .expect("no bot runs here yet");
    let (wb, _live) = fixture();
    wb.join_gateway();
    let refused = wb
        .reserve_from(Reserve::Update, Origin::Client)
        .expect_err("a bot runs here");
    assert_eq!(
        refused.to_string(),
        "busy: This machine is still in use: a bot runs on it."
    );
    wb.reserve_from(Reserve::Sleep, Origin::Client)
        .expect("a sleep is not refused");
    let (wb, _live) = fixture();
    wb.join_gateway();
    wb.reserve_from(Reserve::Update, Origin::Gateway)
        .expect("Gateway may replace its bot's host");
}

/// A sleep stays Gateway's to choose: the conversation does not refuse it.
#[test]
fn a_bots_conversation_lets_the_machine_sleep() {
    let (wb, _live) = fixture();
    wb.set_gateway_owner("t").expect("Gateway owns t");
    wb.reserve(Reserve::Sleep).expect("a sleep is not refused");
}

/// A reservation is granted only on a free machine. It keeps new work out under the lock that admits it, and runs
/// out by itself when no stop comes.
#[test]
fn a_reservation_keeps_new_work_out_until_it_runs_out() {
    let (wb, _live) = fixture();
    wb.reserve(Reserve::Update).expect("nothing holds the machine");
    let refused = UpdateActivity::begin(&wb).err().map(|error| error.to_string());
    assert_eq!(refused.as_deref(), Some(Reserve::Update.refusal()));
    std::thread::sleep(RESERVE_FOR + Duration::from_millis(50));
    let starting = UpdateActivity::begin(&wb).expect("the reservation ran out");
    // Work on its way to an agent holds the machine, so a second stop is refused.
    assert_eq!(works(&wb.lease()), vec![Work::Starting]);
    assert!(wb.reserve(Reserve::Sleep).is_err());
    drop(starting);
    assert!(wb.reserve(Reserve::Sleep).is_ok());
}

/// A cloud machine slept a minute before a scheduled run, so the run waited for a wake. A run holds the machine from
/// [`SCHEDULE_AHEAD`] before its time to [`SCHEDULE_LATE`] past it, and nothing outside that window.
#[test]
fn a_run_due_soon_holds_the_machine_only_within_its_window() {
    let at = 1_000_000_000;
    let (ahead, late) = (SCHEDULE_AHEAD.as_millis() as i64, SCHEDULE_LATE.as_millis() as i64);
    assert_eq!(
        schedule_claim(at, at - ahead - 1),
        None,
        "Gateway wakes it for a run further off"
    );
    let first = schedule_claim(at, at - ahead).expect("the window opens");
    assert_eq!((first.work, first.until), (Work::Schedule, Some(at + late)));
    assert!(
        schedule_claim(at, at + late - 1).is_some(),
        "the tick has not started it yet"
    );
    assert_eq!(
        schedule_claim(at, at + late),
        None,
        "a run that never started lets the machine go"
    );
}

/// A run due soon refuses a sleep, but not a host's replacement: nothing runs yet, and the new host starts it. Only a
/// cloud machine's lease has it: a computer's own sleep is the app's keep-awake setting.
#[test]
fn a_run_due_soon_holds_a_cloud_machine_against_a_sleep_only() {
    use crate::schedules::{ScheduleInput, When};
    let (wb, _live) = fixture();
    let project = wb.projects().expect("projects").remove(0).id;
    let input = ScheduleInput {
        project_id: project,
        title: None,
        prompt: "Triage the new issues".into(),
        agent: crate::event::SessionAgent::Claude,
        model: None,
        permission_mode: crate::event::PermissionMode::AcceptEdits,
        effort: None,
        via: crate::event::Via::Subscription,
        worktree: true,
        repo: None,
        when: When::Interval {
            minutes: crate::schedules::when::MIN_INTERVAL_MINUTES,
        },
        enabled: true,
        max_runs_per_day: None,
        catch_up: true,
        overlap: Default::default(),
        timeout_minutes: None,
    };
    wb.save_schedule(None, input, None).expect("saved");
    assert!(!wb.lease().held(), "a computer's run holds nothing");
    let dir = tempfile::tempdir().expect("a folder");
    let awake = crate::machine_awake::MachineAwake::load(&dir.path().join("keep-awake.json"));
    wb.set_machine_awake(Arc::new(awake));
    assert_eq!(works(&wb.lease()), vec![Work::Schedule]);
    assert!(wb.reserve(Reserve::Sleep).is_err());
    assert!(wb.reserve(Reserve::Update).is_ok());
}

/// A session set to continue at its plan's reset wakes a cloud machine for it, as a scheduled run does, and holds the
/// machine just before: Gateway had no time to wake it for, so the session went on only when something else woke it.
#[test]
fn a_continue_at_a_reset_wakes_a_cloud_machine_and_holds_it() {
    const HOUR: i64 = 60 * 60_000;
    let (wb, _live) = fixture();
    let dir = tempfile::tempdir().expect("a folder");
    let awake = crate::machine_awake::MachineAwake::load(&dir.path().join("keep-awake.json"));
    wb.set_machine_awake(Arc::new(awake));
    let now = now_ms();
    let stop = |resets_at: i64, scheduled: bool| {
        let limited = crate::event::LimitStop {
            resets_at: Some(resets_at),
            scheduled,
            credits: false,
        };
        wb.change("t", |record| record.summary.limited = Some(limited))
            .expect("the stop");
    };
    let after = |resets_at: i64| Some(resets_at + crate::RESET_GRACE_MS);
    assert_eq!(wb.next_wake_at(now), None);

    stop(now + 5 * HOUR, true);
    assert_eq!(wb.next_wake_at(now), after(now + 5 * HOUR));
    assert!(!wb.lease().held(), "a reset hours away lets the machine sleep");

    stop(now + 60_000, true);
    assert_eq!(works(&wb.lease()), vec![Work::Schedule], "it goes on in a minute");

    stop(now + 5 * HOUR, false);
    assert_eq!(wb.next_wake_at(now), None, "the person turned it off");
    // Gateway refuses the whole heartbeat for a time more than 8 days away.
    stop(now + 9 * 24 * HOUR, true);
    assert_eq!(wb.next_wake_at(now), None);
    assert_eq!(wb.next_wake_at(now + 2 * 24 * HOUR), after(now + 9 * 24 * HOUR));
    // One long past, which did not go on, holds back nothing later.
    assert_eq!(wb.next_wake_at(now + 10 * 24 * HOUR), None);
}

/// The machine's setup holds it and refuses a stop. `host_status` leaves it out: the app reads the setup on its own
/// (`wb_cloud_setup`), and replaces the host as soon as the setup ends.
#[test]
fn the_machines_setup_holds_it_and_is_reported_on_its_own() {
    let (wb, _live) = fixture();
    let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let source = running.clone();
    wb.add_lease_source(Box::new(move || {
        source
            .load(std::sync::atomic::Ordering::SeqCst)
            .then(|| Claim::new("", Work::Setup))
    }));
    let lease = wb.lease();
    assert_eq!(works(&lease), vec![Work::Setup]);
    assert!(!lease.held_past_setup());
    assert!(lease.awake_holds().is_empty());
    assert!(wb.reserve(Reserve::Update).is_err());
    running.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(wb.reserve(Reserve::Update).is_ok());
}

#[test]
fn an_incomplete_approval_stays_pending_until_denied() {
    use crate::event::{DENY_ONLY_APPROVAL_FEATURE, Decision, WbEvent};

    let (wb, live) = fixture();
    wb.handle(
        "t",
        &live,
        Out::Event(WbEvent::Approval {
            request_id: "incomplete".into(),
            tool_use_id: None,
            tool: "Tool request".into(),
            input: serde_json::Value::Null,
            description: Some("The agent did not send what will run.".into()),
            suggestions: Vec::new(),
            parent: None,
            feature: Some(DENY_ONLY_APPROVAL_FEATURE.into()),
        }),
    )
    .expect("the incomplete request is pending");
    assert!(live.state().pending.contains_key("incomplete"));
    for decision in [Decision::Allow, Decision::AllowSession] {
        let error = wb
            .approve("t", "incomplete", decision, None, None, None)
            .expect_err("an incomplete request cannot be allowed");
        assert!(error.contains("You can deny it."), "{error}");
        assert!(live.state().pending.contains_key("incomplete"));
    }
    wb.approve("t", "incomplete", Decision::Deny, None, None, None)
        .expect("Deny closes the incomplete request");
    assert!(!live.state().pending.contains_key("incomplete"));
}

/// The look for a turn and the hold on an agent's update are one step: whatever began first keeps the other out. The
/// session's stored status plays no part, since it is written after the turn began.
#[tokio::test]
async fn an_update_of_an_agent_and_a_turn_keep_each_other_out() {
    use crate::agent_replacing;
    use crate::event::SessionAgent;
    use crate::steered_notices::TurnCause;
    let (wb, live) = fixture();
    live.state().spawned = true;
    let begins = || wb.begin_turn("t", &live, false, None, true, TurnCause::Ordinary);

    let replaces = agent_replacing::begin(&wb, SessionAgent::Claude).expect("it rests");
    assert_eq!(begins(), Ok(false), "no turn on the program that changes");
    assert_eq!(works(&wb.lease()), [Work::Install]);
    drop(replaces);

    live.state().stop = None;
    assert_eq!(begins(), Ok(true));
    wb.set_status("t", crate::event::ThreadStatus::Idle)
        .expect("a late status");
    assert!(agent_replacing::begin(&wb, SessionAgent::Claude).is_err());
    // Another thread is changing the session: it counts as a turn.
    live.state().turns.clear();
    let changing = live.state();
    assert!(agent_replacing::begin(&wb, SessionAgent::Claude).is_err());
    drop(changing);
}

/// A new host reads a command that waits for the person as cancelled. A sleep loses nothing of it.
#[tokio::test]
async fn an_update_waits_for_a_command_that_the_person_has_yet_to_answer() {
    let (wb, _live) = fixture();
    let args = json!({"command": "make deploy", "request_id": "one"});
    let asked = wb.terminal("t", "run", args, false).await.expect("staged");
    assert_eq!(asked["status"], "awaitingUser");
    let refused = wb.reserve(Reserve::Update).expect_err("the update would cancel it");
    assert_eq!(
        refused.to_string(),
        "busy: This machine is still in use: a command waits for your answer."
    );
    let waits = |wb: &Workbench| wb.lease().holding(Reserve::Update).cloned().collect::<Vec<Claim>>();
    let claims = waits(&wb);
    assert_eq!(claims.len(), 1, "{claims:?}");
    let claim = &claims[0];
    assert_eq!((claim.thread.as_str(), claim.title.as_str()), ("t", "make deploy"));
    assert_eq!(claim.terminal.as_deref(), asked["id"].as_str());
    assert!(!wb.lease().held(), "a sleep does not wait for it");
    assert!(wb.lease().awake_holds().is_empty());

    let decline = json!({"id": asked["id"]});
    wb.terminal("t", "decline", decline, true).await.expect("declined");
    assert_eq!(waits(&wb), []);
    assert!(wb.reserve(Reserve::Update).is_ok());
}

/// The app stops a background command or a sub-agent by its task, so the claim carries the id.
#[test]
fn what_an_agent_left_running_carries_the_id_that_stops_it() {
    let (wb, live) = fixture();
    let task = json!({"kind": "task", "taskId": "b1", "toolUseId": "toolu_1", "taskType": "local_bash",
        "agentType": null, "status": "running", "description": "npm test", "toolCount": null, "totalTokens": null,
        "durationMs": null});
    let task = serde_json::from_value(task).expect("an event");
    wb.handle("t", &live, Out::Event(task)).expect("the task's start");
    let lease = wb.lease();
    assert_eq!(works(&lease), [Work::Command]);
    let claim = &lease.claims()[0];
    assert_eq!((claim.title.as_str(), claim.task.as_deref()), ("npm test", Some("b1")));
    let book = &live.state().book;
    assert!(book.running("b1").is_some(), "a stop finds it by this id");
}

/// A stop would cut the installer halfway. The look and the hold are one step here too: whichever came first keeps the
/// other out.
#[tokio::test]
async fn an_install_of_an_agent_and_an_update_of_the_host_keep_each_other_out() {
    use crate::agent_replacing::{self, Refused};
    use crate::event::SessionAgent;
    for update in [false, true] {
        let (wb, _live) = fixture();
        let begins = || match update {
            true => agent_replacing::begin(&wb, SessionAgent::Claude),
            false => agent_replacing::installs(&wb, SessionAgent::Claude),
        };
        let installs = begins().expect("nothing keeps it out");
        assert_eq!(begins().err(), Some(Refused::InUse), "one at a time");
        let lease = wb.lease();
        let [claim] = lease.claims() else { panic!("{lease:?}") };
        assert_eq!((claim.thread.as_str(), claim.title.as_str()), ("", "Claude Code"));
        assert!(claim.since.is_some());
        assert!(lease.held() && lease.held_past_setup());
        assert!(lease.awake_holds().is_empty());
        for why in [Reserve::Update, Reserve::Sleep] {
            let refused = wb.reserve(why).expect_err("the installer runs");
            assert_eq!(
                refused.to_string(),
                "busy: This machine is still in use: an agent is being installed or updated."
            );
        }
        drop(installs);
        assert!(wb.lease().claims().is_empty());
        wb.reserve(Reserve::Update).expect("nothing holds it any more");
        assert_eq!(begins().err(), Some(Refused::HostStops));
        assert!(wb.lease().claims().is_empty(), "the refused one holds nothing");
    }
}
