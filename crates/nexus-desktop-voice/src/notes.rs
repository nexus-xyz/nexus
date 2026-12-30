//! What a relayed call says besides the agent's answers, without GPUI: short by default, more on request, never over
//! the person. The pane (`pane.rs`) asks it at each turn and each transcript read, and says what it returns through the
//! call (`call_notes.rs`).
//!
//! - "Say more" right after a cut brief says the rest of that answer, sentence by sentence (`stream.rs` keeps it).
//!   Any other turn ends the offer, so the phrase counts only when the cut brief was the last thing said.
//! - "Status" or "what are you doing?" says the step the agent is on at once (`progress.rs`). Only in a place that
//!   has steps: a Code session. In a chat the words go to the agent.
//! - Spoken progress notes (a setting, off by default): a milestone the transcript shows, as one short sentence, when
//!   the call thinks on its turn, the person is quiet, and Nexus said nothing for [`NOTE_GAP_MS`].

use super::asides::{Aside, aside};
use super::progress::Reading;

/// A note waits this long after Nexus last spoke, and after the turn was asked.
pub const NOTE_GAP_MS: i64 = 20_000;
/// What "status" says when the agent works on nothing.
pub const IDLE: &str = "The agent isn't working on anything now.";

/// Who answers a turn the person asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The place's agent, as the person's message.
    Relay,
    /// The call itself: these sentences, in order.
    Say(Vec<String>),
}

#[derive(Debug, Default)]
pub struct Notes {
    /// Spoken progress notes are on.
    auto: bool,
    /// The last brief's sentences left out; empty when it was said whole, or once another turn came.
    rest: Vec<String>,
    /// The place's last transcript read; None in a place with no steps.
    reading: Option<Reading>,
    /// The newest milestone not said yet.
    pending: Option<String>,
    /// When Nexus last spoke or the person last asked: a note waits [`NOTE_GAP_MS`] after it.
    quiet_since: i64,
    /// The person is in the middle of saying something.
    talking: bool,
}

impl Notes {
    /// Turn spoken progress notes on or off (Settings › App, "Spoken progress notes").
    pub fn set_auto(&mut self, on: bool) {
        self.auto = on;
    }

    /// A relayed answer's brief ended: `rest` is what it left out.
    pub fn brief_ended(&mut self, rest: Vec<String>) {
        self.rest = rest;
    }

    /// The place has steps to report (a Code session), so a long wait reads as work, not thought.
    pub fn has_steps(&self) -> bool {
        self.reading.is_some()
    }

    /// The person asked a turn at `now`: say the rest, say the step, or relay it. Every turn ends the offer of the
    /// rest, and drops a note not said.
    pub fn asked(&mut self, words: &str, now: i64) -> Reply {
        let rest = std::mem::take(&mut self.rest);
        self.pending = None;
        self.quiet_since = now;
        match aside(words) {
            Some(Aside::More) if !rest.is_empty() => Reply::Say(rest),
            Some(Aside::Status) if self.reading.is_some() => Reply::Say(vec![self.status()]),
            Some(Aside::More) | Some(Aside::Status) | None => Reply::Relay,
        }
    }

    /// Whether `words` ask for the rest of a brief still on offer. The person says it right after the closing line, so
    /// the pane takes it past the echo filter.
    pub fn offers_more(&self, words: &str) -> bool {
        !self.rest.is_empty() && aside(words) == Some(Aside::More)
    }

    /// Words heard while the agent works on the call's turn: the step, when they ask for it. "Say more" asks for it
    /// too: no brief is cut while the agent works, and an aside never steers the agent.
    pub fn during_work(&self, words: &str) -> Option<String> {
        match aside(words) {
            Some(Aside::Status | Aside::More) if self.reading.is_some() => Some(self.status()),
            Some(Aside::Status | Aside::More) | None => None,
        }
    }

    /// Words heard while a card waits on its spoken answer: an aside is never the card's answer. The rest of a brief
    /// or the step is said, and the card keeps listening; Some with no lines when there is nothing to say. None for
    /// words that are not an aside: they answer the card.
    pub fn beside_card(&mut self, words: &str) -> Option<Vec<String>> {
        match aside(words)? {
            Aside::More if !self.rest.is_empty() => Some(std::mem::take(&mut self.rest)),
            Aside::Status | Aside::More if self.reading.is_some() => Some(vec![self.status()]),
            Aside::Status | Aside::More => Some(Vec::new()),
        }
    }

    /// The step the agent is on, as Nexus says it.
    fn status(&self) -> String {
        self.reading
            .as_ref()
            .and_then(|reading| reading.now.clone())
            .unwrap_or_else(|| IDLE.into())
    }

    /// The place's transcript was read. A milestone is kept for a note only while notes are on.
    pub fn read(&mut self, reading: Reading) {
        if self.auto
            && let Some(milestone) = &reading.milestone
        {
            self.pending = Some(milestone.clone());
        }
        self.reading = Some(reading);
    }

    /// The person is talking (live words came), or stopped (their turn ended).
    pub fn heard(&mut self, talking: bool) {
        self.talking = talking;
    }

    /// Nexus spoke at `now`.
    pub fn voiced(&mut self, now: i64) {
        self.quiet_since = self.quiet_since.max(now);
    }

    /// The note to say at `now`, if one is due: notes on, the call thinking on its turn (`thinking`), the person
    /// quiet, and [`NOTE_GAP_MS`] of quiet. It is said once.
    pub fn due(&mut self, thinking: bool, now: i64) -> Option<String> {
        if !self.auto || !thinking || self.talking || now - self.quiet_since < NOTE_GAP_MS {
            return None;
        }
        let note = self.pending.take()?;
        self.quiet_since = now;
        Some(note)
    }
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
