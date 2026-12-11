//! What a relayed call says that is not the agent's prose: a short progress note while the agent works, and a turn the
//! call answers itself ("say more", "status", `notes.rs`). Both go through the call's own voice, caption, echo filter
//! and barge-in, as the agent's prose does.

use super::{Call, VoiceReply, VoiceState};

impl Call {
    /// The relayed turn the agent works on while the call only thinks: the one moment a note may be said.
    pub fn working_turn(&self) -> Option<u64> {
        (self.relay && !self.ended && self.state == VoiceState::Thinking && self.asking.contains(&self.turn))
            .then_some(self.turn)
    }

    /// Say `line`, one short sentence, while the agent works on `turn`; the call thinks again once it is said. Only
    /// while the call thinks on its open turn ([`Call::working_turn`]): never over the person, its own answer or a
    /// card's line. Whether it was said.
    pub fn note(&mut self, turn: u64, line: &str) -> bool {
        let line = line.trim();
        if line.is_empty() || self.working_turn() != Some(turn) {
            return false;
        }
        self.utter(turn, line);
        self.close_utterance(turn);
        true
    }

    /// `turn`, asked, is answered here and not by the agent: `lines` are said one by one, then the call rests.
    pub fn answer_here(&mut self, turn: u64, lines: &[String], now: i64) {
        for line in lines {
            self.streamed(turn, line);
        }
        let done = VoiceReply::Said {
            say: String::new(),
            needs_you: false,
            messages: Vec::new(),
        };
        self.relay_ended(turn, done, now);
    }
}

#[cfg(test)]
#[path = "call_notes_tests.rs"]
mod tests;
