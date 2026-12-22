//! Where a turn is and what it gave, by its id: the core protocol's `getTurn` (docs/protocol, "Turns and prompts").
//!
//! Everything is read from the session's log, so the answer is the same after a restart and needs no parent session.
//! The answer's text comes in pages, so a long one reads whole.
//!
//! A message of the person's has its turn's id from the moment it is logged ([`message_turn_id`]), so an app can ask
//! about a message that still waits. What becomes of the message decides its turn:
//!
//! - It starts a turn, now or after the queue: the `TurnStart` carries the id.
//! - It joins the turn under way (`QueueSteer`): the id answers with that turn's state and result.
//! - The person takes it back, or its run ends first: the turn is `interrupted`, with no result.
//!
//! note: a turn that a crash or a restart cut, and that Nexus resumes, goes on under a new id. The first id stays
//! `interrupted`.

use std::time::Duration;

use nexus_protocol::args::GetTurnArgs;
use nexus_protocol::hello::Limits;
use nexus_protocol::turns::{Turn, TurnResult, TurnState, Usage};
use nexus_protocol::wire::Time;
use sha2::{Digest, Sha256};

use crate::event::{StoredEvent, TurnStatus, WbEvent};
use crate::store::Reader;
use crate::{Result, Workbench};

/// A wait reads the log again this often even when nothing woke it: another process can write to the same store.
const RECHECK: Duration = Duration::from_secs(5);

/// Why `getTurn` has no turn to answer with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnError {
    /// The session has no such turn.
    NotFound,
    /// `offset` is inside a character or past the end of the text.
    Offset,
    /// The store did not read.
    Store(String),
}

impl TurnError {
    /// The protocol's error code and the argument at fault. None: a fault of the server's own.
    pub fn code(&self) -> Option<(&'static str, &'static str)> {
        match self {
            TurnError::NotFound => Some(("turn_not_found", "turn")),
            TurnError::Offset => Some(("invalid_request", "offset")),
            TurnError::Store(_) => None,
        }
    }
}

impl From<String> for TurnError {
    fn from(error: String) -> Self {
        TurnError::Store(error)
    }
}

/// The id of the turn that the person's message `seq` starts. It comes from the message's place in the log, so it is
/// known while the message waits and stays the same after a restart. It has the shape of every other turn's id.
pub fn message_turn_id(thread_id: &str, seq: i64) -> String {
    let digest = Sha256::digest(format!("{thread_id}\n{seq}"));
    let hex: String = digest.iter().take(6).map(|byte| format!("{byte:02x}")).collect();
    format!("turn_{hex}")
}

/// A stored time (milliseconds since 1970) as the protocol writes it.
pub(crate) fn wire_time(at: i64) -> Time {
    let at = chrono::DateTime::from_timestamp_millis(at).unwrap_or_default();
    Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

/// One page of a long text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPage {
    pub text: String,
    /// The whole text's length, in UTF-16 units.
    pub length: u32,
    /// Where the next page starts. None on the last page.
    pub next: Option<u32>,
}

/// The page of `text` from `offset`, at most `units` long, both in UTF-16 units. A page never cuts a character in two,
/// and is never empty before the end: a limit shorter than the next character still gives that character. None when
/// `offset` is inside a character or past the end.
pub fn text_page(text: &str, offset: u32, units: u32) -> Option<TextPage> {
    let (mut at, mut start, mut end) = (0u32, None, None);
    for (byte, character) in text.char_indices() {
        let wide = character.len_utf16() as u32;
        if at == offset {
            start = Some(byte);
        }
        if start.is_some() && end.is_none() && at > offset && at + wide > offset.saturating_add(units) {
            end = Some((byte, at));
        }
        at += wide;
    }
    if at == offset {
        start = Some(text.len());
    }
    let start = start?;
    Some(TextPage {
        text: text[start..end.map_or(text.len(), |(byte, _)| byte)].to_owned(),
        length: at,
        next: end.map(|(_, next)| next),
    })
}

fn is_final(turn: &Turn) -> bool {
    matches!(turn.state, TurnState::Done | TurnState::Failed | TurnState::Interrupted)
}

fn bare(id: &str, state: TurnState) -> Turn {
    Turn {
        id: id.to_owned(),
        state,
        started_at: None,
        ended_at: None,
        result: None,
    }
}

/// What became of a message that started no turn of its own.
enum Fate {
    Waits,
    /// It joined the turn whose `TurnStart` is this event. None: the agent has it, and that turn is about to start.
    Joined(Option<i64>),
    /// The agent never gets it, since this time.
    Gone(i64),
}

/// The turn `id` of session `thread_id`, with the page of its answer from `offset`.
pub(crate) fn read(
    reader: &Reader,
    thread_id: &str,
    id: &str,
    offset: u32,
    units: u32,
) -> std::result::Result<Turn, TurnError> {
    // Whether the message waits is read before its `TurnStart`: the start is logged before the message is settled, so
    // a turn that starts between the two reads is still found.
    let message = reader
        .person_messages(thread_id)?
        .into_iter()
        .find(|seq| message_turn_id(thread_id, *seq) == id);
    let waits = match message {
        Some(seq) => reader.is_owed(thread_id, seq)?,
        None => false,
    };
    let start = match (reader.turn_start(thread_id, id, 0)?, message) {
        (Some(start), _) => start,
        (None, None) => return Err(TurnError::NotFound),
        (None, Some(seq)) => match fate(reader, thread_id, seq, waits)?.ok_or(TurnError::NotFound)? {
            Fate::Waits => return Ok(bare(id, TurnState::Queued)),
            Fate::Joined(None) => return Ok(bare(id, TurnState::Running)),
            Fate::Joined(Some(start)) => start,
            Fate::Gone(at) => {
                let mut turn = bare(id, TurnState::Interrupted);
                turn.ended_at = Some(wire_time(at));
                return Ok(turn);
            }
        },
    };
    started(reader, thread_id, id, start, offset, units)
}

/// The turn that starts at event `start`, answered as turn `id`.
fn started(
    reader: &Reader,
    thread_id: &str,
    id: &str,
    start: i64,
    offset: u32,
    units: u32,
) -> std::result::Result<Turn, TurnError> {
    let marks = reader.events_of_kinds(thread_id, &["turnStart", "turnEnd"], start - 1, i64::MAX)?;
    let (Some(first), rest) = (marks.first(), marks.get(1..).unwrap_or_default()) else {
        return Err(TurnError::NotFound);
    };
    let mut turn = bare(id, TurnState::Running);
    turn.started_at = Some(wire_time(first.at));
    let WbEvent::TurnStart { turn_id: own } = &first.event else {
        return Err(TurnError::NotFound);
    };
    let ends = |mark: &&StoredEvent| matches!(&mark.event, WbEvent::TurnEnd { turn_id, .. } if turn_id == own);
    // A log can lack a turn's end. The next turn's start then ends it, because a session runs one turn at a time.
    let Some(end) = rest.iter().find(ends).or(rest.first()) else {
        return Ok(turn);
    };
    let cost_usd = match &end.event {
        WbEvent::TurnEnd {
            turn_id,
            status,
            cost_usd,
            ..
        } if turn_id == own => {
            turn.state = match status {
                TurnStatus::Completed => TurnState::Done,
                TurnStatus::Interrupted => TurnState::Interrupted,
                TurnStatus::Error => TurnState::Failed,
            };
            *cost_usd
        }
        _ => {
            turn.state = TurnState::Interrupted;
            None
        }
    };
    turn.ended_at = Some(wire_time(end.at));
    let page = match reader.last_text(thread_id, start, end.seq)? {
        Some(text) => Some(text_page(&text, offset, units).ok_or(TurnError::Offset)?),
        None if offset > 0 => return Err(TurnError::Offset),
        None => None,
    };
    turn.result = Some(TurnResult {
        text_length: page.as_ref().map(|page| page.length),
        next_offset: page.as_ref().and_then(|page| page.next),
        text: page.map(|page| page.text),
        usage: usage(&reader.events_of_kinds(thread_id, &["usage"], start, end.seq)?),
        cost_usd,
    });
    Ok(turn)
}

/// The tokens of a turn's calls, its sub-agents' included, as its cost includes them. None: the agent reported none.
fn usage(events: &[StoredEvent]) -> Option<Usage> {
    let mut sum = None;
    for stored in events {
        if let WbEvent::Usage {
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_write_tokens,
            ..
        } = &stored.event
        {
            let sum = sum.get_or_insert_with(Usage::default);
            sum.input_tokens += input_tokens;
            sum.output_tokens += output_tokens;
            sum.cache_read_tokens += cache_read_tokens;
            sum.cache_write_tokens += cache_write_tokens;
        }
    }
    sum
}

/// What became of message `seq`, which has no `TurnStart` of its own. None: the log does not say (a message from
/// before messages had their turns' ids).
fn fate(reader: &Reader, thread_id: &str, seq: i64, waits: bool) -> Result<Option<Fate>> {
    let rows = reader.events_of_kinds(
        thread_id,
        &["queueSteer", "queueCancel", "queueDropped", "read"],
        seq,
        i64::MAX,
    )?;
    let (mut steered, mut taken, mut gone) = (None, None, None);
    for row in &rows {
        match &row.event {
            WbEvent::QueueSteer { seq: of } if *of == seq => steered = Some(row.seq),
            WbEvent::Read { seq: of } if *of == seq => taken = Some(row.seq),
            WbEvent::QueueCancel { seq: of } | WbEvent::QueueDropped { seq: of } if *of == seq => gone = Some(row.at),
            _ => {}
        }
    }
    if let Some(at) = gone {
        return Ok(Some(Fate::Gone(at)));
    }
    if let Some(steered) = steered {
        // The agent can read it only after the turn it was sent into: that message's turn is the next one.
        let at = taken.unwrap_or(steered);
        return Ok(Some(Fate::Joined(turn_at(reader, thread_id, at)?)));
    }
    Ok(waits.then_some(Fate::Waits))
}

/// The `TurnStart` of the turn under way at event `at`, else of the first one after it.
fn turn_at(reader: &Reader, thread_id: &str, at: i64) -> Result<Option<i64>> {
    let mut open = None;
    for mark in reader.events_of_kinds(thread_id, &["turnStart", "turnEnd"], 0, i64::MAX)? {
        if mark.seq > at && open.is_some() {
            break;
        }
        match mark.event {
            WbEvent::TurnStart { .. } => open = Some(mark.seq),
            _ => open = None,
        }
    }
    Ok(open)
}

impl Workbench {
    /// The turn id the person's message `seq` starts with, unless a turn has it already: a message that is sent again
    /// after its turn started gets a new one, so an id never names two turns.
    pub(crate) fn unused_turn_id(&self, thread_id: &str, seq: i64) -> Option<String> {
        let id = message_turn_id(thread_id, seq);
        matches!(self.reader().turn_start(thread_id, &id, seq), Ok(None)).then_some(id)
    }

    /// `getTurn`: where the turn is and, once it ended, one page of its answer, its tokens and its cost. With
    /// `wait_ms`, answers when the turn ends or the wait passes. The caller checks that its client may read the session.
    pub async fn turn(&self, args: &GetTurnArgs, limits: &Limits) -> std::result::Result<Turn, TurnError> {
        let wait = args.wait_ms.unwrap_or(0).min(limits.turn_wait_ms.unwrap_or(0));
        let until = tokio::time::Instant::now() + Duration::from_millis(wait.into());
        let units = limits.turn_text_units.unwrap_or(u32::MAX);
        // Taken before the first read, so a turn that ends after that read still wakes the wait.
        let mut moved = self.inner.turns_moved.subscribe();
        loop {
            let turn = self.read_turn(args, units).await?;
            let now = tokio::time::Instant::now();
            if is_final(&turn) || now >= until {
                return Ok(turn);
            }
            let _ = tokio::time::timeout_at(until.min(now + RECHECK), moved.changed()).await;
        }
    }

    async fn read_turn(&self, args: &GetTurnArgs, units: u32) -> std::result::Result<Turn, TurnError> {
        let (reader, args) = (self.reader().clone(), args.clone());
        nexus_task::spawn_blocking(move || read(&reader, &args.session, &args.turn, args.offset.unwrap_or(0), units))
            .await
            .map_err(|error| TurnError::Store(error.to_string()))?
    }

    /// Wakes the waits of [`Workbench::turn`] when `event` can end a turn. The event is stored already.
    pub(crate) fn note_turn_moved(&self, event: &WbEvent) {
        if matches!(
            event,
            WbEvent::TurnEnd { .. } | WbEvent::QueueCancel { .. } | WbEvent::QueueDropped { .. }
        ) {
            self.inner
                .turns_moved
                .send_modify(|count| *count = count.wrapping_add(1));
        }
    }
}

#[cfg(test)]
#[path = "turn_results_tests.rs"]
mod tests;
