//! The turns a session's events tell of, and the one that runs now.

use nexus_protocol::session::StoredEvent;
use nexus_protocol::turns::{Turn, TurnState};
use nexus_protocol::wire::{Seq, Time};
use nexus_session_types::event::TurnStatus;

/// The state a `turnEnd` event leaves its turn in.
pub(crate) fn ended_as(status: TurnStatus) -> TurnState {
    match status {
        TurnStatus::Completed => TurnState::Done,
        TurnStatus::Interrupted => TurnState::Interrupted,
        TurnStatus::Error => TurnState::Failed,
    }
}

/// One turn, from its `turnStart` event to its `turnEnd`.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnSpan {
    pub id: String,
    pub state: TurnState,
    /// The `turnStart` event.
    pub first: Seq,
    /// The `turnEnd` event, once the turn ended.
    pub last: Option<Seq>,
    pub started_at: Time,
    pub ended_at: Option<Time>,
    pub cost_usd: Option<f64>,
    /// Why a failed turn failed, in words for a person.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Turns {
    spans: Vec<TurnSpan>,
    current: Option<Turn>,
}

impl Turns {
    pub(crate) fn spans(&self) -> &[TurnSpan] {
        &self.spans
    }

    pub(crate) fn current(&self) -> Option<&Turn> {
        self.current.as_ref()
    }

    /// `sessionLive` names the turn that runs now, or none.
    pub(crate) fn set_current(&mut self, turn: Option<Turn>) {
        self.current = turn;
    }

    pub(crate) fn start(&mut self, id: &str, stored: &StoredEvent) {
        self.spans.push(TurnSpan {
            id: id.to_owned(),
            state: TurnState::Running,
            first: stored.seq,
            last: None,
            started_at: stored.at.clone(),
            ended_at: None,
            cost_usd: None,
            error: None,
        });
        // `sessionLive` can name the turn before its event arrives, with more in it.
        if self.current.as_ref().is_some_and(|turn| turn.id == id) {
            return;
        }
        self.current = Some(Turn {
            id: id.to_owned(),
            state: TurnState::Running,
            started_at: Some(stored.at.clone()),
            ended_at: None,
            result: None,
        });
    }

    pub(crate) fn end(
        &mut self,
        id: &str,
        state: TurnState,
        cost_usd: Option<f64>,
        error: Option<String>,
        stored: &StoredEvent,
    ) {
        if self.current.as_ref().is_some_and(|turn| turn.id == id) {
            self.current = None;
        }
        let Some(span) = self.spans.iter_mut().rev().find(|span| span.id == id) else {
            return;
        };
        span.state = state;
        span.last = Some(stored.seq);
        span.ended_at = Some(stored.at.clone());
        span.cost_usd = cost_usd;
        span.error = error;
    }
}
