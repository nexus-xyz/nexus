//! A state machine for one of the person's messages, checked against the log and the store after every step of
//! every short sequence of queue actions. It states what `queued_turns` promises: a message is owed to the agent until
//! it is settled, it is settled once, and one that waited behind a turn never disappears unexplained.
//!
//! The log explains a message that left `queued_turns` in one of three ways: a settling event, "Send now"
//! (`QueueSteer`), or its release followed by a turn of its own, one message for each such `TurnStart`.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::steered_notices::TurnCause;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Owed,
    /// Kept, then let go: it may open a turn of its own, which logs no `QueueDelivered`.
    Released,
    /// Sent into the turn under way. It is owed only while other input is ahead of it.
    Steered,
    Delivered,
    Cancelled,
    Dropped,
}

/// The state after `event`, a log event about the message. Err: the machine has no such move.
fn next(state: State, event: &WbEvent) -> std::result::Result<State, ()> {
    match (state, event) {
        (State::Owed | State::Released, WbEvent::QueueDelivered { .. }) => Ok(State::Delivered),
        (State::Owed | State::Released, WbEvent::QueueCancel { .. }) => Ok(State::Cancelled),
        (State::Owed | State::Released, WbEvent::QueueDropped { .. }) => Ok(State::Dropped),
        (State::Owed | State::Released, WbEvent::QueueEdit { .. } | WbEvent::QueueMove { .. }) => Ok(state),
        (State::Owed | State::Released, WbEvent::QueueNoticeHold { held: true, .. }) => Ok(State::Owed),
        (State::Owed | State::Released, WbEvent::QueueNoticeHold { held: false, .. }) => Ok(State::Released),
        (State::Owed | State::Released, WbEvent::QueueSteer { .. }) => Ok(State::Steered),
        // A send the agent refuses drops it, and a turn that ends before reading it can give it again.
        // The turn can stop before the message goes: then it waits again.
        (State::Steered, WbEvent::QueueNoticeHold { held: true, .. }) => Ok(State::Owed),
        (State::Steered, WbEvent::QueueDropped { .. }) => Ok(State::Dropped),
        (State::Steered, WbEvent::QueueDelivered { .. }) => Ok(State::Delivered),
        _ => Err(()),
    }
}

fn about(event: &WbEvent) -> Option<i64> {
    match event {
        WbEvent::QueueDelivered { seq }
        | WbEvent::QueueCancel { seq }
        | WbEvent::QueueDropped { seq }
        | WbEvent::QueueEdit { seq, .. }
        | WbEvent::QueueMove { seq, .. }
        | WbEvent::QueueNoticeHold { seq, .. }
        | WbEvent::QueueSteer { seq } => Some(*seq),
        _ => None,
    }
}

const KINDS: &[&str] = &[
    "user",
    "queueDelivered",
    "queueCancel",
    "queueDropped",
    "queueEdit",
    "queueMove",
    "queueNoticeHold",
    "queueSteer",
    "turnStart",
];

/// What the machine says is wrong with the session now. `waited`: the messages sent while a turn was open.
fn check(workbench: &Workbench, waited: &BTreeSet<i64>) -> Option<String> {
    let events = workbench
        .reader()
        .events_of_kinds("t", KINDS, 0, i64::MAX)
        .expect("events");
    let mut states = BTreeMap::new();
    // Turns that started while a released message could be the one to open them.
    let mut starts = 0;
    for stored in &events {
        if matches!(stored.event, WbEvent::TurnStart { .. }) {
            starts += usize::from(states.values().any(|state| *state == State::Released));
        } else if matches!(stored.event, WbEvent::User { .. }) {
            states.insert(stored.seq, State::Owed);
        } else if let Some(seq) = about(&stored.event) {
            let Some(state) = states.get_mut(&seq) else {
                return Some(format!("Unknown: {:?} names no message", stored.event));
            };
            match next(*state, &stored.event) {
                Ok(new) => *state = new,
                Err(()) => return Some(format!("Illegal: {:?} in state {state:?}", stored.event)),
            }
        }
    }
    let owed = workbench.reader().owed_messages("t").expect("owed");
    for (seq, state) in &states {
        if matches!(state, State::Delivered | State::Cancelled | State::Dropped) && owed.contains(seq) {
            return Some(format!("Twice: message {seq} is {state:?} and still owed"));
        }
        if *state == State::Owed && waited.contains(seq) && !owed.contains(seq) {
            return Some(format!("Lost: message {seq} waited, and no event settled it"));
        }
    }
    let opened: Vec<i64> = states
        .iter()
        .filter(|(seq, state)| **state == State::Released && waited.contains(seq) && !owed.contains(seq))
        .map(|(seq, _)| *seq)
        .collect();
    (opened.len() > starts).then(|| format!("Lost: messages {opened:?} were released, and {starts} turns started"))
}

#[derive(Debug, Clone, Copy)]
enum Step {
    Send,
    Edit,
    CancelFirst,
    MoveLast,
    SendNow,
    Interrupt,
    Done,
    Failed,
    Stop,
}

const STEPS: [Step; 9] = [
    Step::Send,
    Step::Edit,
    Step::CancelFirst,
    Step::MoveLast,
    Step::SendNow,
    Step::Interrupt,
    Step::Done,
    Step::Failed,
    Step::Stop,
];

/// An agent that takes anything said to it.
struct Takes;

impl Protocol for Takes {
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

/// False when `step` has nothing to act on.
async fn apply(workbench: &Workbench, live: &Arc<Live>, step: Step, waited: &mut BTreeSet<i64>) -> bool {
    let queue: Vec<i64> = workbench
        .reader()
        .owed_messages("t")
        .expect("owed")
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let (first, last) = (queue.first().copied(), queue.last().copied());
    let open = live.state().has_open_turn();
    // A refusal is a fine answer. Only what is left behind is checked.
    let _ = match step {
        Step::Send => {
            let sent = workbench.queue("t", "m").await;
            if open {
                waited.extend(workbench.reader().owed_messages("t").expect("owed"));
            }
            sent
        }
        Step::Edit => match first {
            Some(seq) => workbench.queue_edit("t", seq, "again"),
            None => return false,
        },
        Step::CancelFirst => match first {
            Some(seq) => workbench.queue_cancel("t", seq),
            None => return false,
        },
        Step::MoveLast => match (first, last) {
            (Some(first), Some(last)) if first != last => workbench.queue_move("t", last, Some(first)),
            _ => return false,
        },
        Step::SendNow => match last {
            Some(seq) => workbench.queue_steer("t", seq),
            None => return false,
        },
        Step::Interrupt => workbench.interrupt("t"),
        Step::Done | Step::Failed => {
            if !open {
                return false;
            }
            let mut out = result();
            if let Out::Result { error, .. } = &mut out
                && matches!(step, Step::Failed)
            {
                *error = Some("failed".into());
            }
            workbench.handle("t", live, out)
        }
        Step::Stop => {
            live.state().stop = Some(StopReason::Stop);
            workbench.finish("t", live, (0, None), Instant::now()).await;
            Ok(())
        }
    };
    true
}

/// Lets a send that waits for the turn's checkpoint happen. Without this, the next step could answer a turn whose
/// message the agent has not been given.
async fn settle(live: &Live) {
    for _ in 0..1000 {
        if !live.state().releasing {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    panic!("a send never left");
}

/// Runs `path`, checking after every step. None when a step had nothing to act on; else what broke, and whether any
/// message waited.
async fn run(path: &[Step]) -> Option<(Option<String>, bool)> {
    let (workbench, _) = fixture();
    let (live, _input) = test_live(Takes);
    workbench
        .inner
        .live
        .lock()
        .expect("live registry")
        .insert("t".into(), live.clone());
    {
        let mut state = live.state();
        state.initialized = true;
        state.spawned = true;
    }
    workbench
        .begin_turn("t", &live, false, None, true, TurnCause::Ordinary)
        .expect("start a turn");
    let mut waited = BTreeSet::new();
    for &step in path {
        if !apply(&workbench, &live, step, &mut waited).await {
            return None;
        }
        settle(&live).await;
        if let Some(problem) = check(&workbench, &waited) {
            return Some((Some(problem), !waited.is_empty()));
        }
    }
    Some((None, !waited.is_empty()))
}

#[test]
fn the_machine_settles_a_message_once() {
    let events = [
        WbEvent::QueueDelivered { seq: 1 },
        WbEvent::QueueCancel { seq: 1 },
        WbEvent::QueueDropped { seq: 1 },
    ];
    for settle in &events {
        let settled = next(State::Owed, settle).expect("an owed message can be settled");
        assert!(events.iter().all(|again| next(settled, again).is_err()));
    }
}

#[tokio::test]
async fn every_short_queue_sequence_follows_the_message_machine() {
    let depth: usize = std::env::var("QUEUE_DEPTH")
        .ok()
        .and_then(|d| d.parse().ok())
        .unwrap_or(3);
    let mut frontier: Vec<Vec<Step>> = vec![vec![]];
    let mut problems = BTreeMap::<String, String>::new();
    let (mut count, mut with_waiting) = (0usize, 0usize);
    for _ in 0..depth {
        let mut longer_paths = Vec::new();
        for path in &frontier {
            for step in STEPS {
                let mut longer = path.clone();
                longer.push(step);
                let Some((problem, waited)) = run(&longer).await else {
                    continue;
                };
                count += 1;
                with_waiting += usize::from(waited);
                if let Some(problem) = problem {
                    let kind = problem.split(':').next().unwrap_or_default().to_string();
                    problems.entry(kind).or_insert_with(|| format!("{longer:?}: {problem}"));
                } else if !matches!(step, Step::Stop) {
                    longer_paths.push(longer);
                }
            }
        }
        frontier = longer_paths;
    }
    println!("sequences: {count}, with a waiting message: {with_waiting}");
    assert!(with_waiting > 0, "no sequence had a waiting message");
    assert!(problems.is_empty(), "{problems:#?}");
}
