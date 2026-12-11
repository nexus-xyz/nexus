use std::sync::Arc;

use crate::driver::Say;
use crate::{Live, LiveState, Turn, TurnPhase, Workbench};

pub(super) struct NextTurn {
    pub interrupt: Option<ChildTurn>,
}

/// The exact turn a parent saw before accepting its inbox message.
pub(super) struct ChildTurn {
    live: Arc<Live>,
    id: String,
}

impl ChildTurn {
    pub(super) fn capture(live: Arc<Live>) -> Option<Self> {
        let id = active_turn(&mut live.state(), None)?.id.clone();
        Some(Self { live, id })
    }

    /// Requests cancellation on the same protocol used by the person's Interrupt button.
    pub(super) fn interrupt(self, workbench: &Workbench, thread_id: &str) -> bool {
        let wait = workbench.wait_id(thread_id);
        let request = self.live.next_request();
        let Some((_, outs)) = self.live.tell_if(Say::Interrupt { request }, |state, _| {
            let Some(turn) = active_turn(state, Some(&self.id)) else {
                return false;
            };
            if workbench.message_refusal(thread_id).is_some() {
                return false;
            }
            turn.phase = TurnPhase::InterruptRequested;
            true
        }) else {
            return false;
        };
        workbench.cut_wait_if(thread_id, |current| wait == Some(current));
        if let Err(error) = workbench.outs(thread_id, &self.live, outs) {
            eprintln!("nexus-workbench: {thread_id}: {error}");
        }
        true
    }
}

fn active_turn<'a>(state: &'a mut LiveState, expected: Option<&str>) -> Option<&'a mut Turn> {
    if !state.spawned || state.done || state.stop.is_some() || state.paused {
        return None;
    }
    state.turns.front_mut().filter(|turn| can_interrupt(turn, expected))
}

fn can_interrupt(turn: &Turn, expected: Option<&str>) -> bool {
    turn.phase == TurnPhase::Active && expected.is_none_or(|id| turn.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn a_cancel_can_only_target_the_turn_the_parent_saw() {
        let mut turn = Turn {
            id: "turn_before".into(),
            phase: TurnPhase::Active,
            started: Instant::now(),
            stopping: false,
            held: None,
            editing: false,
            seq: None,
            person: false,
            notice: false,
        };
        assert!(can_interrupt(&turn, None));
        assert!(can_interrupt(&turn, Some("turn_before")));
        assert!(!can_interrupt(&turn, Some("turn_after")));
        for phase in [
            TurnPhase::Waiting,
            TurnPhase::InterruptRequested,
            TurnPhase::ResultReady,
        ] {
            turn.phase = phase;
            assert!(!can_interrupt(&turn, Some("turn_before")));
        }
    }
}
