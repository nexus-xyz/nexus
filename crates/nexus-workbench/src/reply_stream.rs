//! How an agent's streamed reply reaches the screen (Settings › Appearance › "Show replies"): paragraph by
//! paragraph (the default), whole when the reply is done, or word by word as the agent writes it.
//!
//! The filter sits where every driver's `Out::Delta` (Claude, Codex and the rest) is turned into a `wb:delta`, before
//! the screen hears of it. Only streamed text waits: tool calls, final texts and every other event pass as they come.
//! The final `Text` of a message replaces its draft, so the whole reply shows at its end in every mode.
//!
//! The modes, the paragraph boundaries and the timing values are `nexus-session-types`' (`reply_reveal`), which the apps
//! on the core protocol use too: there the app holds the text back, not the host. Both play the same fixtures.

use crate::draft_boundary::DraftTarget;
use nexus_session_types::reply_paragraphs::Paragraphs;
use nexus_session_types::reply_reveal;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub use nexus_session_types::reply_reveal::ReplyStreaming;

/// Held text shows after this long without new text in its message.
pub const IDLE_FLUSH: Duration = Duration::from_millis(reply_reveal::IDLE_FLUSH_MS);
/// Paragraph mode shows new text at most this often per message.
pub const PARAGRAPH_EVERY: Duration = Duration::from_millis(reply_reveal::PARAGRAPH_EVERY_MS);
/// A screen that read the log again gets the shown text back this soon.
const RESEND_AFTER: Duration = Duration::from_millis(50);

pub(crate) use crate::draft_boundary::DraftKey as Key;

/// The hello feature a client asks for to get streamed text as the agent writes it: it applies "Show replies" itself,
/// or its reader does.
pub const RAW_FEATURE: &str = "raw-deltas";

/// The streamed messages of one running session, and what the screen has of each.
#[derive(Debug, Default)]
pub(crate) struct ReplyFilter {
    tracks: HashMap<Key, Track>,
}

#[derive(Debug)]
struct Track {
    /// The message's text so far.
    text: String,
    /// What the screen has.
    shown: String,
    /// When text last went to the screen (paragraph mode's pace).
    at: Option<Instant>,
    /// When held text shows on its own; None: it waits for the message's end.
    due: Option<Instant>,
    /// The screen read the log again and lost its draft: `shown` goes out again at `due`.
    resend: bool,
    scan: Paragraphs,
}

impl Track {
    fn held(&self) -> bool {
        self.text != self.shown
    }
}

impl ReplyFilter {
    /// The message `key`'s text so far is `text`: what the screen should show now, or None to show nothing new.
    pub(crate) fn delta(&mut self, mode: ReplyStreaming, key: &Key, text: &str, now: Instant) -> Option<String> {
        let track = self.tracks.entry(key.clone()).or_insert_with(|| Track {
            text: String::new(),
            shown: String::new(),
            at: None,
            due: None,
            resend: false,
            scan: Paragraphs::default(),
        });
        if !text.starts_with(track.text.as_str()) {
            // The agent rewrote its text: scan it again from the start.
            track.scan = Paragraphs::default();
        }
        track.text = text.to_string();
        match mode {
            ReplyStreaming::Word => {
                track.shown = track.text.clone();
                track.at = Some(now);
                if !track.resend {
                    track.due = None;
                }
                Some(track.shown.clone())
            }
            ReplyStreaming::Whole => {
                track.due = None;
                None
            }
            ReplyStreaming::Paragraph => {
                track.due = Some(now + IDLE_FLUSH);
                if track
                    .at
                    .is_some_and(|at| now.saturating_duration_since(at) < PARAGRAPH_EVERY)
                {
                    return None;
                }
                track.scan.advance(&track.text);
                let ready = &track.text[..track.scan.ready(&track.text).unwrap_or(0)];
                // An idle flush may already show more than the next boundary: never take text back. A rewrite is no
                // prefix and replaces what shows.
                if track.shown.starts_with(ready) {
                    return None;
                }
                track.shown = ready.to_string();
                track.at = Some(now);
                track.resend = false;
                Some(track.shown.clone())
            }
        }
    }

    /// Held text whose message has been quiet for [`IDLE_FLUSH`], and shown text a screen lost, due by `now`: counted
    /// as shown.
    pub(crate) fn due(&mut self, now: Instant) -> Vec<(Key, String)> {
        let mut out = Vec::new();
        for (key, track) in &mut self.tracks {
            if track.due.is_none_or(|due| due > now) {
                continue;
            }
            track.due = None;
            if track.resend {
                track.resend = false;
                if !track.shown.is_empty() {
                    out.push((key.clone(), track.shown.clone()));
                }
                // Text still held waits for its own idle flush.
                if track.held() {
                    track.due = Some(now + IDLE_FLUSH);
                }
                continue;
            }
            if track.held() {
                track.shown = track.text.clone();
                track.at = Some(now);
                out.push((key.clone(), track.shown.clone()));
            }
        }
        out
    }

    /// When [`ReplyFilter::due`] next has something; None: nothing waits on a clock.
    pub(crate) fn next_due(&self) -> Option<Instant> {
        self.tracks
            .values()
            .filter(|track| track.resend || track.held())
            .filter_map(|track| track.due)
            .min()
    }

    /// Return held text for the target and forget its drafts.
    pub(crate) fn finish(&mut self, target: DraftTarget<'_>) -> Vec<(Key, String)> {
        let mut out = Vec::new();
        self.tracks.retain(|key, track| {
            if !target.matches(&key.0, key.1.as_deref()) {
                return true;
            }
            if track.held() {
                out.push((key.clone(), std::mem::take(&mut track.text)));
            }
            false
        });
        out
    }

    /// Forget drafts without publishing their held text.
    pub(crate) fn discard(&mut self, target: DraftTarget<'_>) {
        target.remove_from(&mut self.tracks);
    }

    /// The screen read the log again and has no draft: each message's shown text goes out again soon.
    pub(crate) fn screen_reloaded(&mut self, now: Instant) {
        for track in self.tracks.values_mut() {
            if !track.shown.is_empty() {
                track.resend = true;
                track.due = Some(track.due.map_or(now + RESEND_AFTER, |due| due.min(now + RESEND_AFTER)));
            }
        }
    }

    /// A published word delta supplies the draft that a reloaded screen needs.
    pub(crate) fn published(&mut self, key: &Key) {
        if let Some(track) = self.tracks.get_mut(key)
            && track.resend
        {
            track.resend = false;
            track.due = None;
        }
    }
}

#[cfg(test)]
#[path = "reply_stream_tests.rs"]
mod tests;
