use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::*;
use crate::claude::Translator;
use crate::driver::Out;
use crate::store::{Store, test_record};
use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd};

const ALL: u32 = u32::MAX;

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        Box::pin(async { Err("no agent runs here".into()) })
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }

    fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
        None
    }

    fn emit(&self, _: Emit) {}
}

/// An event as the store keeps it.
fn event(body: Value) -> WbEvent {
    serde_json::from_value(body).expect("a stored event")
}

/// A store with session `t` and these events, one second apart.
fn log(events: impl IntoIterator<Item = Value>) -> Store {
    let store = Store::in_memory().expect("store");
    store.insert_thread(&test_record("t", "s")).expect("session");
    for (at, body) in (1..).zip(events) {
        store.append("t", at * 1_000, &event(body)).expect("append");
    }
    store
}

fn start(turn: &str) -> Value {
    json!({"kind": "turnStart", "turnId": turn})
}

fn text(text: &str) -> Value {
    json!({"kind": "text", "id": "m", "text": text, "parent": null})
}

/// As older releases stored it: with no `cursor`.
fn end(turn: &str, status: &str) -> Value {
    json!({"kind": "turnEnd", "turnId": turn, "status": status, "costUsd": 0.5, "durationMs": 1000, "error": null})
}

fn user(text: &str) -> Value {
    json!({"kind": "user", "text": text})
}

fn get(store: &Store, id: &str) -> std::result::Result<Turn, TurnError> {
    read(&store.reader(), "t", id, 0, ALL)
}

fn said(turn: &Turn) -> Option<&str> {
    turn.result.as_ref()?.text.as_deref()
}

/// The stored log of a recorded Claude Code session, as the workbench writes it, and what Claude Code itself said each
/// turn's answer was: its status, the text of its `result` line and the turn's tokens.
fn recorded(lines: &str) -> (Store, Vec<(TurnState, String)>) {
    let mut translator = Translator::default();
    let (mut events, mut turns, mut open) = (Vec::new(), Vec::new(), false);
    for line in lines.lines().filter(|line| !line.trim().is_empty()) {
        let raw: Value = serde_json::from_str(line).expect("a recorded line");
        for out in translator.line(line) {
            let own = match &out {
                Out::Event(event) => {
                    !event.is_report() && event.parent().is_none() && !matches!(event, WbEvent::Notice { .. })
                }
                Out::Call { parent, .. } => parent.is_none(),
                Out::Result { .. } => true,
                _ => continue,
            };
            let id = format!("turn_{}", turns.len());
            if own && !open {
                events.push(start(&id));
                open = true;
            }
            match out {
                Out::Event(event) => events.push(serde_json::to_value(event).expect("JSON")),
                Out::Call { model, usage, parent } => events.push(json!({
                    "kind": "usage", "model": model, "inputTokens": usage.input_tokens,
                    "outputTokens": usage.output_tokens, "cacheReadTokens": usage.cache_read_tokens,
                    "cacheWriteTokens": usage.cache_write_tokens, "costUsd": 0.1, "parent": parent,
                })),
                Out::Result { error, interrupted, .. } => {
                    let (status, state) = match error {
                        _ if interrupted => ("interrupted", TurnState::Interrupted),
                        Some(_) => ("error", TurnState::Failed),
                        None => ("completed", TurnState::Done),
                    };
                    events.push(end(&id, status));
                    turns.push((state, raw["result"].as_str().unwrap_or_default().to_owned()));
                    open = false;
                }
                _ => {}
            }
        }
    }
    (log(events), turns)
}

/// Each finished turn of the recorded sessions answers with the text Claude Code gave as that turn's result. The
/// recordings have sub-agents that write between and inside the turns, and turns that were stopped.
#[test]
fn a_recorded_sessions_turns_answer_with_the_agents_own_results() {
    for (name, lines, least) in [
        (
            "nested agents",
            include_str!("../tests/fixtures/claude-2.1.292-nested-agents.jsonl"),
            3,
        ),
        (
            "sub-agent approval",
            include_str!("../tests/fixtures/claude-2.1.292-subagent-approval.jsonl"),
            2,
        ),
        (
            "interrupt",
            include_str!("../tests/fixtures/claude-2.1.292-interrupt.jsonl"),
            2,
        ),
        (
            "stop cascade",
            include_str!("../tests/fixtures/claude-2.1.292-stop-cascade.jsonl"),
            1,
        ),
    ] {
        let (store, turns) = recorded(lines);
        let mut done = 0;
        for (index, (state, result)) in turns.iter().enumerate() {
            let turn = get(&store, &format!("turn_{index}")).expect("the turn");
            assert_eq!(turn.state, *state, "{name}, turn {index}");
            if *state == TurnState::Done {
                done += 1;
                assert_eq!(said(&turn), Some(result.as_str()), "{name}, turn {index}");
                let usage = turn.result.and_then(|result| result.usage).expect("usage");
                assert!(usage.output_tokens > 0, "{name}, turn {index}");
            }
        }
        assert!(done >= least, "{name}: {done} finished turns");
    }
}

#[test]
fn a_page_never_cuts_a_character_and_refuses_an_offset_that_does() {
    let page =
        |offset, units| text_page("ab😀cd😀", offset, units).map(|page| (page.text.clone(), page.length, page.next));
    assert_eq!(page(0, 3), Some(("ab".into(), 8, Some(2))));
    assert_eq!(page(2, 3), Some(("😀c".into(), 8, Some(5))));
    assert_eq!(page(5, 3), Some(("d😀".into(), 8, None)));
    assert_eq!(page(8, 3), Some((String::new(), 8, None)), "the end is a place too");
    assert_eq!(page(3, 3), None, "inside a character");
    assert_eq!(page(9, 3), None, "past the end");
    assert_eq!(
        page(2, 1),
        Some(("😀".into(), 8, Some(4))),
        "never an empty page before the end"
    );
    assert_eq!(
        text_page("", 0, 3).map(|page| (page.length, page.next)),
        Some((0, None))
    );
}

#[test]
fn a_one_megabyte_answer_reads_whole_in_pages() {
    let answer: String = "Zeile é 😀 done.\n".repeat(60_000);
    assert!(answer.len() > 1 << 20);
    let store = log([start("turn_a"), text(&answer), end("turn_a", "completed")]);
    let (mut whole, mut offset, mut pages) = (String::new(), 0, 0);
    loop {
        let turn = read(&store.reader(), "t", "turn_a", offset, 100_000).expect("a page");
        let result = turn.result.expect("a result");
        assert_eq!(result.text_length, Some(answer.encode_utf16().count() as u32));
        let text = result.text.expect("text");
        assert!(text.encode_utf16().count() <= 100_000);
        whole += &text;
        pages += 1;
        match result.next_offset {
            Some(next) => offset = next,
            None => break,
        }
    }
    assert!(whole == answer, "the pages join into the answer");
    assert!(pages > 1);
    let past = answer.encode_utf16().count() as u32 + 1;
    assert_eq!(
        read(&store.reader(), "t", "turn_a", past, 100_000),
        Err(TurnError::Offset)
    );
}

/// A turn's result is what happened inside it: not the turn before, nor work after it ended.
#[test]
fn a_turns_result_is_its_own() {
    let usage = |tokens: u64, parent: Option<&str>| {
        json!({"kind": "usage", "model": "m", "inputTokens": tokens, "outputTokens": 1, "cacheReadTokens": 2,
            "cacheWriteTokens": 3, "costUsd": 0.1, "parent": parent})
    };
    let store = log([
        start("turn_a"),
        text("first"),
        usage(10, None),
        usage(20, Some("agent")),
        end("turn_a", "completed"),
        usage(400, Some("agent")),
        start("turn_b"),
        end("turn_b", "error"),
        start("turn_c"),
        text("so far"),
    ]);
    let first = get(&store, "turn_a").expect("first");
    assert_eq!(first.started_at, Some(Time("1970-01-01T00:00:01.000Z".into())));
    assert_eq!(first.ended_at, Some(Time("1970-01-01T00:00:05.000Z".into())));
    let result = first.result.expect("a result");
    assert_eq!(result.cost_usd, Some(0.5));
    assert_eq!(
        result.usage,
        Some(Usage {
            input_tokens: 30,
            output_tokens: 2,
            cache_read_tokens: 4,
            cache_write_tokens: 6
        })
    );
    let failed = get(&store, "turn_b").expect("failed");
    assert_eq!((failed.state.clone(), said(&failed)), (TurnState::Failed, None));
    assert_eq!(failed.result.and_then(|result| result.usage), None);
    let running = get(&store, "turn_c").expect("running");
    assert_eq!((running.state, running.result), (TurnState::Running, None));
    assert_eq!(get(&store, "turn_d"), Err(TurnError::NotFound));
}

/// A log whose turn never got its end, as after a crash the host did not clean up: the next turn's start ends it.
#[test]
fn a_turn_with_no_end_does_not_run_forever() {
    let store = log([
        start("turn_a"),
        text("half"),
        start("turn_b"),
        text("other"),
        end("turn_b", "completed"),
    ]);
    let turn = get(&store, "turn_a").expect("the turn");
    assert_eq!(
        (turn.state.clone(), said(&turn)),
        (TurnState::Interrupted, Some("half"))
    );
}

#[test]
fn a_messages_id_answers_with_what_became_of_the_message() {
    let store = log([
        start("turn_a"),
        user("waits"),               // 2
        user("taken back"),          // 3
        user("joins"),               // 4
        user("the run ends first"),  // 5
        user("read after the turn"), // 6
        json!({"kind": "queueCancel", "seq": 3}),
        json!({"kind": "queueSteer", "seq": 4}),
        json!({"kind": "queueSteer", "seq": 6}),
        json!({"kind": "queueDropped", "seq": 5}),
        text("answer to both"),
        end("turn_a", "completed"),
        json!({"kind": "read", "seq": 6}),
    ]);
    store.owe_turn("t", 2, 2_000).expect("owed");
    let of = |seq| get(&store, &message_turn_id("t", seq)).expect("the message's turn");
    assert_eq!(of(2).state, TurnState::Queued);
    for (seq, at) in [(3, 7), (5, 10)] {
        let gone = of(seq);
        assert_eq!((gone.state, gone.result), (TurnState::Interrupted, None));
        assert_eq!(gone.ended_at, Some(wire_time(at * 1_000)));
    }
    let joined = of(4);
    assert_eq!(joined.id, message_turn_id("t", 4), "the id that was asked about");
    assert_eq!(
        (joined.state.clone(), said(&joined)),
        (TurnState::Done, Some("answer to both"))
    );
    // Read once the turn had ended: its own turn is about to start, then it does.
    assert_eq!(of(6).state, TurnState::Running);
    for body in [start("turn_b"), text("a later answer"), end("turn_b", "completed")] {
        store.append("t", 20_000, &event(body)).expect("append");
    }
    assert_eq!(said(&of(6)), Some("a later answer"));
    // A message an older release logged and answered: nobody was given an id for it.
    store.append("t", 21_000, &event(user("old"))).expect("append");
    let old = store.last_event_seq("t").expect("seq");
    assert_eq!(get(&store, &message_turn_id("t", old)), Err(TurnError::NotFound));
}

#[tokio::test(start_paused = true)]
async fn a_wait_ends_with_the_turn_or_with_its_time() {
    let wb = Workbench::new(log([start("turn_a")]), Arc::new(Quiet), Config::default()).expect("a workbench");
    // Opening the workbench closes nothing here: the session's row says it is idle.
    let args = |wait_ms| GetTurnArgs {
        session: "t".into(),
        turn: "turn_a".into(),
        offset: None,
        wait_ms: Some(wait_ms),
    };
    let limits = Limits {
        turn_wait_ms: Some(60_000),
        ..Limits::default()
    };
    let began = tokio::time::Instant::now();
    let turn = wb.turn(&args(12_000), &limits).await.expect("the turn");
    assert_eq!(turn.state, TurnState::Running);
    assert_eq!(began.elapsed().as_secs(), 12, "the wait it asked for");
    let short = Limits {
        turn_wait_ms: Some(3_000),
        ..Limits::default()
    };
    let began = tokio::time::Instant::now();
    wb.turn(&args(12_000), &short).await.expect("the turn");
    assert_eq!(began.elapsed().as_secs(), 3, "never past the server's limit");

    let began = tokio::time::Instant::now();
    let waiting = nexus_task::spawn({
        let (wb, args) = (wb.clone(), args(60_000));
        async move { wb.turn(&args, &limits).await }
    });
    // The clock moves only while nothing else can run, so the wait is asleep when this ends.
    tokio::time::sleep(Duration::from_millis(1)).await;
    wb.append("t", event(end("turn_a", "completed"))).expect("the end");
    let turn = waiting.await.expect("the wait").expect("the turn");
    assert_eq!(turn.state, TurnState::Done);
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "the end woke it, not the clock"
    );
}
