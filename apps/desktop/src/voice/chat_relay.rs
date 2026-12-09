//! Voice in the main chat, without GPUI: each turn the person speaks goes out through the chat's composer, exactly as
//! typed, and when its answer ends Nexus says a short version of it. The open chat's messages are the only source:
//! the relay watches them for the person's message sent after the call's send, then for the end of the answer to it.

use super::call::VoiceReply;
use super::relay::{brief_in, done};
use super::spoken::{clip, sentence};

/// Where the voice says the rest of an answer is.
const PLACE: &str = "chat";
const STOPPED: &str = "The answer stopped before it finished.";

/// One message of the open chat, as far as voice cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// The person's message, or else an answer.
    pub user: bool,
    /// The answer's text so far.
    pub text: &'a str,
    pub streaming: bool,
    pub stopped: bool,
    pub error: Option<&'a str>,
}

/// One spoken turn on its way through the chat: sent when the chat had `since` messages, answered as call turn `turn`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatRelay {
    pub turn: u64,
    since: usize,
}

impl ChatRelay {
    pub fn new(turn: u64, since: usize) -> ChatRelay {
        ChatRelay { turn, since }
    }

    /// What Nexus says for this turn once its answer ended. None while it streams, or waits in the chat's queue.
    pub fn follow(&self, lines: &[Line]) -> Option<VoiceReply> {
        let sent = self.since + lines.get(self.since..)?.iter().position(|line| line.user)?;
        let answer = lines.get(sent + 1).filter(|line| !line.user && !line.streaming)?;
        let say = if let Some(error) = answer.error {
            match error.lines().find(|line| !line.trim().is_empty()) {
                Some(line) => format!(
                    "The answer failed: {} It's in the {PLACE}.",
                    sentence(&clip(line.trim(), 120))
                ),
                None => STOPPED.into(),
            }
        } else if answer.stopped {
            STOPPED.into()
        } else {
            Some(brief_in(answer.text, PLACE))
                .filter(|say| !say.is_empty())
                .unwrap_or_else(|| done(PLACE))
        };
        Some(VoiceReply::Said {
            say,
            needs_you: false,
            messages: Vec::new(),
        })
    }
}

#[cfg(test)]
#[path = "chat_relay_tests.rs"]
mod tests;
