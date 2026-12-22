//! What a Code session's stored events say, in the blocks Desktop's transcript draws
//! (`nexus_desktop_transcript::read`).

use std::collections::BTreeMap;

use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::read;
use nexus_protocol::session::StoredEvent;
use nexus_session_types::event::WbEvent;
use nexus_view_models::millis;
use nexus_view_models::session::Row;

use crate::lines::{Kind, Line};

/// The transcript, as the stored events tell it.
#[derive(Default)]
pub struct Log {
    pub blocks: Vec<Block>,
    /// The event each block comes from: what names its row as more arrive.
    pub starts: Vec<i64>,
    /// When the agent read each message.
    pub reads: BTreeMap<i64, i64>,
    /// The messages that wait for the turn that runs, each with its event.
    pub queued: Vec<(i64, String)>,
}

impl Log {
    pub fn read(events: &[StoredEvent]) -> Log {
        let events: Vec<(i64, i64, WbEvent)> = events
            .iter()
            .map(|stored| {
                let event = match Row::of(stored) {
                    Row::Event(event) => event.clone(),
                    // A step that cannot show says so in its place.
                    Row::Note(text) => WbEvent::Notice { text, kind: None },
                };
                let seq = i64::try_from(stored.seq.0).unwrap_or(i64::MAX);
                (seq, millis(&stored.at), event)
            })
            .collect();
        let reads = read::reads(&events);
        let (blocks, starts, _) = read::read_blocks(events, true);
        let queued = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Queued { seq, text } => Some((*seq, text.clone())),
                _ => None,
            })
            .collect();
        Log {
            blocks,
            starts,
            reads,
            queued,
        }
    }

    /// Where the turn that runs begins: the first block after the last turn that ended.
    pub fn after_last_turn(&self) -> usize {
        let ended = self
            .blocks
            .iter()
            .rposition(|block| matches!(block, Block::Turn { .. }));
        ended.map_or(0, |at| at + 1)
    }

    /// The transcript as text, for screen readers and the browser's find.
    pub fn lines(&self) -> Vec<Line> {
        let line = |(mine, text)| Line::new(if mine { Kind::Question } else { Kind::Answer }, text);
        self.blocks
            .iter()
            .filter_map(|block| said(block.inner()))
            .map(line)
            .collect()
    }
}

/// A block's words, and whether the person wrote them.
fn said(block: &Block) -> Option<(bool, String)> {
    let line = |text: &str| Some((false, text.to_owned()));
    let with = |first: &str, rest: Option<&str>| match rest.filter(|rest| !rest.is_empty()) {
        Some(rest) => Some((false, format!("{first}: {rest}"))),
        None => line(first),
    };
    match block {
        Block::User { text, from, .. } => Some((from.is_none(), text.clone())),
        Block::Text(text) => line(text),
        Block::Tool {
            name, summary, error, ..
        } => {
            let step = format!("{name} {summary}");
            match error {
                Some(error) => with(&format!("{} failed", step.trim_end()), Some(error)),
                None => line(step.trim_end()),
            }
        }
        Block::Agent(agent) => with("Sub-agent", Some(&agent.title)),
        Block::Error(error, detail) => with(error, detail.as_deref()),
        Block::Notice(text) => line(text),
        Block::Inbox(message) => Some((false, message.text.clone())),
        _ => None,
    }
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
