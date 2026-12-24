//! The turns a session's events tell of, and the one that runs now.

use nexus_protocol::session::{EventBody, StoredEvent};
use nexus_protocol::turn_events;
use nexus_protocol::turns::{Turn, TurnState};
use nexus_protocol::wire::{Seq, Time};
use nexus_session_types::event::WbEvent;
use serde_json::Value;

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

    /// Works the turns out again from all of `events`. The one that runs now stays.
    pub(crate) fn read_again(&mut self, events: &[StoredEvent]) {
        let mut turns = Turns::default();
        for stored in events {
            turns.read(stored);
        }
        self.spans = turns.spans;
    }

    /// What one event says of the turns. An event this version cannot read whole still ends its turn: `turnId` and
    /// `status` stay.
    pub(crate) fn read(&mut self, stored: &StoredEvent) {
        match &stored.event {
            EventBody::Known(event) => match &**event {
                WbEvent::TurnStart { turn_id } => self.start(turn_id, stored),
                WbEvent::TurnEnd {
                    turn_id,
                    status,
                    cost_usd,
                    error,
                    ..
                } => self.end(
                    turn_id,
                    turn_events::ended_as(*status),
                    *cost_usd,
                    error.clone(),
                    stored,
                ),
                _ => {}
            },
            EventBody::Unknown(body) if body.get("kind").and_then(Value::as_str) == Some("turnEnd") => {
                let text = |field: &str| body.get(field).and_then(Value::as_str);
                if let Some(id) = text("turnId") {
                    let state = TurnState::Other(text("status").unwrap_or_default().to_owned());
                    let cost = body.get("costUsd").and_then(Value::as_f64);
                    self.end(id, state, cost, text("error").map(str::to_owned), stored);
                }
            }
            EventBody::Unknown(_) | EventBody::Omitted { .. } => {}
        }
    }

    fn start(&mut self, id: &str, stored: &StoredEvent) {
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

    fn end(&mut self, id: &str, state: TurnState, cost_usd: Option<f64>, error: Option<String>, stored: &StoredEvent) {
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
