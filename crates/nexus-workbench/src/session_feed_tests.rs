use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures::future::BoxFuture;
use serde_json::{Value, json};

use super::*;
use crate::driver::{Out, Protocol, Say};
use crate::event::{ThreadStatus, Usage};
use crate::session_log::Kept;
use crate::store::{Store, test_record};
use crate::test_live::live_in;
use crate::{Config, Emit, Host, Launch, LaunchRequest, Live, ProcessEnd};

struct Quiet;

impl Host for Quiet {
    fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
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
    fn say_with_seq(&mut self, _: Say, _seq: Option<i64>) -> Vec<Out> {
        vec![]
    }
    fn read(&mut self, _: &str) -> Vec<Out> {
        vec![]
    }
}

fn event(body: Value) -> WbEvent {
    serde_json::from_value(body).expect("a stored event")
}

fn asks(id: &str) -> WbEvent {
    event(json!({"kind": "approval", "requestId": id, "tool": "Bash", "input": {"command": "ls"}, "suggestions": []}))
}

fn answered(id: &str) -> WbEvent {
    event(json!({"kind": "approvalResolved", "requestId": id, "decision": "allow", "message": null}))
}

fn turn_starts(id: &str) -> WbEvent {
    event(json!({"kind": "turnStart", "turnId": id}))
}

fn turn_ends(id: &str) -> WbEvent {
    event(
        json!({"kind": "turnEnd", "turnId": id, "status": "completed", "costUsd": null, "durationMs": 1,
        "error": null}),
    )
}

/// Session `t` with an agent that runs, and no event yet.
fn session() -> (Workbench, Arc<Live>) {
    let config = Config {
        scope: "s".into(),
        ..Config::default()
    };
    let store = Store::in_memory().expect("a store");
    let workbench = Workbench::new(store, Arc::new(Quiet), config).expect("a workbench");
    let mut record = test_record("t", "s");
    record.summary.status = ThreadStatus::Running;
    workbench.store().insert_thread(&record).expect("a session");
    let (live, _input) = live_in(Box::new(Silent), "s");
    let agents = &workbench.inner.live;
    agents.lock().expect("the agents").insert("t".into(), live.clone());
    (workbench, live)
}

fn say(workbench: &Workbench, events: impl IntoIterator<Item = WbEvent>) {
    for event in events {
        workbench.append("t", event).expect("append");
    }
}

fn texts(count: usize) -> impl Iterator<Item = WbEvent> {
    (0..count).map(|n| event(json!({"kind": "text", "id": format!("m_{n}"), "text": "word", "parent": null})))
}

/// The live state for an app that has every event.
fn live_state(workbench: &Workbench) -> SessionLive {
    let head = workbench.reader().latest_event_seq("t").expect("the head");
    let feed = workbench.feed_session("t", head.unsigned_abs()).expect("a read");
    let (mut feed, _) = feed.expect("a session");
    match feed.next(workbench, true).expect("a read") {
        Feed::Live(live) => *live,
        other => panic!("not the live state: {other:?}"),
    }
}

fn prompts(live: &SessionLive) -> Vec<&str> {
    live.prompts.iter().map(|prompt| prompt.request_id.as_str()).collect()
}

/// What `read` costs SQLite, in steps of its machine. It is the same on every computer, however busy.
fn steps(workbench: &Workbench, read: impl Fn()) -> u64 {
    // The reads come first, so that the steps have no preparation of a statement in them.
    read();
    let steps = Arc::new(AtomicU64::new(0));
    let count = |counter: Option<Arc<AtomicU64>>| {
        for db in workbench.reader().idle_dbs().iter_mut() {
            let set = match counter.clone() {
                Some(steps) => db.progress_handler(1, Some(move || steps.fetch_add(1, Ordering::Relaxed) == u64::MAX)),
                None => db.progress_handler(0, None::<fn() -> bool>),
            };
            set.expect("a counter");
        }
    };
    count(Some(steps.clone()));
    read();
    count(None);
    steps.load(Ordering::Relaxed)
}

/// One turn of `rows` events under way, with a prompt that waits since its start.
fn long_turn(rows: usize) -> Workbench {
    let (workbench, _) = session();
    say(&workbench, [turn_starts("tu_1"), asks("r_1")]);
    say(&workbench, texts(rows));
    workbench
}

/// An app that opens a session waits for the live state after the last event. It must not wait longer because the
/// session is long.
#[test]
fn the_live_state_reads_as_much_of_a_long_session_as_of_a_short_one() {
    let cost = |rows| {
        let workbench = long_turn(rows);
        let started = std::time::Instant::now();
        let live = live_state(&workbench);
        let took = started.elapsed();
        assert_eq!(prompts(&live), ["r_1"]);
        assert_eq!(live.turn.expect("a turn").id, "tu_1");
        let steps = steps(&workbench, || drop(live_state(&workbench)));
        println!("{rows} rows: {steps} steps, {took:?}");
        steps
    };
    let (short, long) = (cost(20), cost(11_200));
    assert_eq!(long, short);
}

/// What the run remembers is what a search of its log finds, after every event.
#[test]
fn the_live_state_is_what_the_log_says() {
    let (workbench, _) = session();
    let steps: [(WbEvent, &[&str], Option<&str>); 8] = [
        (turn_starts("tu_1"), &[], Some("tu_1")),
        (asks("r_1"), &["r_1"], Some("tu_1")),
        (asks("r_2"), &["r_1", "r_2"], Some("tu_1")),
        (answered("r_1"), &["r_2"], Some("tu_1")),
        (asks("r_1"), &["r_2", "r_1"], Some("tu_1")),
        (answered("r_2"), &["r_1"], Some("tu_1")),
        (turn_ends("tu_1"), &["r_1"], None),
        (turn_starts("tu_2"), &["r_1"], Some("tu_2")),
    ];
    for (event, open, turn) in steps {
        say(&workbench, [event]);
        let live = live_state(&workbench);
        assert_eq!(prompts(&live), open);
        assert_eq!(live.turn.as_ref().map(|turn| turn.id.as_str()), turn);
        let logged = crate::open_prompts::of(workbench.reader(), "t").expect("the log");
        let ids: Vec<_> = logged.iter().map(|prompt| prompt.request_id.as_str()).collect();
        assert_eq!(ids, open);
        let logged = crate::session_rows::current_turn(&Kept(workbench.reader(), "t")).expect("the log");
        assert_eq!(live.turn, logged);
    }
}
