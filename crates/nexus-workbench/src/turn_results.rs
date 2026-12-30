//! Where a turn is and what it gave, by its id: the core protocol's `getTurn` (docs/protocol, "Turns and prompts").
//!
//! Everything is read from the session's log, so the answer is the same after a restart and needs no parent session.
//! The answer's text comes in pages, so a long one reads whole. How a turn ends and what it gave are the protocol
//! crate's rules ([`turn_events`]), the same for every server.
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
use nexus_protocol::turn_events;
use nexus_protocol::turns::{Turn, TurnState};
use nexus_protocol::wire::Time;
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::event::WbEvent;
use crate::session_log::{Kept, Log};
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
    Time(at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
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
    match begin(reader, thread_id, id)? {
        Begin::At(start) => started(&Kept(reader, thread_id), id, start, offset, units),
        Begin::Not(turn) => Ok(*turn),
    }
}

mod own;

/// Where a turn is in the log.
enum Begin {
    /// Its `TurnStart`.
    At(i64),
    /// It has none: what there is to say about it.
    Not(Box<Turn>),
}

fn begin(reader: &Reader, thread_id: &str, id: &str) -> std::result::Result<Begin, TurnError> {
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
    Ok(match (reader.turn_start(thread_id, id, 0)?, message) {
        (Some(start), _) => Begin::At(start),
        (None, None) => return Err(TurnError::NotFound),
        (None, Some(seq)) => match fate(reader, thread_id, seq, waits)?.ok_or(TurnError::NotFound)? {
            Fate::Waits => Begin::Not(Box::new(bare(id, TurnState::Queued))),
            Fate::Joined(None) => Begin::Not(Box::new(bare(id, TurnState::Running))),
            Fate::Joined(Some(start)) => Begin::At(start),
            Fate::Gone(at) => {
                let mut turn = bare(id, TurnState::Interrupted);
                turn.ended_at = Some(wire_time(at));
                Begin::Not(Box::new(turn))
            }
        },
    })
}

/// Where a turn stands, for the folder's changes in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Span {
    /// The agent did not start on it, or never will.
    Nothing,
    Running,
    /// The event that ended it, and whether no turn started since.
    Ended {
        end: i64,
        last: bool,
    },
}

pub(crate) fn span(reader: &Reader, thread_id: &str, id: &str) -> std::result::Result<Span, TurnError> {
    let Begin::At(start) = begin(reader, thread_id, id)? else {
        return Ok(Span::Nothing);
    };
    let marks = reader.events_of_kinds(thread_id, &["turnStart", "turnEnd"], start - 1, i64::MAX)?;
    let Some(WbEvent::TurnStart { turn_id: own }) = marks.first().map(|mark| &mark.event) else {
        return Err(TurnError::NotFound);
    };
    let rest = marks[1..].iter().map(|mark| (mark.seq, mark.at, &mark.event));
    Ok(match turn_events::ended(own, rest) {
        None => Span::Running,
        Some(end) => Span::Ended {
            end: end.seq,
            last: !marks
                .iter()
                .any(|mark| mark.seq > end.seq && matches!(mark.event, WbEvent::TurnStart { .. })),
        },
    })
}

/// The turn that starts at event `start`, answered as turn `id`.
fn started(log: &impl Log, id: &str, start: i64, offset: u32, units: u32) -> std::result::Result<Turn, TurnError> {
    let marks = log.of_kinds(&["turnStart", "turnEnd"], start - 1, i64::MAX)?;
    let (Some(first), rest) = (marks.first(), marks.get(1..).unwrap_or_default()) else {
        return Err(TurnError::NotFound);
    };
    let mut turn = bare(id, TurnState::Running);
    turn.started_at = Some(wire_time(first.at));
    let WbEvent::TurnStart { turn_id: own } = &first.event else {
        return Err(TurnError::NotFound);
    };
    let Some(end) = turn_events::ended(own, rest.iter().map(|mark| (mark.seq, mark.at, &mark.event))) else {
        return Ok(turn);
    };
    turn.state = end.state;
    turn.ended_at = Some(wire_time(end.at));
    let said = log.of_kinds(&["text", "usage"], start, end.seq)?;
    let whole = turn_events::result(said.iter().map(|stored| &stored.event), end.cost_usd);
    turn.result = Some(turn_events::paged(whole, offset, units).ok_or(TurnError::Offset)?);
    Ok(turn)
}

/// What became of message `seq`, which has no `TurnStart` of its own. None: the log does not say (a message from
/// before messages had their turns' ids).
fn fate(reader: &Reader, thread_id: &str, seq: i64, waits: bool) -> Result<Option<Fate>> {
    let rows = reader.events_of_kinds(
        thread_id,
        &["queueSteer", "queueNoticeHold", "queueCancel", "queueDropped", "read"],
        seq,
        i64::MAX,
    )?;
    let (mut steered, mut taken, mut gone) = (None, None, None);
    for row in &rows {
        match &row.event {
            WbEvent::QueueSteer { seq: of } if *of == seq => steered = Some(row.seq),
            // The person stopped the turn before the agent had it: it waits again.
            WbEvent::QueueNoticeHold { seq: of, held: true } if *of == seq => steered = None,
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

/// Reads the turn until it ended or the wait passed. `moved` wakes it, and was taken before the first read: a turn that
/// ends after that read still wakes the wait. `read` takes the most units of text to answer with.
async fn until_final(
    args: &GetTurnArgs,
    limits: &Limits,
    mut moved: watch::Receiver<u64>,
    read: impl Fn(u32) -> std::result::Result<Turn, TurnError> + Clone + Send + 'static,
) -> std::result::Result<Turn, TurnError> {
    let wait = args.wait_ms.unwrap_or(0).min(limits.turn_wait_ms.unwrap_or(0));
    let until = tokio::time::Instant::now() + Duration::from_millis(wait.into());
    let units = limits.turn_text_units.unwrap_or(u32::MAX);
    loop {
        let read = read.clone();
        let turn = nexus_task::spawn_blocking(move || read(units))
            .await
            .map_err(|error| TurnError::Store(error.to_string()))??;
        let now = tokio::time::Instant::now();
        if is_final(&turn) || now >= until {
            return Ok(turn);
        }
        let _ = tokio::time::timeout_at(until.min(now + RECHECK), moved.changed()).await;
    }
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
        let moved = self.inner.turns_moved.subscribe();
        let (reader, asked) = (self.reader().clone(), args.clone());
        let at = args.offset.unwrap_or(0);
        until_final(args, limits, moved, move |units| {
            read(&reader, &asked.session, &asked.turn, at, units)
        })
        .await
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
