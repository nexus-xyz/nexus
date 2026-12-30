use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::driver::{Out, Protocol, Say};
use crate::event::{ThreadStatus, ThreadSummary, TurnStatus, Usage};
use crate::store::{Store, ThreadRecord};
use crate::test_live::test_live;
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, StartTurn, StopReason};

type BeforeFailedLaunch = Box<dyn FnOnce(&LaunchRequest) + Send>;
type DuringStarting = Box<dyn FnOnce() + Send>;

struct CallGate {
    entered: tokio::sync::oneshot::Sender<()>,
    release: tokio::sync::oneshot::Receiver<()>,
}

impl CallGate {
    async fn wait(self) {
        self.entered.send(()).expect("test still waiting");
        let _ = self.release.await;
    }
}

#[derive(Default)]
struct Quiet {
    before_failed_launch: Mutex<Option<BeforeFailedLaunch>>,
    during_starting: Mutex<Option<DuringStarting>>,
    at_a_notice: Mutex<Option<DuringStarting>>,
    launch_gate: Mutex<Option<CallGate>>,
    ended_gate: Mutex<Option<CallGate>>,
    /// The price of each model call; `None` leaves calls unpriced.
    call_price: Option<f64>,
}

impl Host for Quiet {
    fn launch(&self, request: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        if let Some(before_failure) = self.before_failed_launch.lock().expect("launch hook").take() {
            before_failure(&request);
        }
        let gate = self.launch_gate.lock().expect("launch gate").take();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.wait().await;
            }
            Err("test host refused a fresh launch".into())
        })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        let gate = self.ended_gate.lock().expect("ended gate").take();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.wait().await;
            }
            true
        })
    }

    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        self.call_price
    }

    fn emit(&self, event: Emit) {
        if matches!(&event, Emit::Event(stored) if matches!(stored.event, WbEvent::Notice { .. })) {
            let shown = self.at_a_notice.lock().expect("notice hook").take();
            shown.into_iter().for_each(|shown| shown());
        }
        if matches!(event, Emit::Thread(summary) if summary.status == ThreadStatus::Starting)
            && let Some(during_starting) = self.during_starting.lock().expect("starting hook").take()
        {
            during_starting();
        }
    }
}

impl Protocol for Quiet {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }

    fn say_with_seq(&mut self, say: Say, _seq: Option<i64>) -> Vec<Out> {
        assert!(matches!(say, Say::User { .. }));
        vec![]
    }

    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

fn fixture() -> (Workbench, Arc<Live>) {
    fixture_with(Store::in_memory().expect("store"), Arc::new(Quiet::default()))
}

fn fixture_with(store: Store, host: Arc<Quiet>) -> (Workbench, Arc<Live>) {
    let project = store.add_project(&std::env::temp_dir(), 1).expect("project");
    let summary: ThreadSummary = serde_json::from_value(json!({
        "id": "t", "projectId": project.id, "title": "Run it", "agent": "claude", "model": null,
        "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0, "nexusSessions": [],
        "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
    }))
    .expect("summary");
    store
        .insert_thread(&ThreadRecord {
            summary,
            native_id: "native-t".into(),
            native_started: false,
            scope: "scope-a".into(),
            fork_from: None,
            seed: None,
            automatic_title: false,
            delivered_seq: 0,
            halt: None,
        })
        .expect("session");
    let config = Config {
        scope: "scope-a".into(),
        ..Config::default()
    };
    let workbench = Workbench::new(store, host, config).expect("workbench");
    let (live, _input) = test_live(Quiet::default());
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    (workbench, live)
}

#[cfg(feature = "vibe")]
#[test]
fn refusing_vibes_default_keeps_the_paired_thinking_level() {
    use crate::driver::Start;
    use crate::event::{Effort, PermissionMode, SessionAgent};
    use crate::harness::Harness as _;

    let (workbench, _) = fixture();
    let start = Start {
        on_subscription: true,
        mode: PermissionMode::Default,
        model: Some("chosen"),
        effort: Some(Effort::High),
        fast: false,
        native_id: "native-t",
        resume: false,
        fork: false,
        cwd: ".",
        rewind: None,
        rewind_required: false,
        instructions: None,
        prompt: None,
        name: None,
    };
    let protocol = nexus_agents::Vibe.protocol(&start);
    let (mut live, _input) = crate::test_live::live_in(protocol, "scope-a");
    Arc::get_mut(&mut live).expect("fixture owns the live session").agent = SessionAgent::Vibe;
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live);
    workbench
        .change("t", |record| {
            record.summary.agent = SessionAgent::Vibe;
            record.summary.model = Some("chosen".into());
            record.summary.effort = Some(Effort::High);
        })
        .expect("model choice");

    let result = workbench.update(
        "t",
        crate::ThreadPatch {
            model: Some(None),
            effort: Some(Some(Effort::Low)),
            ..Default::default()
        },
    );
    assert!(result.is_err());
    let summary = workbench.record("t").expect("session").summary;
    assert_eq!(summary.model.as_deref(), Some("chosen"));
    assert_eq!(summary.effort, Some(Effort::High));
}

fn user_input(text: &str) -> Say {
    Say::User {
        text: text.into(),
        images: vec![],
    }
}

/// The messages the log says wait for the person.
fn kept(workbench: &Workbench) -> Vec<i64> {
    let events = workbench.events("t", 0).expect("events");
    let holds = events.into_iter().filter_map(|stored| match stored.event {
        WbEvent::QueueNoticeHold { seq, held: true } => Some(seq),
        _ => None,
    });
    holds.collect()
}

fn result() -> Out {
    Out::Result {
        total_cost_usd: Some(0.01),
        duration_ms: 1,
        error: None,
        interrupted: false,
        context_window: None,
    }
}

#[tokio::test]
async fn a_reaped_run_drains_its_result_without_opening_the_queued_turn() {
    let (workbench, live) = fixture();
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
        assert!(!state.has_open_turn());
    }
    workbench
        .begin_turn(
            "t",
            &live,
            false,
            None,
            true,
            crate::steered_notices::TurnCause::Ordinary,
        )
        .expect("start turn");
    assert!(live.state().has_open_turn());
    workbench.queue("t", "queued message").await.expect("queue message");
    let seq = live
        .state()
        .turns
        .back()
        .and_then(|turn| turn.seq)
        .expect("queued sequence");

    // The reader has reaped the child, but the child's last result is still in stdout.
    live.mark_reaped();
    assert!(
        !workbench
            .begin_turn(
                "t",
                &live,
                true,
                Some((user_input("late"), seq)),
                true,
                crate::steered_notices::TurnCause::Ordinary
            )
            .expect("check admission")
    );
    assert!(workbench.steer_notice("t", "late notice").is_err());
    workbench.handle("t", &live, result()).expect("drain result");
    {
        let mut state = live.state();
        assert_eq!(state.turns.len(), 1);
        assert!(!state.has_open_turn());
        // A held input remains unopened even before the queue's paused flag changes.
        state.paused = false;
        assert!(!state.has_open_turn());
        state.paused = true;
    }
    workbench.queue_hold("t", seq, false).expect("release rewrite");
    assert!(workbench.queue_steer("t", seq).is_err());
    assert!(!live.state().has_open_turn());

    workbench.finish("t", &live, (0, None), Instant::now()).await;
    let events = workbench.events("t", 0).expect("events");
    let lifecycle: Vec<_> = events
        .into_iter()
        .filter_map(|stored| match stored.event {
            WbEvent::TurnStart { .. } => Some("start".to_string()),
            WbEvent::TurnEnd {
                status: TurnStatus::Completed,
                ..
            } => Some("completed".to_string()),
            WbEvent::TurnEnd { status, .. } => Some(format!("{status:?}")),
            WbEvent::Notice { text, .. } | WbEvent::Error { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(lifecycle, ["start", "completed"]);
    assert_eq!(kept(&workbench), [seq]);
    assert_eq!(
        workbench.record("t").expect("session").summary.status,
        ThreadStatus::Idle
    );
}

#[tokio::test]
async fn stopping_before_the_launch_opens_a_turn_keeps_the_prompt_unread() {
    let (workbench, live) = fixture();
    workbench.stop_live(&live, StopReason::Stop, None);
    assert!(
        workbench
            .begin_turn(
                "t",
                &live,
                false,
                Some((user_input("first"), 1)),
                true,
                crate::steered_notices::TurnCause::Ordinary
            )
            .expect("record the launch turn")
    );
    workbench.finish("t", &live, (0, None), Instant::now()).await;
    let events = workbench.events("t", 0).expect("events");
    assert!(
        matches!(
            &events[..],
            [
                crate::event::StoredEvent { event: WbEvent::TurnStart { turn_id: start }, .. },
                crate::event::StoredEvent { event: WbEvent::QueueNoticeHold { seq: 1, held: true }, .. },
                crate::event::StoredEvent { event: WbEvent::TurnEnd { turn_id: end, status: TurnStatus::Interrupted, .. }, .. },
            ] if start == end
        ),
        "{events:#?}"
    );
}

#[tokio::test]
async fn a_result_during_cleanup_does_not_close_a_turn_again() {
    let (workbench, live) = fixture();
    // Cleanup has taken the last turn and still owns the registered run while it writes the final events.
    live.state().done = true;
    workbench.handle("t", &live, result()).expect("late result");
    assert!(workbench.events("t", 0).expect("events").is_empty());
}

#[tokio::test]
async fn a_linked_message_waits_for_a_retiring_run_and_attempts_a_fresh_launch() {
    let (workbench, live) = fixture();
    live.mark_reaped();
    let record = workbench.record("t").expect("session");
    let retiring = workbench.clone();
    let finished = nexus_task::spawn(async move { retiring.finish("t", &live, (0, None), Instant::now()).await });
    let started = workbench
        .start(record, user_input("linked message"), 1, StartTurn::LINKED, 0, None)
        .await
        .expect("wait for the reaped run");
    finished.await.expect("cleanup");
    assert!(!started, "the test host refused the fresh launch");
    let events = workbench.events("t", 0).expect("events");
    assert!(
        events.iter().any(|event| matches!(
            &event.event,
            WbEvent::Error { text, .. } if text == "test host refused a fresh launch"
        )),
        "{events:#?}"
    );
}

#[tokio::test]
async fn a_retry_that_cannot_launch_keeps_the_original_prompt() {
    let (workbench, live) = fixture();
    let say = user_input("the unread prompt");
    live.state().resend = crate::resume_recovery::Resend::keep(
        crate::event::SessionAgent::Claude,
        true,
        Some(say.clone()),
        1,
        StartTurn::PERSON,
    );
    assert!(
        workbench
            .begin_turn(
                "t",
                &live,
                false,
                Some((say, 1)),
                true,
                crate::steered_notices::TurnCause::Ordinary
            )
            .expect("begin resume")
    );
    {
        let mut state = live.state();
        assert!(
            state
                .turns
                .front()
                .is_some_and(|turn| turn.phase == crate::TurnPhase::Active)
        );
        assert!(state.unsent.is_empty());
        state.spawned = true;
    }
    live.mark_reaped();

    // The failed resume consumed the line but exited before initialization.
    workbench.finish("t", &live, (1, None), Instant::now()).await;
    assert_eq!(kept(&workbench), [1]);
}

fn queue_inbox_message(workbench: &Workbench) -> i64 {
    let now = crate::now_ms();
    workbench
        .store()
        .inbox_insert(&crate::store::NewInbox {
            thread_id: "t",
            sender_id: "sender",
            sender_title: "Sender",
            relation: crate::event::InboxRelation::Peer,
            body: "linked message",
            idem_key: None,
            created_at: now,
            expires_at: now + 60_000,
            counted: false,
            next_turn_only: false,
        })
        .expect("queue inbox message")
}

async fn checkpoint_held_inbox() -> (Workbench, Arc<Live>, tokio::sync::watch::Sender<bool>, i64, i64) {
    let (workbench, live) = fixture();
    let (hold, id, seq) = hold_inbox_at_checkpoint(&workbench, &live).await;
    (workbench, live, hold, id, seq)
}

async fn hold_inbox_at_checkpoint(workbench: &Workbench, live: &Live) -> (tokio::sync::watch::Sender<bool>, i64, i64) {
    let (hold, checkpoint) = tokio::sync::watch::channel(false);
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
        state.checkpoint = Some(checkpoint);
    }
    let id = queue_inbox_message(workbench);
    assert_eq!(workbench.pump_inbox("t").await.expect("pump inbox"), [id]);
    let carrier = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(carrier.state, crate::event::InboxStatus::Delivered);
    assert!(
        live.state()
            .turns
            .front()
            .is_some_and(|turn| turn.phase == crate::TurnPhase::Waiting)
    );
    (hold, id, carrier.delivered_seq.expect("carrier seq"))
}

#[tokio::test]
async fn quitting_before_checkpoint_delivery_restores_the_inbox_message() {
    let (workbench, live, _hold, id, seq) = checkpoint_held_inbox().await;
    live.state().stop = Some(StopReason::Quit);
    workbench.finish("t", &live, (0, None), Instant::now()).await;

    let message = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(message.state, crate::event::InboxStatus::Pending);
    assert_eq!(message.delivered_seq, None);
    let events = workbench.events("t", 0).expect("events");
    assert_eq!(
        events
            .iter()
            .filter(|stored| stored.event == WbEvent::QueueCancel { seq })
            .count(),
        1
    );
}

#[tokio::test]
async fn quitting_keeps_only_the_persons_steer_on_a_waiting_linked_turn() {
    let (workbench, live, _hold, _, _) = checkpoint_held_inbox().await;
    workbench
        .send("t", "my follow-up")
        .await
        .expect("steer the linked turn");
    assert!(live.state().turns.front().is_some_and(|turn| turn.person));
    live.state().stop = Some(StopReason::Quit);
    workbench.finish("t", &live, (0, None), Instant::now()).await;

    let events = workbench.events("t", 0).expect("events");
    let mine = |stored: &&crate::event::StoredEvent| matches!(&stored.event, WbEvent::User { text, .. } if text == "my follow-up");
    assert_eq!(kept(&workbench), [events.iter().find(mine).expect("follow-up").seq]);
}

#[tokio::test]
async fn an_approval_on_a_reaped_run_is_done_and_stays_pending_for_cleanup() {
    let (workbench, live) = fixture();
    live.state().pending.insert(
        "approval".into(),
        crate::Asked {
            deny_only: false,
            tool: "Bash".into(),
            input: json!({}),
            owner: None,
            tool_use_id: None,
            at: 0,
            ui: None,
        },
    );
    live.mark_reaped();
    assert_eq!(
        workbench.answer_approval("t", "approval", crate::event::Decision::Allow, None, None, None),
        Ok(())
    );
    assert!(live.state().pending.contains_key("approval"));
    assert!(workbench.events("t", 0).expect("events").is_empty());
}

#[tokio::test]
async fn a_reaped_run_asks_nothing_and_its_task_stop_is_done() {
    let (workbench, live) = fixture();
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    live.mark_reaped();
    // The task ended with its agent: nothing is left to stop, and nothing is asked.
    assert_eq!(workbench.task_stop("t", "task").await, Ok(()));
    assert!(live.state().task_asks.is_empty());
}

#[tokio::test]
async fn an_acp_tightening_refused_live_is_saved_when_the_agent_exits() {
    use crate::event::PermissionMode::{BypassPermissions, Default};

    let (workbench, _) = fixture();
    workbench
        .change("t", |record| record.summary.permission_mode = BypassPermissions)
        .expect("save initial mode");
    let (live, mut input) = test_live(crate::acp::test_mode_option_driver(BypassPermissions));
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());

    assert!(
        workbench
            .tell_change("t", &live, crate::Change::Mode(Default), |request| {
                Say::Mode { request, mode: Default }
            })
            .expect("request a stricter mode")
    );
    let crate::Input::Line(set) = input.try_recv().expect("read the agent request") else {
        panic!("expected an ACP request")
    };
    let id = serde_json::from_str::<serde_json::Value>(&set).expect("parse the agent request")["id"].clone();
    let reply = json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"refused"}});
    let out = live.read_output(Some(&reply.to_string()));
    assert!(out.contains(&Out::Close));
    assert!(!out.iter().any(|out| matches!(out, Out::Ack { .. })));
    workbench.outs("t", &live, out).expect("handle the refused mode");
    workbench.finish("t", &live, (0, None), Instant::now()).await;

    assert_eq!(
        workbench
            .record("t")
            .expect("read the saved mode")
            .summary
            .permission_mode,
        Default
    );
}

#[cfg(feature = "copilot")]
#[test]
fn copilot_calls_carry_no_estimated_cost() {
    use crate::event::SessionAgent;

    let host = Arc::new(Quiet {
        call_price: Some(0.5),
        ..Quiet::default()
    });
    let (workbench, _) = fixture_with(Store::in_memory().expect("store"), host);
    let cost_of = |agent: SessionAgent| {
        let (mut live, _input) = test_live(Quiet::default());
        Arc::get_mut(&mut live).expect("test owns the live session").agent = agent;
        workbench
            .inner
            .live
            .lock()
            .expect("live registry")
            .insert("t".into(), live.clone());
        let call = Out::Call {
            model: "fixture".into(),
            usage: Usage {
                input_tokens: 700,
                output_tokens: 20,
                ..Usage::default()
            },
            parent: None,
        };
        workbench.handle("t", &live, call).expect("handle the call");
        let state = live.state();
        state.confirmed + state.estimate
    };

    assert_eq!(cost_of(SessionAgent::Claude), 0.5);
    assert_eq!(cost_of(SessionAgent::Copilot), 0.0);
}

#[tokio::test]
async fn acp_context_readings_are_paced_and_never_replaced_by_usage_rows() {
    let (workbench, _) = fixture();
    let protocol = crate::title::hide(Box::new(crate::acp::test_context_usage_driver(false)));
    let (live, _input) = crate::test_live::live_in(protocol, "scope-a");
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    let reading = || {
        let summary = workbench.record("t").expect("read session summary").summary;
        (summary.context_tokens, summary.context_window)
    };
    let call = || Out::Call {
        model: "fixture".into(),
        usage: Usage {
            input_tokens: 700,
            output_tokens: 20,
            ..Usage::default()
        },
        parent: None,
    };

    workbench.handle("t", &live, call()).expect("handle fixture output");
    assert_eq!(reading(), (None, None));
    let activity = live.state().last_activity;
    workbench
        .handle(
            "t",
            &live,
            Out::ContextUsage {
                used: Some(20),
                size: Some(70),
            },
        )
        .expect("handle fixture output");
    workbench
        .handle(
            "t",
            &live,
            Out::ContextUsage {
                used: None,
                size: Some(100),
            },
        )
        .expect("handle fixture output");
    assert_eq!(live.state().last_activity, activity);
    assert_eq!(reading(), (None, None));

    live.state().usage_written = Some(Instant::now() - crate::USAGE_EVERY);
    workbench
        .flush_context_when_due("t", &live)
        .await
        .expect("flush context when due");
    assert_eq!(reading(), (Some(20), Some(100)));
    workbench
        .handle(
            "t",
            &live,
            Out::ContextUsage {
                used: Some(8),
                size: None,
            },
        )
        .expect("handle fixture output");
    workbench.handle("t", &live, call()).expect("handle fixture output");
    assert_eq!(reading(), (Some(20), Some(100)));

    live.state().usage_written = Some(Instant::now() - crate::USAGE_EVERY);
    workbench
        .flush_context_when_due("t", &live)
        .await
        .expect("flush context when due");
    assert_eq!(reading(), (Some(8), Some(100)));
    assert_eq!(live.state().turns.len(), 1);
}

#[tokio::test]
async fn an_idle_context_reading_does_not_resurface_the_session() {
    let (workbench, _) = fixture();
    let (live, _input) = test_live(crate::acp::test_context_usage_driver(false));
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    let before = workbench.record("t").expect("read session summary").summary;

    workbench
        .handle(
            "t",
            &live,
            Out::ContextUsage {
                used: Some(12),
                size: Some(100),
            },
        )
        .expect("handle fixture output");

    let after = workbench.record("t").expect("read session summary").summary;
    assert_eq!((after.context_tokens, after.context_window), (Some(12), Some(100)));
    assert_eq!((after.updated_at, after.status), (before.updated_at, before.status));
    assert!(live.state().turns.is_empty());
}

#[cfg(feature = "vibe")]
#[tokio::test]
async fn a_vibe_mode_refusal_keeps_the_sessions_mode_and_reports_it() {
    use crate::event::{PermissionMode, SessionAgent, Via};

    let (workbench, _) = fixture();
    workbench
        .change("t", |record| {
            record.summary.agent = SessionAgent::Vibe;
            record.summary.via = Via::Subscription;
            record.summary.permission_mode = PermissionMode::BypassPermissions;
        })
        .expect("set up Vibe session");
    let (mut live, mut input) = test_live(crate::acp::test_vibe_driver());
    let run = Arc::get_mut(&mut live).expect("new live run");
    run.agent = SessionAgent::Vibe;
    run.started_mode = PermissionMode::BypassPermissions;
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());

    let pending = workbench
        .update(
            "t",
            crate::ThreadPatch {
                permission_mode: Some(PermissionMode::Default),
                ..Default::default()
            },
        )
        .expect("request Default mode");
    assert_eq!(pending.permission_mode, PermissionMode::BypassPermissions);
    assert!(input.try_recv().is_err(), "an unavailable mode must not be sent");

    let summary = workbench
        .threads()
        .expect("session summaries")
        .pop()
        .expect("Vibe session");
    assert_eq!(summary.permission_mode, PermissionMode::BypassPermissions);
    assert!(summary.pending.is_none());
    assert!(
        workbench
            .events("t", 0)
            .expect("session events")
            .iter()
            .any(|row| matches!(&row.event,
        WbEvent::Notice { text, .. }
            if text == "Mistral Vibe did not take the new permission mode and keeps its current one."))
    );
}

#[tokio::test]
async fn a_reaped_run_leaves_model_changes_for_the_next_launch() {
    let (workbench, live) = fixture();
    live.mark_reaped();
    let model = Some("test-model".to_string());
    assert!(
        !workbench
            .tell_change("t", &live, crate::Change::Model(model.clone()), |request| Say::Model {
                request,
                model
            })
            .expect("check the live change")
    );
    assert!(live.state().changes.is_empty());
}

#[tokio::test]
async fn quitting_after_the_carrier_was_sent_keeps_the_inbox_message_delivered() {
    let (workbench, live, hold, id, seq) = checkpoint_held_inbox().await;
    hold.send(true).expect("release checkpoint");
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        while live
            .state()
            .turns
            .front()
            .is_some_and(|turn| turn.phase == crate::TurnPhase::Waiting)
        {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("send the linked prompt");
    live.state().stop = Some(StopReason::Quit);
    workbench.finish("t", &live, (0, None), Instant::now()).await;

    let message = workbench.store().inbox_row(id).expect("read inbox").expect("message");
    assert_eq!(message.state, crate::event::InboxStatus::Delivered);
    assert_eq!(message.delivered_seq, Some(seq));
}

/// The agent refused a message for its turn and runs it as the next one, and a notice may still open a turn. Send now on
/// a queued message then puts it behind that reserved turn. In front of it, the reserved turn would come up after the
/// message's own, with nothing left for the agent to do: a turn that never ends.
#[tokio::test]
async fn send_now_during_a_notice_goes_behind_a_turn_the_agent_already_has() {
    use crate::steered_notices::{NoticeKind, TurnCause};
    let (workbench, live) = fixture();
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    for cause in [TurnCause::Ordinary, TurnCause::DriverInput(None)] {
        workbench
            .begin_turn("t", &live, false, None, true, cause)
            .expect("open or reserve a turn");
    }
    let reserved = live.state().turns.back().map(|turn| turn.id.clone());
    let mut seqs = vec![];
    for text in ["first", "second"] {
        workbench.queue("t", text).await.expect("queue a message");
        seqs.extend(live.state().turns.back().and_then(|turn| turn.seq));
    }
    live.state()
        .steered_notices
        .push("notice".into(), NoticeKind::Other, None, None, Instant::now());
    workbench.queue_steer("t", seqs[1]).expect("send the second now");

    let state = live.state();
    assert_eq!(state.turns.get(1).map(|turn| turn.id.clone()), reserved);
    let waiting: Vec<_> = state.turns.iter().filter_map(|turn| turn.seq).collect();
    assert_eq!(waiting, [seqs[1], seqs[0]]);
}

mod one_owner;
mod shutdown;
mod stop_in_line;
mod turn_rules;

/// A keyed child that is started again has the id of the deleted one, and counts its messages from the start.
#[tokio::test]
async fn a_kept_message_does_not_get_the_words_of_one_in_a_deleted_session() {
    let (workbench, live) = fixture();
    workbench.inner.live.lock().expect("live registry").clear();
    let record = workbench.record("t").expect("session");
    let keep = |text: &str| {
        let said = serde_json::from_value(json!({"kind": "user", "text": text})).expect("message");
        let seq = workbench.append("t", said).expect("saved message").seq;
        workbench.keep("t", &[seq]).expect("kept message");
        seq
    };
    let old = keep("Old words");
    workbench
        .edit_kept("t", old, "Old words, again", vec![])
        .expect("rewrite");
    workbench.delete_thread_with_options("t", true).await.expect("delete");

    workbench.store().insert_thread(&record).expect("session again");
    assert_eq!(keep("New words"), old, "the number is used again");
    let mut state = live.state();
    workbench.take_back_line("t", &mut state).expect("the line");
    let held = state.turns.front().and_then(|turn| turn.held.as_ref());
    assert!(matches!(held, Some(Say::User { text, .. }) if text == "New words"));
}

#[tokio::test]
async fn the_count_says_how_many_messages_wait() {
    let (workbench, live) = fixture();
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    workbench
        .begin_turn(
            "t",
            &live,
            false,
            None,
            true,
            crate::steered_notices::TurnCause::Ordinary,
        )
        .expect("start a turn");
    assert_eq!(workbench.waiting_message_count("t").expect("count"), 0);
    workbench.queue("t", "one").await.expect("queue");
    workbench.queue("t", "two").await.expect("queue");
    assert_eq!(workbench.waiting_message_count("t").expect("count"), 2);
    let counts = workbench.waiting_message_counts().expect("counts");
    assert_eq!(counts, [("t".to_string(), 2)].into_iter().collect());
}
