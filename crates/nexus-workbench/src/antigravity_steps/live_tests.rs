use std::path::PathBuf;

use rusqlite::Connection;

use super::*;

/// A conversation database of its own per test (tests run in parallel), removed when the value drops.
struct Db(PathBuf);

impl Drop for Db {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().expect("dir"));
    }
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn int(field: u64, value: u64, out: &mut Vec<u8>) {
    varint(field << 3, out);
    varint(value, out);
}

fn delimited(field: u64, bytes: &[u8], out: &mut Vec<u8>) {
    varint((field << 3) | 2, out);
    varint(bytes.len() as u64, out);
    out.extend(bytes);
}

/// A step's payload: its metadata (5) with its time (5.1) and, for a tool result, its call (5.4).
fn payload(seconds: u64, call: Option<(&str, &str, &str)>) -> Vec<u8> {
    let mut time = Vec::new();
    int(1, seconds, &mut time);
    let mut metadata = Vec::new();
    delimited(1, &time, &mut metadata);
    if let Some((id, name, input)) = call {
        let mut named = Vec::new();
        delimited(1, id.as_bytes(), &mut named);
        delimited(2, name.as_bytes(), &mut named);
        delimited(3, input.as_bytes(), &mut named);
        delimited(4, &named, &mut metadata);
    }
    let mut out = Vec::new();
    delimited(5, &metadata, &mut out);
    out
}

/// One turn's end: its last step (3) among the fields agy writes.
fn turn_end(last: u64) -> Vec<u8> {
    let mut out = Vec::new();
    int(1, 4, &mut out);
    int(2, 2, &mut out);
    int(3, last, &mut out);
    out
}

/// A database with agy's tables and these (idx, step_type, status, payload) steps and turn ends.
fn conversation(steps: &[(i64, i64, i64, Vec<u8>)], ends: &[u64]) -> Db {
    let dir = std::env::temp_dir().join(format!("nexus-agy-live-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("conversation.db");
    let db = Connection::open(&path).expect("open");
    db.execute_batch(
        "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL \
         DEFAULT 0,`step_payload` blob,PRIMARY KEY (`idx`));
         CREATE TABLE `executor_metadata` (`idx` integer,`data` blob,PRIMARY KEY (`idx`));",
    )
    .expect("tables");
    for (idx, kind, status, payload) in steps {
        db.execute(
            "INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![idx, kind, status, payload],
        )
        .expect("step");
    }
    for (idx, last) in ends.iter().enumerate() {
        db.execute(
            "INSERT INTO executor_metadata (idx, data) VALUES (?1, ?2)",
            rusqlite::params![idx as i64, turn_end(*last)],
        )
        .expect("turn end");
    }
    Db(path)
}

const REPLY: i64 = 15;
const COMMAND: (&str, &str, &str) = ("call_1", "run_command", r#"{"CommandLine":"touch a.txt"}"#);

#[test]
fn a_waiting_tool_call_is_named_and_the_turn_runs() {
    let db = conversation(
        &[
            (0, PROMPT, 3, payload(100, None)),
            (1, REPLY, 3, payload(101, None)),
            (2, TOOL_RESULT, WAITING, payload(102, Some(COMMAND))),
        ],
        &[],
    );
    let live = read(&db.0).expect("read");
    assert_eq!(
        live.waiting,
        vec![Waiting {
            idx: 2,
            call: Call {
                id: "call_1".into(),
                name: "run_command".into(),
                input: COMMAND.2.into(),
            },
        }]
    );
    assert!(live.running);
    assert_eq!(live.prompted_at_ms, Some(100_000));
}

#[test]
fn an_answered_call_no_longer_waits_and_an_ended_turn_does_not_run() {
    let db = conversation(
        &[
            (0, PROMPT, 3, payload(100, None)),
            (1, REPLY, 3, payload(101, None)),
            (2, TOOL_RESULT, 7, payload(102, Some(COMMAND))),
        ],
        &[2],
    );
    let live = read(&db.0).expect("read");
    assert!(live.waiting.is_empty());
    assert!(!live.running);
}

#[test]
fn a_prompt_after_the_last_turn_ended_opens_a_turn() {
    let steps = [
        (0, PROMPT, 3, payload(100, None)),
        (1, REPLY, 3, payload(101, None)),
        (2, PROMPT, 3, payload(200, None)),
    ];
    let open = read(&conversation(&steps, &[1]).0).expect("read");
    assert!(open.running, "the second prompt's turn has not ended");
    assert_eq!(open.prompted_at_ms, Some(200_000));
    // Stopped before the model answered: the turn's end is the prompt itself.
    assert!(!read(&conversation(&steps, &[1, 2]).0).expect("read").running);
}

#[test]
fn a_step_still_written_keeps_the_turn_running() {
    let db = conversation(
        &[(0, PROMPT, 3, payload(100, None)), (1, REPLY, 8, payload(101, None))],
        &[0],
    );
    assert!(read(&db.0).expect("read").running);
}

#[test]
fn a_waiting_step_that_is_not_a_tool_call_is_left_to_the_computer() {
    let db = conversation(
        &[
            (0, PROMPT, 3, payload(100, None)),
            (1, REPLY, WAITING, payload(101, None)),
            (2, TOOL_RESULT, WAITING, payload(102, None)),
        ],
        &[],
    );
    let live = read(&db.0).expect("read");
    assert!(live.waiting.is_empty());
    assert!(live.running);
}
