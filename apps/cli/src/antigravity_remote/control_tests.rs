use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_workbench::event::{Decision, WbEvent};
use nexus_workbench::session_sync::control::Action;
use rusqlite::Connection;
use tokio::sync::mpsc;

use super::*;

const PROMPT: i64 = 14;
const REPLY: i64 = 15;
const TOOL_RESULT: i64 = 132;
const WAITING: i64 = 9;

/// The terminal's input, kept for the test to read.
#[derive(Clone, Default)]
struct Screen(Arc<Mutex<Vec<u8>>>);

impl Write for Screen {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("screen").extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Screen {
    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().expect("screen"))
    }
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn delimited(field: u64, bytes: &[u8], out: &mut Vec<u8>) {
    varint((field << 3) | 2, out);
    varint(bytes.len() as u64, out);
    out.extend(bytes);
}

/// A step's payload as agy writes it: its time (5.1) and, for a tool result, its call (5.4).
fn payload(at_ms: i64, call: Option<(&str, &str)>) -> Vec<u8> {
    let mut time = Vec::new();
    varint(1 << 3, &mut time);
    varint((at_ms / 1000) as u64, &mut time);
    varint(2 << 3, &mut time);
    varint(((at_ms % 1000) * 1_000_000) as u64, &mut time);
    let mut metadata = Vec::new();
    delimited(1, &time, &mut metadata);
    if let Some((id, input)) = call {
        let mut named = Vec::new();
        delimited(1, id.as_bytes(), &mut named);
        delimited(2, b"run_command", &mut named);
        delimited(3, input.as_bytes(), &mut named);
        delimited(4, &named, &mut metadata);
    }
    let mut out = Vec::new();
    delimited(5, &metadata, &mut out);
    out
}

/// agy's profile folder with one conversation database, removed when the value drops.
struct Agy {
    profile: PathBuf,
    id: String,
}

impl Drop for Agy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

impl Agy {
    fn new() -> Agy {
        let profile = std::env::temp_dir().join(format!("nexus-agy-control-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(profile.join("conversations")).expect("dir");
        let agy = Agy {
            profile,
            id: uuid::Uuid::new_v4().to_string(),
        };
        agy.db()
            .execute_batch(
                "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL \
                 DEFAULT 0,`step_payload` blob,PRIMARY KEY (`idx`));
                 CREATE TABLE `executor_metadata` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));",
            )
            .expect("tables");
        agy
    }

    fn db(&self) -> Connection {
        Connection::open(self.profile.join("conversations").join(format!("{}.db", self.id))).expect("open")
    }

    fn step(&self, idx: i64, kind: i64, status: i64, payload: Vec<u8>) {
        self.db()
            .execute(
                "INSERT OR REPLACE INTO steps (idx, step_type, status, step_payload) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![idx, kind, status, payload],
            )
            .expect("step");
    }

    fn settle(&self, idx: i64, status: i64) {
        self.db()
            .execute(
                "UPDATE steps SET status = ?2 WHERE idx = ?1",
                rusqlite::params![idx, status],
            )
            .expect("status");
    }

    /// The turn ended with step `last` (`executor_metadata` field 3).
    fn turn_ended(&self, last: u64) {
        let mut data = Vec::new();
        varint(3 << 3, &mut data);
        varint(last, &mut data);
        self.db()
            .execute(
                "INSERT INTO executor_metadata (idx, data) VALUES ((SELECT COUNT(*) FROM executor_metadata), ?1)",
                rusqlite::params![data],
            )
            .expect("turn end");
    }

    /// A turn the person started during the run, waiting for approval of `touch a.txt` (step 2).
    fn asking(&self) {
        let now = crate::session_log::now_ms() + 1000;
        self.step(0, PROMPT, 3, payload(now, None));
        self.step(1, REPLY, 3, payload(now, None));
        self.step(
            2,
            TOOL_RESULT,
            WAITING,
            payload(
                now,
                Some((
                    "call_1",
                    r#"{"CommandLine":"touch a.txt","toolSummary":"Create a.txt"}"#,
                )),
            ),
        );
    }
}

struct Run {
    agy: Agy,
    control: Control,
    screen: Screen,
    events: mpsc::UnboundedReceiver<WbEvent>,
}

fn run() -> Run {
    run_stopping_within(STOPPING)
}

fn run_stopping_within(stopping: Duration) -> Run {
    let agy = Agy::new();
    let control = Control::stopping_within(agy.profile.clone(), stopping);
    let (tx, events) = mpsc::unbounded_channel();
    control.attach_events(tx);
    let screen = Screen::default();
    control.terminal(Box::new(screen.clone()));
    control.paste(true);
    lock(&control.0.state).database = super::super::database(&agy.profile, &agy.id);
    Run {
        agy,
        control,
        screen,
        events,
    }
}

impl Run {
    fn events(&mut self) -> Vec<WbEvent> {
        let mut out = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            out.push(event);
        }
        out
    }

    fn perform(&self, action: Action) -> Result<(), String> {
        self.control.apply(action)
    }

    fn approve(&self, request_id: &str, decision: Decision) -> Result<(), String> {
        self.perform(Action::Approve {
            request_id: request_id.into(),
            decision,
            message: None,
            answers: None,
        })
    }

    /// The approval the last pass opened: its request id.
    fn asked(&mut self) -> String {
        self.control.pass();
        let events = self.events();
        let [
            WbEvent::Approval {
                request_id,
                tool,
                description,
                ..
            },
        ] = events.as_slice()
        else {
            panic!("one approval: {events:?}");
        };
        assert_eq!(
            (tool.as_str(), description.as_deref()),
            ("run_command", Some("Create a.txt"))
        );
        request_id.clone()
    }
}

fn resolved(events: &[WbEvent]) -> Vec<Decision> {
    events
        .iter()
        .filter_map(|event| match event {
            WbEvent::ApprovalResolved { decision, .. } => Some(*decision),
            _ => None,
        })
        .collect()
}

#[test]
fn the_phone_allows_once_with_agys_first_choice() {
    let mut run = run();
    run.agy.asking();
    let id = run.asked();
    run.approve(&id, Decision::AllowSession).expect("allowed");
    assert_eq!(run.screen.take(), b"1");
    assert_eq!(resolved(&run.events()), vec![Decision::Allow]);
    // agy runs the command: the step settles, and the approval is not closed twice.
    run.agy.settle(2, 3);
    run.control.pass();
    assert!(run.events().is_empty());
    assert_eq!(run.approve(&id, Decision::Allow), Err(WITHDRAWN.into()));
}

#[test]
fn the_phone_denies_with_esc() {
    let mut run = run();
    run.agy.asking();
    let id = run.asked();
    run.approve(&id, Decision::Deny).expect("denied");
    assert_eq!(run.screen.take(), b"\x1b");
    assert_eq!(resolved(&run.events()), vec![Decision::Deny]);
}

#[test]
fn an_answer_at_the_computer_wins_and_closes_the_approval() {
    let mut run = run();
    run.agy.asking();
    let id = run.asked();
    run.control.typed(b"\x1b[B").expect("typed");
    assert_eq!(run.approve(&id, Decision::Allow), Err(ANSWERING.into()));
    run.control.typed(b"4").expect("typed");
    run.agy.settle(2, 7);
    run.control.pass();
    assert_eq!(resolved(&run.events()), vec![Decision::Deny]);
    assert_eq!(run.screen.take(), b"\x1b[B4", "only the person's keys reached agy");
}

#[test]
fn agy_asks_about_the_oldest_call_first() {
    let mut run = run();
    run.agy.asking();
    let first = run.asked();
    let now = crate::session_log::now_ms() + 1000;
    run.agy.step(
        3,
        TOOL_RESULT,
        WAITING,
        payload(
            now,
            Some((
                "call_2",
                r#"{"CommandLine":"touch b.txt","toolSummary":"Create a.txt"}"#,
            )),
        ),
    );
    let second = run.asked();
    assert_eq!(run.approve(&second, Decision::Allow), Err(EARLIER.into()));
    run.approve(&first, Decision::Allow).expect("first");
    run.approve(&second, Decision::Allow).expect("then the second");
    assert_eq!(run.screen.take(), b"11");
}

#[test]
fn the_phone_sends_only_once_agy_took_a_prompt_during_this_run() {
    let mut run = run();
    let send = |run: &Run| {
        run.perform(Action::Send {
            text: "run the tests\u{7}".into(),
        })
    };
    // A conversation resumed from before the run: agy may still ask about the folder.
    run.agy.step(0, PROMPT, 3, payload(1_000, None));
    run.agy.turn_ended(0);
    run.control.pass();
    assert_eq!(send(&run), Err(STARTING.into()));
    assert!(run.screen.take().is_empty());

    run.agy
        .step(1, PROMPT, 3, payload(crate::session_log::now_ms() + 1000, None));
    run.control.pass();
    send(&run).expect("sent");
    assert_eq!(run.screen.take(), b"\x1b[200~run the tests\x1b[201~\r");
    assert!(run.events().iter().any(|event| matches!(event, WbEvent::Notice { .. })));
}

#[test]
fn a_draft_or_a_dialog_at_the_computer_holds_the_phones_message() {
    let mut run = run();
    run.agy.asking();
    run.asked();
    let send = || run.perform(Action::Send { text: "hello".into() });
    assert!(send().is_err(), "a dialog is open");
    run.control.typed(b"1").expect("typed");
    run.agy.settle(2, 3);
    run.control.pass();
    run.control.typed(b"half a thought").expect("typed");
    assert!(send().is_err(), "the person is typing");
}

#[test]
fn stop_presses_esc_and_waits_for_the_turn_to_end() {
    let run = run();
    run.agy.asking();
    run.agy.settle(2, 3);
    run.agy.step(3, REPLY, 8, payload(crate::session_log::now_ms(), None));
    let agy = Agy {
        profile: run.agy.profile.clone(),
        id: run.agy.id.clone(),
    };
    let ending = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        agy.settle(3, 6);
        agy.turn_ended(3);
        std::mem::forget(agy);
    });
    run.perform(Action::Stop).expect("stopped");
    ending.join().expect("ended");
    assert!(run.screen.take().starts_with(b"\x1b"));
}

#[test]
fn a_turn_that_runs_on_is_not_reported_stopped() {
    let run = run_stopping_within(Duration::from_millis(400));
    run.agy.step(0, PROMPT, 3, payload(crate::session_log::now_ms(), None));
    assert_eq!(run.perform(Action::Stop), Err(NOT_STOPPED.into()));
    assert_eq!(run.screen.take(), b"\x1b\x1b", "Esc, and once more halfway");
}

#[test]
fn nothing_running_needs_no_key() {
    let mut run = run();
    run.perform(Action::Stop).expect("nothing to stop");
    assert!(run.screen.take().is_empty());
    assert!(!run.events().is_empty(), "the session says it stopped");
}

#[test]
fn the_terminal_ending_expires_open_approvals_and_ends_the_session() {
    let mut run = run();
    run.agy.asking();
    run.asked();
    run.control.closed();
    assert_eq!(resolved(&run.events()), vec![Decision::Expired]);
    assert!(run.control.ended() && !run.control.ready());
    assert_eq!(run.perform(Action::Send { text: "hi".into() }), Err(ENDED.into()));
}
