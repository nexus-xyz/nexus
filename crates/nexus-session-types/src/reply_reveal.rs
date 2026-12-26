//! "Show replies" (Settings › Appearance): how much of a streamed reply an app shows while the agent writes it.
//!
//! The server sends an agent's text as it comes. Each app holds it back by the person's choice: paragraph by paragraph
//! (the default), whole when the reply is done, or word by word. [`Reveal`] keeps one message. [`Reveal::view`] is
//! pure: what shows at `now`, and when to look again.
//!
//! `fixtures/reply-reveal.json` holds the rules as data. This crate, the workbench's filter for the older protocol and
//! the TypeScript copy in `packages/kit/src/protocol/reply-reveal.ts` play the same file.

use serde::{Deserialize, Serialize};

use crate::reply_paragraphs::Paragraphs;

/// The setting's key. Its values are [`ReplyStreaming::id`]'s.
pub const SETTING_KEY: &str = "replyStreaming";

/// Held text shows after this long without new text in its message: long enough to ride out normal gaps between
/// pieces, short enough that text written before a long tool call does not look lost (T3 Code's value).
pub const IDLE_FLUSH_MS: u64 = 800;
/// Paragraph mode shows new text at most this often per message.
pub const PARAGRAPH_EVERY_MS: u64 = 400;

/// "Show replies": how a reply's text appears while the agent writes it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyStreaming {
    /// A paragraph, list item or code block at a time.
    #[default]
    Paragraph,
    /// Nothing until the reply is done.
    Whole,
    /// Each piece as it arrives.
    Word,
}

impl ReplyStreaming {
    pub const ALL: [ReplyStreaming; 3] = [ReplyStreaming::Paragraph, ReplyStreaming::Whole, ReplyStreaming::Word];

    pub fn label(self) -> &'static str {
        match self {
            ReplyStreaming::Paragraph => "Paragraph by paragraph",
            ReplyStreaming::Whole => "When the reply is done",
            ReplyStreaming::Word => "Word by word",
        }
    }

    /// One line under the label.
    pub fn detail(self) -> &'static str {
        match self {
            ReplyStreaming::Paragraph => "Show each paragraph, list item or code block once it is complete.",
            ReplyStreaming::Whole => "Show the reply in one piece when the agent finishes it.",
            ReplyStreaming::Word => "Show the text as the agent writes it.",
        }
    }

    /// The stored id.
    pub fn id(self) -> &'static str {
        match self {
            ReplyStreaming::Paragraph => "paragraph",
            ReplyStreaming::Whole => "whole",
            ReplyStreaming::Word => "word",
        }
    }

    /// The mode of a stored id; anything else is None.
    pub fn parse(text: &str) -> Option<ReplyStreaming> {
        Self::ALL.into_iter().find(|mode| mode.id() == text)
    }

    /// The mode as a number, for an atomic.
    pub fn to_u8(self) -> u8 {
        match self {
            ReplyStreaming::Paragraph => 0,
            ReplyStreaming::Whole => 1,
            ReplyStreaming::Word => 2,
        }
    }

    pub fn from_u8(value: u8) -> ReplyStreaming {
        match value {
            1 => ReplyStreaming::Whole,
            2 => ReplyStreaming::Word,
            _ => ReplyStreaming::Paragraph,
        }
    }
}

/// What a message shows at a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown<'a> {
    pub text: &'a str,
    /// When more shows without new text. None: nothing waits on a clock.
    pub wake_at: Option<u64>,
}

/// One streamed message: its text so far, and how much of it shows.
///
/// Times are milliseconds on any clock that only moves forward; the app passes the same clock to every call.
#[derive(Debug, Clone, Default)]
pub struct Reveal {
    text: String,
    shown: String,
    /// When text last showed (paragraph mode's pace).
    shown_at: Option<u64>,
    /// When held text shows on its own. None: it waits for the message's end.
    due: Option<u64>,
    paragraphs: Paragraphs,
}

impl Reveal {
    /// The message's text so far is `text`. A `mode` changed since the last call applies from here.
    pub fn push(&mut self, mode: ReplyStreaming, text: &str, now: u64) {
        self.settle(now);
        match text.strip_prefix(self.text.as_str()) {
            Some(more) => self.text.push_str(more),
            // The agent rewrote its text: read it again from the start.
            None => {
                self.paragraphs = Paragraphs::default();
                self.text = text.to_owned();
            }
        }
        match mode {
            ReplyStreaming::Word => self.show_all(now),
            ReplyStreaming::Whole => self.due = None,
            ReplyStreaming::Paragraph => {
                self.due = Some(now + IDLE_FLUSH_MS);
                if self
                    .shown_at
                    .is_some_and(|at| now.saturating_sub(at) < PARAGRAPH_EVERY_MS)
                {
                    return;
                }
                self.paragraphs.advance(&self.text);
                let ready = &self.text[..self.paragraphs.ready(&self.text).unwrap_or(0)];
                // An idle flush may already show more than the next boundary: never take text back. A rewrite is no
                // prefix and replaces what shows.
                if !self.shown.starts_with(ready) {
                    self.shown = ready.to_owned();
                    self.shown_at = Some(now);
                }
            }
        }
    }

    /// No more text comes: the turn ended, the person stopped it, or it failed. All of it shows.
    pub fn end(&mut self, now: u64) {
        self.show_all(now);
    }

    /// The message's text so far, shown or not.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// What shows at `now`, and when to look again.
    pub fn view(&self, now: u64) -> Shown<'_> {
        let held = self.text != self.shown;
        match self.due.filter(|_| held) {
            Some(due) if due <= now => Shown {
                text: &self.text,
                wake_at: None,
            },
            due => Shown {
                text: &self.shown,
                wake_at: due,
            },
        }
    }

    /// Records the idle flush that [`Reveal::view`] already shows.
    fn settle(&mut self, now: u64) {
        if let Some(due) = self.due
            && due <= now
            && self.text != self.shown
        {
            self.show_all(due);
        }
    }

    fn show_all(&mut self, at: u64) {
        self.shown.clone_from(&self.text);
        self.shown_at = Some(at);
        self.due = None;
    }
}
