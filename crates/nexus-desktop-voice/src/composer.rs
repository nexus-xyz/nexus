//! The composer during a call, as plain rules: the state word the box shows in place of its placeholder, the hint
//! under the box, and the notices above it. `composer_view.rs` draws them; each place's composer puts them in.
//!
//! The state word holds each state at least [`WORD_HOLD`], so a quick Listening → Thinking → Listening never flickers.

use super::call::{self, VoiceState};

/// The shortest time a state word shows before the next one replaces it.
pub const WORD_HOLD_MS: i64 = 300;

/// The hint under the box, only while Nexus speaks.
pub const HINT: &str = "Talk or press Space to interrupt · Esc ends the call";

/// What the box says in place of its placeholder during a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: &'static str,
    /// Drawn in the failure colour: the call cannot hear the person.
    pub error: bool,
}

impl Word {
    const fn state(text: &'static str) -> Word {
        Word { text, error: false }
    }
}

/// The state word for the call's `state`. `working`: the place's agent works on the turn and has steps to tell.
pub fn word(state: VoiceState, muted: bool, working: bool) -> Word {
    if muted {
        return Word::state("Muted. Nexus can't hear you");
    }
    match state {
        VoiceState::Ready => Word::state("Starting…"),
        VoiceState::Listening | VoiceState::Interrupted => Word::state("Listening…"),
        VoiceState::Thinking if working => Word::state("Working on it… say \"status\" any time"),
        VoiceState::Thinking => Word::state("Thinking…"),
        VoiceState::Speaking => Word::state("Nexus is speaking…"),
        VoiceState::NeedsYou => Word::state("Needs you. Answer above, or say it"),
        VoiceState::CantHear => Word {
            text: "Can't hear you. Check your microphone",
            error: true,
        },
        VoiceState::Muted => Word::state("Muted. Nexus can't hear you"),
        VoiceState::PoorConnection => Word::state("Reconnecting…"),
        VoiceState::Ended => Word::state(""),
    }
}

/// Whether the hint shows under the box: while Nexus speaks, and Space or the person's voice can interrupt it.
pub fn hint(state: VoiceState) -> bool {
    state == VoiceState::Speaking
}

/// A notice above the composer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The speech service's connection broke; the call tries again. Offers "Switch to text".
    PoorConnection,
    /// The system refused the microphone. Offers "Open System Settings".
    MicDenied,
    /// The voice minutes ran out and the call ended.
    UsedUp,
    /// Anything else that went wrong, said as is.
    Problem(String),
}

impl Notice {
    /// The notice's lead words, and the line after them.
    pub fn text(&self) -> (&str, &str) {
        match self {
            Notice::PoorConnection => ("Poor connection", "Nexus may cut out."),
            Notice::MicDenied => (
                "Nexus can't use the microphone",
                "Allow it in System Settings, or type.",
            ),
            Notice::UsedUp => ("Voice minutes used up", "The call ended. Keep going by typing."),
            Notice::Problem(text) => ("", text),
        }
    }
}

/// The notice for the call now: its state and the problem it reports. Can't hear you needs none: the state word says
/// it in red.
pub fn notice(state: VoiceState, problem: Option<&str>) -> Option<Notice> {
    if state == VoiceState::PoorConnection {
        return Some(Notice::PoorConnection);
    }
    match problem? {
        call::DENIED => Some(Notice::MicDenied),
        call::SILENT | call::POOR_CONNECTION => None,
        text => Some(Notice::Problem(text.to_string())),
    }
}

/// The state word as the composer draws it: the word, the one it replaced, when it changed, and how many changes came
/// before (each change's motion has its own name).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShownWord {
    pub word: Word,
    pub previous: Option<Word>,
    pub changed: std::time::Instant,
    pub epoch: u64,
}

/// The state word on screen, held at least [`WORD_HOLD_MS`] before the next one replaces it.
#[derive(Clone, Debug, PartialEq)]
pub struct WordHold {
    shown: Word,
    /// When `shown` replaced the word before it, epoch ms.
    since: i64,
    /// The word it replaced, while it leaves.
    previous: Option<Word>,
}

impl WordHold {
    pub fn new(word: Word, now: i64) -> WordHold {
        WordHold {
            shown: word,
            since: now,
            previous: None,
        }
    }

    pub fn shown(&self) -> Word {
        self.shown
    }

    /// The word that leaves as `shown` arrives.
    pub fn previous(&self) -> Option<Word> {
        self.previous
    }

    pub fn since(&self) -> i64 {
        self.since
    }

    /// The call says `want` now: shown at once once the word on screen has held long enough. Otherwise, how many ms to
    /// wait before offering it again.
    pub fn offer(&mut self, want: Word, now: i64) -> Option<i64> {
        if want == self.shown {
            return None;
        }
        let held = now - self.since;
        if held < WORD_HOLD_MS {
            return Some(WORD_HOLD_MS - held);
        }
        self.force(want, now);
        None
    }

    /// Show `want` now, however long the word on screen has held: the change came from the keyboard.
    pub fn force(&mut self, want: Word, now: i64) {
        if want == self.shown {
            return;
        }
        self.previous = Some(self.shown);
        self.shown = want;
        self.since = now;
    }
}

#[cfg(test)]
#[path = "composer_tests.rs"]
mod tests;
