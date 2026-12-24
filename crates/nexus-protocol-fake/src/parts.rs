//! Parts of a session's history: `last`, `before` and `countTurns`.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::parts::{self, Kind, Mark, Part, Range};
use nexus_protocol::wire::Seq;
use serde_json::{Value, json};

/// The most bytes of events in one answer.
const PAGE_BYTES: usize = 512 << 10;

/// Where the part up to event `end` starts.
pub(crate) fn part(events: &[Value], end: u64, range: &Range, bytes: usize) -> Part {
    let marks = events[..end as usize]
        .iter()
        .enumerate()
        .rev()
        .map(|(index, stored)| Mark {
            seq: index as u64 + 1,
            kind: Kind::of(stored["event"]["kind"].as_str().unwrap_or_default()),
            bytes: stored["event"].to_string().len(),
        });
    let (first, cut) = parts::start(marks, range, bytes);
    Part {
        first: Seq(first),
        cut,
        turns_before: None,
    }
}

/// `listSessionEvents` with `before` or `last`.
pub(crate) fn list(events: &[Value], range: &Range, count: bool) -> Result<Value, ErrorObject> {
    let head = events.len() as u64;
    let end = range.end(head).ok_or_else(|| {
        ErrorObject::new("seq_ahead", format!("before is past the last seq, {head}.")).with_param("before")
    })?;
    let mut part = part(events, end, range, PAGE_BYTES);
    let from = (part.first.0 - 1) as usize;
    if count {
        let turns = events[..from]
            .iter()
            .filter(|stored| stored["event"]["kind"] == "turnStart");
        part.turns_before = Some(u32::try_from(turns.count()).unwrap_or(u32::MAX));
    }
    Ok(json!({"events": events[from..end as usize], "head": head, "part": part}))
}
