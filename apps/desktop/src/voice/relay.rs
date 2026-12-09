//! Voice in a Code session, without GPUI: each turn the person speaks goes to the session's agent as their message,
//! exactly as typed, and when the agent's turn ends Nexus says a short version of its answer. The session's
//! transcript (`code::Block`s) is the only source: the relay watches it for the person's message, then for the turn's
//! end after it.
//!
//! Voice never approves anything here either. A tool approval or a question the agent asks stays a card in the
//! session; the call only says that it waits there.
//!
//! The panel's chat relays the same way (`workspace/chat_voice.rs`): each spoken turn is a message in the chat, and
//! when its answer ends Nexus says the start of it ([`chat_reply`]).

use crate::code::Block;
use nexus_workbench::event::TurnStatus;

use super::call::VoiceReply;
use super::spoken::{clip, sentence, spoken_text_in};

/// Where the voice says the rest of an answer is, in a Code session.
pub const SESSION: &str = "session";
/// Where the voice says the rest of an answer is, in a chat (the main chat, the panel's chat).
pub const CHAT: &str = "chat";
/// A spoken answer stops after the sentence that passes this many characters.
const BRIEF_CHARS: usize = 280;
const STOPPED: &str = "The agent stopped before it finished.";
/// What Nexus says for a chat answer stopped before it finished.
pub const CHAT_STOPPED: &str = "The answer stopped before it finished.";
const CHAT_EMPTY: &str = "Nexus had nothing to say to that.";

/// What a spoken turn sends to the session: the words as the person said them, as if typed in the composer.
pub fn session_message(words: &str) -> String {
    words.trim().to_string()
}

/// What the transcript gives a turn's call.
#[derive(Clone, Debug, PartialEq)]
pub enum Relayed {
    /// The agent waits for the person in the session (an approval, a question): said once, and the turn goes on.
    NeedsYou(VoiceReply),
    /// The agent's turn ended: what Nexus says for it.
    Finished(VoiceReply),
}

/// One spoken turn on its way through the session: sent after event `since`, answered as call turn `turn`.
#[derive(Clone, Debug, PartialEq)]
pub struct Relay {
    pub turn: u64,
    since: i64,
    /// What the voice calls the place the answer is in: [`SESSION`], or a side chat.
    place: &'static str,
    /// The approval already said, by its request id, so the next read does not say it again.
    said_waiting: Option<String>,
}

impl Relay {
    /// A turn sent when the transcript's last event was `since`.
    pub fn new(turn: u64, since: i64) -> Relay {
        Relay::in_place(turn, since, SESSION)
    }

    /// [`Relay::new`] for a log the voice names `place` ("side chat").
    pub fn in_place(turn: u64, since: i64, place: &'static str) -> Relay {
        Relay {
            turn,
            since,
            place,
            said_waiting: None,
        }
    }

    /// What the transcript says of this turn now. None while the agent still works (or has not read the message).
    pub fn follow(&mut self, blocks: &[Block]) -> Option<Relayed> {
        // The person's message, the first one after the send. Before the agent reads it, it is not a `User` block.
        let sent = blocks
            .iter()
            .position(|block| matches!(block, Block::User { seq, from: None, .. } if *seq > self.since))?;
        let after = &blocks[sent + 1..];
        let mut answer: Option<&str> = None;
        let mut error: Option<&str> = None;
        for block in after {
            match block {
                Block::Text(text) => answer = Some(text),
                Block::Error(text, _) => error = Some(text),
                Block::Turn { status, .. } => {
                    return Some(Relayed::Finished(finished(*status, answer, error, self.place)));
                }
                _ => {}
            }
        }
        // No end yet: an approval or a question still unanswered waits for the person, a sub-agent's included.
        let (request_id, summary) = after.iter().rev().find_map(|block| match block.inner() {
            Block::Approval {
                request_id,
                summary,
                answer: None,
                ..
            } => Some((request_id, summary)),
            _ => None,
        })?;
        if self.said_waiting.as_deref() == Some(request_id.as_str()) {
            return None;
        }
        self.said_waiting = Some(request_id.clone());
        Some(Relayed::NeedsYou(VoiceReply::Said {
            say: waiting(summary, self.place),
            needs_you: true,
            messages: Vec::new(),
        }))
    }
}

/// What Nexus says for a turn that ended: the start of its last answer, or how it ended.
fn finished(status: TurnStatus, answer: Option<&str>, error: Option<&str>, place: &str) -> VoiceReply {
    let say = match status {
        TurnStatus::Completed => answer
            .map(|answer| brief_in(answer, place))
            .filter(|say| !say.is_empty())
            .unwrap_or_else(|| done(place)),
        TurnStatus::Interrupted => STOPPED.into(),
        TurnStatus::Error => match error.and_then(|error| error.lines().find(|line| !line.trim().is_empty())) {
            Some(line) => format!(
                "The agent hit an error: {} It's in the {place}.",
                sentence(&clip(line.trim(), 120))
            ),
            None => STOPPED.into(),
        },
    };
    VoiceReply::Said {
        say,
        needs_you: false,
        messages: Vec::new(),
    }
}

/// What Nexus says while the agent waits on a card in the session. It never answers the card.
fn waiting(summary: &str, place: &str) -> String {
    let summary = summary.trim();
    if summary.is_empty() {
        return format!("The agent needs you in the {place}.");
    }
    format!("The agent needs you in the {place}: {}", sentence(&clip(summary, 120)))
}

/// What Nexus says when a chat answer ends: the start of it, or how it ended. A stopped answer says so even when part
/// of it streamed; a failed one says its first line.
pub fn chat_reply(answer: &str, error: Option<&str>, stopped: bool) -> VoiceReply {
    if let Some(line) = error.and_then(|error| error.lines().find(|line| !line.trim().is_empty())) {
        return VoiceReply::Problem {
            text: format!("The answer failed: {}", sentence(&clip(line.trim(), 120))),
            offline: false,
        };
    }
    let say = if stopped {
        CHAT_STOPPED.into()
    } else {
        Some(brief_in(answer, CHAT))
            .filter(|say| !say.is_empty())
            .unwrap_or(CHAT_EMPTY.into())
    };
    VoiceReply::Said {
        say,
        needs_you: false,
        messages: Vec::new(),
    }
}

/// What Nexus says for an answer with nothing to say aloud, in `place`.
pub fn done(place: &str) -> String {
    format!("Done. The details are in the {place}.")
}

/// [`brief_in`] for an answer in a Code session.
#[cfg(test)]
pub fn brief(answer: &str) -> String {
    brief_in(answer, SESSION)
}

/// An answer's Markdown said short: its first sentences up to [`BRIEF_CHARS`], code and tables named, not read. The
/// voice says the rest is in `place` ("session", "chat").
pub fn brief_in(answer: &str, place: &str) -> String {
    let rest_line = format!("The rest is in the {place}.");
    let spoken = spoken_text_in(answer, place);
    let mut said = String::new();
    let mut rest = spoken.as_str();
    while let Some(end) = sentence_end(rest) {
        let (head, tail) = rest.split_at(end);
        if said.chars().count() + head.chars().count() > BRIEF_CHARS {
            break;
        }
        said.push_str(head);
        rest = tail;
    }
    if said.trim().is_empty() && !rest.trim().is_empty() {
        // The first sentence alone is too long: it is cut short.
        return format!("{} {rest_line}", clip(rest.trim(), BRIEF_CHARS));
    }
    let said = said.trim();
    if rest.trim().is_empty() {
        said.to_string()
    } else {
        format!("{said} {rest_line}")
    }
}

/// The byte just after the first sentence of `text` (its mark and the space after), or the end. None when empty.
fn sentence_end(text: &str) -> Option<usize> {
    if text.trim().is_empty() {
        return None;
    }
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?' | '…') {
            match chars.peek() {
                Some((next, space)) if space.is_whitespace() => return Some(next + space.len_utf8()),
                None => return Some(at + c.len_utf8()),
                _ => {}
            }
        }
    }
    Some(text.len())
}

#[cfg(test)]
#[path = "relay_tests.rs"]
mod tests;
