//! A part of a session's log ([`nexus_protocol::parts`]): its last turns, or the turns before an event. It reads as much
//! of the log for a long session as for a short one, but for `count`.

use nexus_protocol::args::ListSessionEventsAnswer;
use nexus_protocol::parts::{self, Part, Range};
use nexus_protocol::wire::Seq;

use super::{PageError, PageSize, read_page};
use crate::store::Reader;

type Read<T> = std::result::Result<T, PageError>;

/// Where the part starts, its last event, and the session's last event.
fn place(reader: &Reader, thread_id: &str, range: &Range, bytes: usize) -> Read<(Part, u64, u64)> {
    let head = reader.latest_event_seq(thread_id)?;
    let last = head.unsigned_abs();
    let end = range.end(last).ok_or(PageError::Ahead(head))?;
    let marks = reader.marks_before(thread_id, end, range.events + 1)?;
    let (first, cut) = parts::start(marks, range, bytes);
    let part = Part {
        first: Seq(first),
        cut,
        turns_before: None,
    };
    Ok((part, end, last))
}

pub(crate) fn last_part(reader: &Reader, thread_id: &str, range: &Range) -> Read<(Part, Seq)> {
    let (part, _, head) = place(reader, thread_id, range, parts::WATCH_BYTES)?;
    Ok((part, Seq(head)))
}

/// The events of a part. `count`: count the turns before it too.
pub(crate) fn read_part(
    reader: &Reader,
    thread_id: &str,
    range: &Range,
    size: PageSize,
    count: bool,
) -> Read<ListSessionEventsAnswer> {
    let (mut part, end, head) = place(reader, thread_id, range, size.bytes)?;
    if count {
        part.turns_before = Some(reader.turns_before(thread_id, part.first.0)?);
    }
    let whole = PageSize {
        events: usize::try_from((end + 1).saturating_sub(part.first.0)).unwrap_or(usize::MAX),
        // `place` counted them.
        bytes: usize::MAX,
        ..size
    };
    let events = match whole.events {
        0 => Vec::new(),
        _ => read_page(reader, thread_id, part.first.0 - 1, whole)?.events,
    };
    Ok(ListSessionEventsAnswer {
        events,
        head: Seq(head),
        part: Some(part),
    })
}
