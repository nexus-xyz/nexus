//! A model of "Keep this one" (`Workbench::keep_subsession` in `linked/merge.rs`), checked in every order its steps can
//! run.
//!
//! Each Keep runs as a process of the same steps as the code: take the lock, check its attempt, merge, read the open
//! siblings, discard them one by one. The person's Restore of a discarded attempt is a step too. Any step that can run
//! may run next. [`check`] visits every state these steps reach, breadth first, and checks three properties in each:
//!
//! 1. [`ONE_KEPT`]: at most one attempt of the fan-out is merged into the parent.
//! 2. [`HONEST_CARD`]: no attempt that the card shows as discarded was merged.
//! 3. [`ALL_END`]: when no step can run, every Keep has ended and the lock is free.
//!
//! A broken property comes back with the shortest run that breaks it. `linked_merge.rs` runs the real Keep on a real
//! repository; this model covers the orders of steps that one test cannot reach. With one Restore, the lock alone lets
//! a second attempt merge (#2091). The record of each merge in the parent's log stops it.

use std::collections::{HashMap, HashSet, VecDeque};

const ONE_KEPT: &str = "two attempts are merged";
const HONEST_CARD: &str = "a merged attempt shows as discarded";
const ALL_END: &str = "a Keep never ends";

const NAMES: [&str; 3] = ["A", "B", "C"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Protocol {
    /// Before #2054: the lock covers only the merge, and a Keep does not check that its attempt is still open.
    Before,
    /// #2054: `KEEPING` holds one Keep at a time, from its check to its last discard. A Keep of a discarded attempt is
    /// refused.
    Lock,
    /// Now (#2091): as `Lock`, and the parent's log records each merge (`NoticeKind::Merged`). A Keep is also refused
    /// when a sibling was merged.
    Record,
}

/// Where one Keep is.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum At {
    Start,
    /// It holds `KEEPING` (`Lock` and `Record`).
    Locked,
    /// Its attempt is merged. It has not read the siblings yet.
    Merged,
    /// It discards these siblings, in order.
    Discarding(Vec<usize>),
    Ended,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct State {
    /// The card shows the attempt as discarded.
    archived: [bool; 3],
    /// The attempt's branch is merged into the parent. Under `Record` the parent's log records it in the same step: the
    /// lock keeps any other Keep out between the merge and its notice.
    merged: [bool; 3],
    /// One Keep per attempt: its attempt and where it is.
    keeps: Vec<(usize, At)>,
    /// The Keep that holds `KEEPING`.
    lock: Option<usize>,
    /// The Restores the person may still make.
    restores: u8,
}

impl State {
    fn start(restores: u8) -> Self {
        State {
            archived: [false; 3],
            merged: [false; 3],
            keeps: (0..3).map(|attempt| (attempt, At::Start)).collect(),
            lock: None,
            restores,
        }
    }

    /// Keep `k` moves to `at`. A Keep that ends lets go of the lock.
    fn moved(&self, k: usize, at: At) -> State {
        let mut next = self.clone();
        if at == At::Ended && next.lock == Some(k) {
            next.lock = None;
        }
        next.keeps[k].1 = at;
        next
    }
}

/// Every step that can run in `state`, with what it is called.
fn steps(protocol: Protocol, state: &State) -> Vec<(String, State)> {
    let mut out = Vec::new();
    for (k, (attempt, at)) in state.keeps.iter().enumerate() {
        let a = *attempt;
        let says = |what: String| format!("Keep {}: {what}", NAMES[a]);
        let merge = |state: &State| {
            let mut next = state.moved(k, At::Merged);
            next.merged[a] = true;
            next
        };
        match (protocol, at) {
            (Protocol::Before, At::Start) => {
                out.push((says(format!("merges {}", NAMES[a])), merge(state)));
                out.push((says("its merge stops at a conflict".into()), state.moved(k, At::Ended)));
            }
            (Protocol::Lock | Protocol::Record, At::Start) if state.lock.is_none() => {
                let mut next = state.moved(k, At::Locked);
                next.lock = Some(k);
                out.push((says("takes the lock".into()), next));
            }
            (Protocol::Lock | Protocol::Record, At::Locked) if state.archived[a] => {
                out.push((
                    says(format!("is refused: {} was discarded", NAMES[a])),
                    state.moved(k, At::Ended),
                ));
            }
            (Protocol::Record, At::Locked) if (0..3).any(|o| o != a && state.merged[o]) => {
                out.push((
                    says("is refused: another attempt was kept".into()),
                    state.moved(k, At::Ended),
                ));
            }
            (Protocol::Lock | Protocol::Record, At::Locked) => {
                out.push((says(format!("merges {}", NAMES[a])), merge(state)));
                out.push((says("its merge stops at a conflict".into()), state.moved(k, At::Ended)));
            }
            (_, At::Merged) => {
                let open: Vec<usize> = (0..3).filter(|&o| o != a && !state.archived[o]).collect();
                let list = open.iter().map(|&o| NAMES[o]).collect::<Vec<_>>().join(", ");
                out.push((
                    says(format!("reads its open siblings [{list}]")),
                    state.moved(k, At::Discarding(open)),
                ));
            }
            (_, At::Discarding(list)) => match list.split_first() {
                Some((&first, rest)) => {
                    let mut next = state.moved(k, At::Discarding(rest.to_vec()));
                    next.archived[first] = true;
                    out.push((says(format!("discards {}", NAMES[first])), next));
                }
                None => out.push((says("ends".into()), state.moved(k, At::Ended))),
            },
            _ => {}
        }
    }
    if state.restores > 0 {
        for o in (0..3).filter(|&o| state.archived[o]) {
            let mut next = state.clone();
            next.archived[o] = false;
            next.restores -= 1;
            out.push((format!("The person restores {}", NAMES[o]), next));
        }
    }
    out
}

/// The property `state` breaks, if any. `stuck`: no step can run.
fn broken(state: &State, stuck: bool) -> Option<&'static str> {
    if state.merged.iter().filter(|&&m| m).count() > 1 {
        return Some(ONE_KEPT);
    }
    if (0..3).any(|o| state.merged[o] && state.archived[o]) {
        return Some(HONEST_CARD);
    }
    let ended = state.keeps.iter().all(|(_, at)| *at == At::Ended);
    if stuck && (!ended || state.lock.is_some()) {
        return Some(ALL_END);
    }
    None
}

/// Visits every state that three Keeps, one per attempt, and `restores` Restores can reach. Ok: how many states it
/// visited, none of which breaks a property. Err: the property broken first, and the shortest run that breaks it.
fn check(protocol: Protocol, restores: u8) -> Result<usize, (&'static str, Vec<String>)> {
    let start = State::start(restores);
    let mut came_from: HashMap<State, (State, String)> = HashMap::new();
    let mut seen = HashSet::from([start.clone()]);
    let mut queue = VecDeque::from([start]);
    while let Some(state) = queue.pop_front() {
        let next = steps(protocol, &state);
        if let Some(property) = broken(&state, next.is_empty()) {
            let mut run = Vec::new();
            let mut at = &state;
            while let Some((before, step)) = came_from.get(at) {
                run.push(step.clone());
                at = before;
            }
            run.reverse();
            return Err((property, run));
        }
        for (step, after) in next {
            if seen.insert(after.clone()) {
                came_from.insert(after.clone(), (state.clone(), step));
                queue.push_back(after);
            }
        }
    }
    Ok(seen.len())
}

#[test]
fn before_the_lock_two_keeps_merge_two_attempts() {
    let (property, run) = check(Protocol::Before, 0).expect_err("the race of #2054");
    assert_eq!(property, ONE_KEPT);
    assert_eq!(run, ["Keep A: merges A", "Keep B: merges B"]);
}

#[test]
fn with_the_lock_every_order_of_three_keeps_keeps_one_attempt() {
    if let Err((property, run)) = check(Protocol::Lock, 0) {
        panic!("{property}:\n{}", run.join("\n"));
    }
}

/// #2091: with the lock alone, a Restore lets a second Keep merge a second attempt.
#[test]
fn with_the_lock_alone_a_restore_lets_a_second_attempt_merge() {
    let (property, run) = check(Protocol::Lock, 1).expect_err("the bug of #2091");
    assert_eq!(property, ONE_KEPT);
    assert_eq!(
        run,
        [
            "Keep A: takes the lock",
            "Keep A: merges A",
            "Keep A: reads its open siblings [B, C]",
            "Keep A: discards B",
            "Keep A: discards C",
            "Keep A: ends",
            "Keep B: takes the lock",
            "The person restores B",
            "Keep B: merges B",
        ]
    );
}

/// With the record of each merge, no order of three Keeps and two Restores merges a second attempt.
#[test]
fn with_the_record_no_restore_lets_a_second_attempt_merge() {
    if let Err((property, run)) = check(Protocol::Record, 2) {
        panic!("{property}:\n{}", run.join("\n"));
    }
}
