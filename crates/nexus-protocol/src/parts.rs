//! A part of a session's history: its last turns, or the turns before a place in it. An app shows a long session at its
//! end at once, and reads older parts as the person goes up.
//!
//! [`Range`] says what a call asks for, and [`start`] where that part starts. Every server uses both, so all of them cut
//! at the same place.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::args::{ListSessionEventsArgs, WatchSessionArgs};
use crate::error::ErrorObject;
use crate::wire::Seq;

/// The turns of a part when the app does not say.
const TURNS: u32 = 10;

/// The most events in a part.
pub const EVENTS: usize = 500;

/// The most bytes of events in the part that `watchSession` starts with. It comes in pages.
pub const WATCH_BYTES: usize = 1 << 20;

/// Where a part starts, and so what the app does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// The `seq` of its first event. The session has `first - 1` events before it: 1 is the session's start.
    pub first: Seq,
    /// A turn is larger than a part, so this one starts inside it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    /// How many turns started before `first`. Only with `countTurns`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns_before: Option<u32>,
}

/// What a call asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    /// The part ends before this event. None: it ends with the session's last event.
    pub before: Option<Seq>,
    pub turns: usize,
    pub events: usize,
}

impl Range {
    /// The part that `listSessionEvents` asks for. None: the events after `after`, as ever.
    pub fn of_list(args: &ListSessionEventsArgs) -> Result<Option<Range>, Box<ErrorObject>> {
        let refused =
            |param: &str, message: &str| Err(Box::new(ErrorObject::new("invalid_request", message).with_param(param)));
        if args.before.is_none() && args.last.is_none() {
            return match args.count_turns {
                true => refused("countTurns", "countTurns goes with before or last."),
                false => Ok(None),
            };
        }
        if args.after.0 > 0 {
            return refused("after", "after does not go with before or last.");
        }
        Ok(Some(Range {
            before: args.before,
            turns: turns(args.last.unwrap_or(TURNS)),
            events: args.limit.map_or(EVENTS, |limit| (limit as usize).clamp(1, EVENTS)),
        }))
    }

    /// The part that `watchSession` starts with. None: the events after `after`, also when the app has some already.
    pub fn of_watch(args: &WatchSessionArgs) -> Option<Range> {
        let last = args.last.filter(|_| args.after.0 == 0)?;
        Some(Range {
            before: None,
            turns: turns(last),
            events: EVENTS,
        })
    }

    /// The last event the part can hold, in a session whose last event is `head`. None: the session has no event right
    /// before `before`, so the app has more than the server.
    pub fn end(&self, head: u64) -> Option<u64> {
        let end = self.before.map_or(head, |before| before.0.saturating_sub(1));
        (end <= head).then_some(end)
    }
}

fn turns(asked: u32) -> usize {
    asked.max(1) as usize
}

/// What an event is for [`start`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A message to the agent. One right before a turn starts belongs to that turn.
    Message,
    TurnStart,
    TurnEnd,
    Other,
}

impl Kind {
    /// By the event's `kind`.
    pub fn of(kind: &str) -> Kind {
        match kind {
            "user" => Kind::Message,
            "turnStart" => Kind::TurnStart,
            "turnEnd" => Kind::TurnEnd,
            _ => Kind::Other,
        }
    }
}

/// One event, as [`start`] sees it.
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    pub seq: u64,
    pub kind: Kind,
    /// The size of its body.
    pub bytes: usize,
}

/// Where a part starts, and whether it is cut. `newest_first`: the events up to its end. One more than `range.events` is
/// enough of them, so a server reads as much for a long session as for a short one.
///
/// The part starts with a turn: at the message that began it. It holds fewer turns than asked when more do not fit, and
/// a turn that does not fit alone is cut. One event always fits.
pub fn start(newest_first: impl IntoIterator<Item = Mark>, range: &Range, bytes: usize) -> (u64, bool) {
    let (mut events, mut size, mut turns) = (0, 0, 0);
    // The earliest event so far, where the last whole turn starts, and the start of the turn that is read now.
    let (mut earliest, mut whole, mut open) = (1, None, None);
    for mark in newest_first {
        size += mark.bytes;
        if events == range.events || (events > 0 && size > bytes) {
            return whole.or(open).map_or((earliest, true), |first| (first, false));
        }
        if matches!(mark.kind, Kind::TurnStart | Kind::TurnEnd)
            && let Some(first) = open.take()
        {
            whole = Some(first);
            turns += 1;
            if turns == range.turns {
                return (first, false);
            }
        }
        match mark.kind {
            Kind::TurnStart => open = Some(mark.seq),
            Kind::Message if open.is_some() => open = Some(mark.seq),
            _ => {}
        }
        events += 1;
        earliest = mark.seq;
    }
    (earliest, false)
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
