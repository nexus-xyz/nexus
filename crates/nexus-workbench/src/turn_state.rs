//! What one agent run is doing, as one value, worked out from the flags in [`LiveState`].
//!
//! The flags are still what the engine acts on. This file only reads them: [`turn_state`] names the state they stand
//! for, and [`broken_rules`] names the combinations no state allows. [`watch`] logs the first of each kind, so a run on a
//! person's computer shows which ones really happen. A new flag that says where a turn stands belongs in [`TurnState`].

use std::sync::atomic::{AtomicU32, Ordering};

use crate::driver::Say;
use crate::{LiveState, TurnPhase};

/// Where a run stands. Earlier variants win: a stopping run with a question open is `Stopping`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TurnState {
    /// The run's clean-up began. It takes nothing more.
    Ended,
    /// The process has exited, and its clean-up is still to come.
    Exited,
    /// Someone asked the run to stop. What waits stays where it is.
    Stopping,
    /// The agent has not said hello yet.
    Starting,
    /// A question or a permission waits for the person.
    Asking,
    /// Messages wait and no turn is under way: the person rewrites one, or a notice may still open a turn.
    Paused,
    /// The next turn's message waits for its place in the line, or for the last turn's checkpoint.
    Sending,
    /// The agent works on a turn.
    Working,
    /// The turn under way was asked to end.
    Interrupting,
    /// The agent finished the turn, and Nexus is recording its end.
    Finishing,
    /// No turn is under way and none waits.
    Idle,
}

/// A combination of flags that no [`TurnState`] allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Broken {
    /// The queue is paused while a turn is under way: nobody can interrupt it, and it shows as idle.
    PausedInATurn,
    /// The queue is paused with nothing in it.
    PausedWithNothing,
    /// The first turn waits, and the queue is not paused: no turn end will come to start it.
    WaitsForNobody,
    /// A turn the agent already has stands behind one that waits: the next end is given to the wrong turn.
    OutOfOrder,
    /// The turn under way waits for its message, and that message is not in line: it never goes out.
    MessageNotInLine,
    /// A message waits in the queue and is on its way too: the agent would get it twice.
    MessageTwice,
    /// The person rewrites a message the agent already has.
    RewritesAGivenMessage,
    /// An interrupt waits for a turn that is not the one under way.
    InterruptForAnotherTurn,
    /// A message is said to wait for the checkpoint, and none is in line.
    ReleasesNothing,
    /// The waiting message is said to come from the queue, and none is said to wait.
    ReleasesFromTheQueueOnly,
    /// A stop cut the turn short, and nobody asked for a stop.
    CutShortWithoutAStop,
    /// The run ended with a message still in its queue: nobody sends it or says it was not read.
    MessageAfterTheEnd,
    /// The run ended with a question still open: nobody can answer it.
    QuestionAfterTheEnd,
}

/// The flags of one run that say where its turn stands.
#[derive(Clone, Default)]
pub(crate) struct Facts {
    done: bool,
    reaped: bool,
    stopping: bool,
    initialized: bool,
    question_open: bool,
    paused: bool,
    settling: bool,
    releasing: bool,
    release_queued: bool,
    cut_short: bool,
    anything_in_line: bool,
    /// Whether an interrupt waits for the message of the first turn (true) or of another one (false).
    interrupt_for_first: Option<bool>,
    turns: Vec<TurnFacts>,
}

#[derive(Clone, Copy)]
struct TurnFacts {
    phase: TurnPhase,
    /// The agent has not been given its message (`Turn::held`).
    waits: bool,
    editing: bool,
    /// Its message is in line as the one that opens a turn.
    in_line: bool,
    /// Its message is in line, or went into the turn under way.
    on_its_way: bool,
}

impl Facts {
    pub(crate) fn of(state: &LiveState) -> Self {
        let first = state.turns.front();
        Self {
            done: state.done,
            reaped: state.reaped,
            stopping: state.stop.is_some(),
            initialized: state.initialized,
            question_open: !state.pending.is_empty(),
            paused: state.paused,
            settling: state.settling_turn,
            releasing: state.releasing,
            release_queued: state.line.release_queued,
            cut_short: state.cut_short,
            anything_in_line: !state.unsent.is_empty(),
            interrupt_for_first: state
                .interrupt_after_release
                .as_ref()
                .map(|interrupt| first.is_some_and(|turn| turn.id == interrupt.turn_id)),
            turns: state
                .turns
                .iter()
                .map(|turn| TurnFacts {
                    phase: turn.phase,
                    waits: turn.held.is_some(),
                    editing: turn.editing,
                    in_line: state.unsent.iter().any(|input| {
                        input.seq == turn.seq && matches!(input.say, Say::User { .. } | Say::Compact { .. })
                    }),
                    on_its_way: turn.seq.is_some_and(|seq| {
                        state.steering.contains_key(&seq) || state.unsent.iter().any(|input| input.seq == Some(seq))
                    }),
                })
                .collect(),
        }
    }
}

/// The state `facts` stand for.
pub(crate) fn turn_state(facts: &Facts) -> TurnState {
    if facts.done {
        TurnState::Ended
    } else if facts.reaped {
        TurnState::Exited
    } else if facts.stopping {
        TurnState::Stopping
    } else if !facts.initialized {
        TurnState::Starting
    } else if facts.question_open {
        TurnState::Asking
    } else if facts.settling {
        TurnState::Finishing
    } else {
        match facts.turns.first() {
            None => TurnState::Idle,
            Some(turn) if facts.paused || turn.waits => TurnState::Paused,
            Some(turn) => match turn.phase {
                TurnPhase::Waiting => TurnState::Sending,
                TurnPhase::Active => TurnState::Working,
                TurnPhase::InterruptRequested => TurnState::Interrupting,
                TurnPhase::ResultReady => TurnState::Finishing,
            },
        }
    }
}

/// The rules `facts` break, in the order of [`Broken`].
pub(crate) fn broken_rules(facts: &Facts) -> Vec<Broken> {
    let mut broken = Vec::new();
    let mut check = |breaks: bool, rule: Broken| {
        if breaks {
            broken.push(rule);
        }
    };
    if facts.done {
        // The clean-up takes the queue and the questions, and leaves the other flags as they were.
        check(!facts.turns.is_empty(), Broken::MessageAfterTheEnd);
        check(facts.question_open, Broken::QuestionAfterTheEnd);
        return broken;
    }
    let first = facts.turns.first();
    check(
        facts.paused && first.is_some_and(|turn| !turn.waits),
        Broken::PausedInATurn,
    );
    check(facts.paused && first.is_none(), Broken::PausedWithNothing);
    check(
        !facts.paused && first.is_some_and(|turn| turn.waits),
        Broken::WaitsForNobody,
    );
    check(
        facts.turns.windows(2).any(|pair| pair[0].waits && !pair[1].waits),
        Broken::OutOfOrder,
    );
    check(
        first.is_some_and(|turn| !turn.waits && turn.phase == TurnPhase::Waiting && !turn.in_line),
        Broken::MessageNotInLine,
    );
    check(
        facts.turns.iter().any(|turn| turn.waits && turn.on_its_way),
        Broken::MessageTwice,
    );
    check(
        facts.turns.iter().any(|turn| turn.editing && !turn.waits),
        Broken::RewritesAGivenMessage,
    );
    check(
        facts.interrupt_for_first == Some(false),
        Broken::InterruptForAnotherTurn,
    );
    check(facts.releasing && !facts.anything_in_line, Broken::ReleasesNothing);
    check(
        facts.release_queued && !facts.releasing,
        Broken::ReleasesFromTheQueueOnly,
    );
    check(facts.cut_short && !facts.stopping, Broken::CutShortWithoutAStop);
    broken
}

/// The kinds logged since the app started, one bit each.
static LOGGED: AtomicU32 = AtomicU32::new(0);

/// Whether `rule` is new to `logged`, which has it from now on.
fn first_time(logged: &AtomicU32, rule: Broken) -> bool {
    let bit = 1 << rule as u32;
    logged.fetch_or(bit, Ordering::Relaxed) & bit == 0
}

/// Logs each rule `state` breaks, once per kind while the app runs. The line has the rule and the state, and nothing of the
/// session: no id, no words.
pub(crate) fn watch(state: &LiveState) {
    let facts = Facts::of(state);
    for rule in broken_rules(&facts) {
        if first_time(&LOGGED, rule) {
            eprintln!(
                "nexus-workbench: turn rule broken: {rule:?} in {:?}",
                turn_state(&facts)
            );
        }
    }
}

#[cfg(test)]
#[path = "turn_state_tests.rs"]
mod tests;
