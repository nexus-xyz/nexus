//! The turn Claude Code owes after a background sub-agent ends is given up at [`OWED_GRACE`], on time: the session
//! stops showing as at work in the background then, not at the next minute's sweep.

use std::sync::Mutex;

use futures::future::BoxFuture;
use serde_json::json;

use super::*;
use crate::driver::{Out, Protocol};
use crate::event::Usage;
use crate::store::Store;
use crate::test_live::{live_in, test_live};
use crate::{Config, Host, Input, Launch, LaunchRequest, ProcessEnd};

/// Keeps each session summary the workbench sends.
#[derive(Default)]
struct Shown(Mutex<Vec<ThreadSummary>>);

impl Host for Shown {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, crate::Result<Launch>> {
        Box::pin(async { panic!("no agent starts here") })
    }
    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
    fn price(&self, _: &str, _: &Usage) -> Option<f64> {
        None
    }
    fn emit(&self, emit: Emit) {
        if let Emit::Thread(thread) = emit {
            self.0.lock().expect("shown").push(*thread);
        }
    }
}

struct Silent;

impl Protocol for Silent {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }
    fn say_with_seq(&mut self, _: Say, _seq: Option<i64>) -> Vec<Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

/// A workbench with an idle Claude Code session `t`, its agent running.
fn fixture() -> (Workbench, Arc<Shown>, Arc<Live>) {
    let (live, _input) = test_live(Silent);
    let (wb, shown) = fixture_with_live(live.clone());
    (wb, shown, live)
}

fn fixture_with_live(live: Arc<Live>) -> (Workbench, Arc<Shown>) {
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
    let shown = Arc::new(Shown::default());
    let wb = Workbench::new(
        store,
        shown.clone(),
        Config {
            scope: "scope".into(),
            ..Config::default()
        },
    )
    .expect("a workbench");
    wb.inner.live.lock().expect("live registry").insert("t".into(), live);
    (wb, shown)
}

fn last_in_background(shown: &Shown) -> bool {
    shown
        .0
        .lock()
        .expect("shown")
        .iter()
        .rev()
        .find(|thread| thread.id == "t")
        .expect("t was shown")
        .in_background
}

#[tokio::test(start_paused = true)]
async fn an_owed_turn_that_never_comes_ends_at_the_grace() {
    let (wb, shown, live) = fixture();
    wb.agent_task_ended("t", &live);
    assert_eq!(live.state().owed, 1);
    assert!(last_in_background(&shown), "it owes a turn: it still works");

    // A second sub-agent ends half way: the turn owed now ends a full grace after it.
    tokio::time::sleep(OWED_GRACE / 2).await;
    wb.agent_task_ended("t", &live);
    tokio::time::sleep(OWED_GRACE / 2 + Duration::from_millis(10)).await;
    assert_eq!(live.state().owed, 2, "the first end's grace was renewed");

    tokio::time::sleep(OWED_GRACE / 2).await;
    assert_eq!(live.state().owed, 0);
    assert!(!last_in_background(&shown), "the app is told at once");
}

#[tokio::test(start_paused = true)]
async fn a_notice_deadline_releases_the_persons_parked_prompt_without_a_sweep() {
    let (wb, _, live) = fixture();
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
        state.steered_notices.push(
            "unanswered notice".into(),
            crate::steered_notices::NoticeKind::Watch,
            None,
            Some("previous turn".into()),
            tokio::time::Instant::now().into_std(),
        );
        state.steered_notices.sent("unanswered notice");
    }
    wb.arm_notice_expiry("t", &live);
    let text = "Question from the person";
    let row = wb
        .append(
            "t",
            WbEvent::User {
                text: text.into(),
                images: vec![],
                from: None,
                inbox_ids: vec![],
            },
        )
        .expect("log the person's message");
    assert!(
        wb.begin_turn(
            "t",
            &live,
            true,
            Some((
                Say::User {
                    text: text.into(),
                    images: vec![]
                },
                row.seq
            )),
            true,
            crate::steered_notices::TurnCause::Ordinary,
        )
        .expect("accept the person's message")
    );
    tokio::time::sleep(OWED_GRACE - Duration::from_secs(1)).await;
    assert!(live.state().paused, "the notice still holds the prompt");
    assert!(live.state().turns.front().is_some_and(|turn| turn.held.is_some()));

    tokio::time::sleep(Duration::from_secs(2)).await;
    let state = live.state();
    assert!(!state.paused);
    assert!(state.turns.front().is_some_and(|turn| turn.held.is_none()));
    assert!(!state.steered_notices.holds());
}

fn insert_child(wb: &Workbench, status: ThreadStatus) -> ThreadRecord {
    let mut parent = wb.reader().thread("t").expect("read parent").expect("parent");
    parent.summary.orchestration = true;
    wb.store().save_thread(&parent).expect("save parent");
    let mut child = parent;
    child.summary.id = "child".into();
    child.summary.parent_thread_id = Some("t".into());
    child.native_id = "native-child".into();
    child.summary.status = status;
    wb.store().insert_thread(&child).expect("save child");
    child
}

fn finished_child(wb: &Workbench, answer: &str) -> (ThreadRecord, i64) {
    let child = insert_child(wb, ThreadStatus::Idle);
    let turn_id = "turn".to_owned();
    for event in [
        WbEvent::User {
            text: "Do the work".into(),
            images: vec![],
            from: Some(Sender::Session {
                thread_id: "t".into(),
                title: "Parent".into(),
            }),
            inbox_ids: vec![],
        },
        WbEvent::TurnStart {
            turn_id: turn_id.clone(),
        },
        WbEvent::Text {
            id: "answer".into(),
            text: answer.into(),
            parent: None,
        },
        WbEvent::TurnEnd {
            turn_id,
            status: TurnStatus::Completed,
            cost_usd: None,
            duration_ms: 0,
            error: None,
            cursor: None,
        },
    ] {
        wb.append("child", event).expect("child event");
    }
    let seq = wb.last_end("child").expect("read end").expect("turn end").seq;
    (child, seq)
}

#[tokio::test]
async fn a_wait_from_an_old_run_cannot_authorize_a_result_read() {
    let (wb, _, old_run) = fixture();
    let answer = "&".repeat(2_000);
    let (child, seq) = finished_child(&wb, &answer);
    let end = wb.turn_end_through("child", seq).expect("read end").expect("turn end");
    let view = wb.view(child).expect("child view");
    let result = wb.result_of(&view, &end, Some("t")).expect("result");
    wb.links().slots.insert(
        "t".into(),
        Slot {
            id: 1,
            run: Arc::downgrade(&old_run),
            receipt: "r_1".into(),
            covered: vec!["child".into()],
            open: false,
            results: vec![result.result.clone()],
            setup_authority: None,
            used: 0,
            notify: Arc::new(Notify::new()),
        },
    );
    let read = || wb.read_session_result("t", "child", end.seq, 0);
    assert_eq!(read().expect("current wait").text, answer);

    // Model a wait inserted by a request that resumed after its run was unregistered.
    let (new_run, _input) = test_live(Silent);
    wb.inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), new_run.clone());
    assert_eq!(read().expect_err("stale wait").code, OrchCode::BadInput);
    wb.links().slots.get_mut("t").expect("slot").run = Arc::downgrade(&new_run);
    assert_eq!(read().expect("replacement run's wait").text, answer);
    wb.links().slots.get_mut("t").expect("slot").run = Arc::downgrade(&old_run);

    let batch = wb
        .append(
            "t",
            WbEvent::User {
                text: batch_text(&[result.result]),
                images: vec![],
                from: Some(Sender::Session {
                    thread_id: "child".into(),
                    title: "Child".into(),
                }),
                inbox_ids: vec![],
            },
        )
        .expect("log a delivered batch");
    wb.append("t", WbEvent::Read { seq: batch.seq }).expect("log the read");
    assert_eq!(read().expect("kept delivery").text, answer);
}

struct Prompts;

impl Protocol for Prompts {
    fn open(&mut self) -> Vec<Out> {
        vec![]
    }
    fn say_with_seq(&mut self, say: Say, _: Option<i64>) -> Vec<Out> {
        match say {
            Say::User { text, .. } => vec![Out::Reply(text)],
            _ => vec![],
        }
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

fn waiting_inbox_and_result() -> (
    Workbench,
    Arc<Live>,
    tokio::sync::mpsc::UnboundedReceiver<Input>,
    i64,
    i64,
) {
    let (live, input) = live_in(Box::new(Prompts), "scope");
    let (wb, _) = fixture_with_live(live.clone());
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    let (_, result) = finished_child(&wb, "Finished");
    let inbox = wb
        .inbox_accept(
            "child",
            "Child",
            "t",
            InboxRelation::Notice,
            "Inbox notice",
            super::super::inbox::Taken::NOTICE,
        )
        .expect("queue a notice");
    (wb, live, input, inbox.0, result)
}

async fn next_prompt(input: &mut tokio::sync::mpsc::UnboundedReceiver<Input>) -> String {
    let Some(Input::Line(text)) = tokio::time::timeout(Duration::from_secs(5), input.recv())
        .await
        .expect("a prompt should reach the driver")
    else {
        panic!("the driver closed")
    };
    text
}

#[tokio::test]
async fn an_empty_inbox_pump_hands_the_idle_run_back_to_results() {
    let (wb, live, mut input, inbox, result) = waiting_inbox_and_result();
    let gate = wb.creation_gate(&super::super::halts::message_gate("t"));
    let locked = gate.lock().await;
    live.state().settling_turn = true;
    wb.child_moved("child");
    assert!(
        input.try_recv().is_err(),
        "the result waits for the parent to finish settling"
    );

    live.state().settling_turn = false;
    wb.turn_ended("t", &live, None, TurnStatus::Completed);
    assert!(input.try_recv().is_err(), "the inbox has the first turn");

    let row = wb.store().inbox_pending("t", 1).expect("waiting messages").remove(0);
    assert_eq!(row.id, inbox);
    assert!(wb.inbox_cancel(&row).expect("cancel the notice"));
    drop(locked);
    assert_eq!(framed(&next_prompt(&mut input).await), [("child".into(), result)]);
    assert!(input.try_recv().is_err(), "one result turn");
}

#[tokio::test]
async fn a_watch_notice_releasing_its_hold_gives_the_inbox_first_turn() {
    use crate::steered_notices::NoticeKind;

    let (wb, live, mut input, _, result) = waiting_inbox_and_result();
    let text = "Watched command ended";
    {
        let mut state = live.state();
        state
            .steered_notices
            .push(text.into(), NoticeKind::Watch, None, None, Instant::now());
        state.steered_notices.sent(text);
    }
    assert!(live.state().steered_notices.holds());
    wb.handle("t", &live, Out::NoticeInjected { text: text.into() })
        .expect("release the watch notice hold");
    assert!(next_prompt(&mut input).await.contains("Inbox notice"));

    wb.handle(
        "t",
        &live,
        Out::Result {
            total_cost_usd: None,
            duration_ms: 0,
            error: None,
            interrupted: false,
            context_window: None,
        },
    )
    .expect("finish the inbox turn");
    assert_eq!(framed(&next_prompt(&mut input).await), [("child".into(), result)]);
}

#[tokio::test(start_paused = true)]
async fn an_unspawned_child_keeps_the_wait_open_for_its_first_result() {
    use crate::steered_notices::TurnCause;
    use futures::FutureExt;

    let (wb, _, parent) = fixture();
    parent.state().spawned = true;
    assert!(
        wb.begin_turn("t", &parent, false, None, true, TurnCause::Ordinary)
            .expect("parent turn")
    );
    insert_child(&wb, ThreadStatus::Starting);
    // Workbench::start registers the live run before it records the first turn.
    let (child, _input) = live_in(Box::new(Silent), "scope");
    wb.inner
        .live
        .lock()
        .expect("live registry")
        .insert("child".into(), child.clone());
    let mut waiting = std::pin::pin!(wb.wait_children("t", Wait::default()));
    if let Some(answer) = waiting.as_mut().now_or_never() {
        panic!("the wait answered before the first turn: {answer:?}");
    }

    assert!(
        wb.begin_turn("child", &child, false, None, false, TurnCause::Ordinary)
            .expect("child turn")
    );
    child.state().spawned = true;
    child.state().initialized = true;
    wb.append(
        "child",
        WbEvent::Text {
            id: "answer".into(),
            text: "Finished".into(),
            parent: None,
        },
    )
    .expect("child message");
    wb.handle(
        "child",
        &child,
        Out::Result {
            total_cost_usd: None,
            duration_ms: 0,
            error: None,
            interrupted: false,
            context_window: None,
        },
    )
    .expect("finish the child turn");
    let end = wb.last_end("child").expect("read end").expect("turn end");
    let answer = waiting.await.expect("child result");
    assert!(!answer.timed_out && !answer.superseded, "{answer:?}");
    assert_eq!(answer.results.len(), 1, "{answer:?}");
    assert_eq!(answer.results[0].session_id, "child");
    assert_eq!(answer.results[0].last_message, "Finished");
    assert_eq!(answer.results[0].seq, end.seq);
    assert_eq!(answer.results[0].status, ResultStatus::Completed);

    // After the parent reads the result, the idle child no longer holds a wait open.
    wb.tool_result_logged("t", &answer.text());
    let idle = wb
        .wait_children("t", Wait::default())
        .now_or_never()
        .expect("immediate answer")
        .expect("idle child");
    assert!(
        idle.results.is_empty() && !idle.timed_out && !idle.superseded,
        "{idle:?}"
    );
}
