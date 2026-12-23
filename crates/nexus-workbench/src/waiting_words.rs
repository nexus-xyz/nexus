//! The messages that wait for a session's running turn, as the core protocol lists them (docs/protocol, "Turns and
//! prompts"). The running agent has their order and which one the person holds. The log has their words.

use nexus_protocol::session::QueuedMessage;

use crate::event::WbEvent;
use crate::turn_results::message_turn_id;
use crate::{Result, Workbench};

/// The messages that wait, the next one first: the seq of each one's `User` event, and whether the person holds it.
pub(crate) type Line = Vec<(i64, bool)>;

/// What one app knows of the messages that wait.
#[derive(Default)]
pub(crate) struct WaitingWords {
    /// The log's head and the line that `said` comes from.
    read_at: Option<(u64, Line)>,
    pub(crate) said: Vec<QueuedMessage>,
}

impl WaitingWords {
    /// Takes the messages that wait now, with the log's `head`. Whether they changed. It reads the log only when the
    /// line or the log moved, so streamed text costs no read.
    pub(crate) fn update(&mut self, workbench: &Workbench, thread_id: &str, head: u64, line: Line) -> Result<bool> {
        if line.is_empty() {
            self.read_at = None;
            return Ok(!std::mem::take(&mut self.said).is_empty());
        }
        let now = Some((head, line));
        if self.read_at == now {
            return Ok(false);
        }
        let line = now.as_ref().map(|(_, line)| line.as_slice()).unwrap_or_default();
        let waiting = workbench.words_of(thread_id, line)?;
        self.read_at = now;
        let changed = waiting != self.said;
        self.said = waiting;
        Ok(changed)
    }
}

impl Workbench {
    /// With no running agent, nothing waits: a message sent then starts one.
    pub(crate) fn waiting_line(&self, thread_id: &str) -> Line {
        let Some(live) = self.live(thread_id) else {
            return Line::new();
        };
        let state = live.state();
        let waiting = state.turns.iter().filter(|turn| turn.held.is_some());
        waiting.filter_map(|turn| Some((turn.seq?, turn.editing))).collect()
    }

    fn words_of(&self, thread_id: &str, line: &[(i64, bool)]) -> Result<Vec<QueuedMessage>> {
        let first = line.iter().map(|(seq, _)| *seq).min().unwrap_or_default();
        let events = self
            .reader()
            .events_of_kinds(thread_id, &["user", "queueEdit"], first - 1, i64::MAX)?;
        let words = |message: i64| {
            events.iter().rev().find_map(|stored| match &stored.event {
                WbEvent::User { text, from: None, .. } if stored.seq == message => Some(text.clone()),
                WbEvent::QueueEdit { seq, text } if *seq == message => Some(text.clone()),
                _ => None,
            })
        };
        // Another session's message has no words here: it is not the person's to change.
        let messages = line.iter().filter_map(|(seq, held)| {
            Some(QueuedMessage {
                turn: message_turn_id(thread_id, *seq),
                text: words(*seq)?,
                held: *held,
                error: None,
            })
        });
        Ok(messages.collect())
    }
}
