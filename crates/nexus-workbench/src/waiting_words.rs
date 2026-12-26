//! The messages that wait for a session's running turn, as the core protocol lists them (docs/protocol, "Turns and
//! prompts"). The running agent has their order and which one the person holds. The log has their words.

use std::collections::HashSet;

use nexus_protocol::session::{HeldBy, QueuedMessage};

use crate::event::WbEvent;
use crate::kept_line::place;
use crate::turn_results::message_turn_id;
use crate::{Result, Workbench};

/// The messages that wait, the next one first: the seq of each one's `User` event, and who holds it. A hold
/// from before the store had the person's own ([`crate::store`]'s `queued_turns`) counts as the engine's.
pub(crate) type Line = Vec<(i64, Option<HeldBy>)>;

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
    /// The kept messages first ([`crate::kept_line`]): they were sent before the ones that wait for the running turn.
    /// One that the person holds has its own place among them, because the others go past it.
    pub(crate) fn waiting_line(&self, thread_id: &str) -> Line {
        let live = self.live(thread_id);
        let state = live.as_ref().map(|live| live.state());
        let kept = self.kept(thread_id, state.as_deref()).unwrap_or_else(|error| {
            eprintln!("nexus-workbench: {thread_id}: {error}");
            Vec::new()
        });
        let turns = state.iter().flat_map(|state| &state.turns);
        let waiting = turns.filter(|turn| turn.held.is_some());
        let waiting = waiting.filter_map(|turn| Some((turn.seq?, turn.editing.then_some(HeldBy::Person))));
        let mine = match kept.is_empty() {
            true => HashSet::new(),
            false => self.reader().held_by_person(thread_id).unwrap_or_default(),
        };
        let (held, kept): (Vec<_>, Vec<_>) = kept.iter().map(|kept| kept.seq).partition(|seq| mine.contains(seq));
        let kept = kept.into_iter().map(|seq| (seq, Some(HeldBy::Engine)));
        let mut line: Line = kept.chain(waiting).collect();
        if !held.is_empty() {
            let order = self.line_order(thread_id).unwrap_or_default();
            for seq in held {
                let at = place(&order, line.iter().map(|(seq, _)| Some(*seq)), seq);
                line.insert(at.unwrap_or(line.len()), (seq, Some(HeldBy::Person)));
            }
        }
        line
    }

    fn words_of(&self, thread_id: &str, line: &[(i64, Option<HeldBy>)]) -> Result<Vec<QueuedMessage>> {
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
        let messages = line.iter().filter_map(|(seq, held_by)| {
            Some(QueuedMessage {
                turn: message_turn_id(thread_id, *seq),
                text: words(*seq)?,
                held: held_by.is_some(),
                held_by: held_by.clone(),
                error: None,
            })
        });
        Ok(messages.collect())
    }
}
