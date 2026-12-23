//! What a session's events say of a turn: how it ended, and what it gave (`getTurn`).
//!
//! Every server answers from the same events by these rules, so an app gets one answer whichever of them it asks. Nothing
//! here reads a store: a server finds a turn's `turnStart` itself, and passes the events after it.

use nexus_session_types::event::{TurnStatus, WbEvent};

use crate::turns::{TurnResult, TurnState, Usage};

/// The state that a `turnEnd` event leaves its turn in.
pub fn ended_as(status: TurnStatus) -> TurnState {
    match status {
        TurnStatus::Completed => TurnState::Done,
        TurnStatus::Interrupted => TurnState::Interrupted,
        TurnStatus::Error => TurnState::Failed,
    }
}

/// How a turn ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Ended {
    pub state: TurnState,
    /// The event that ended the turn. What the turn said is before it.
    pub seq: i64,
    /// When that event was stored, in milliseconds since 1970.
    pub at: i64,
    /// Whether the event is the turn's own `turnEnd`. If not, something cut the turn and nothing says its end.
    pub own: bool,
    pub cost_usd: Option<f64>,
}

/// How turn `turn` ended, by the `turnStart` and `turnEnd` events after its own start: each one's `seq`, time and event,
/// oldest first. None: it still runs. A log can lack a turn's end. The next turn's start then ends it, because a session
/// runs one turn at a time.
pub fn ended<'a>(turn: &str, marks: impl IntoIterator<Item = (i64, i64, &'a WbEvent)>) -> Option<Ended> {
    let mut cut = None;
    for (seq, at, event) in marks {
        if let WbEvent::TurnEnd {
            turn_id,
            status,
            cost_usd,
            ..
        } = event
            && turn_id == turn
        {
            return Some(Ended {
                state: ended_as(*status),
                seq,
                at,
                own: true,
                cost_usd: *cost_usd,
            });
        }
        cut.get_or_insert(Ended {
            state: TurnState::Interrupted,
            seq,
            at,
            own: false,
            cost_usd: None,
        });
    }
    cut
}

/// What a turn gave, by its `text` and `usage` events, oldest first: the agent's own last text, whole, and the tokens of
/// all its calls. Its sub-agents' tokens count, as they do in its cost. Their text does not.
pub fn result<'a>(said: impl IntoIterator<Item = &'a WbEvent>, cost_usd: Option<f64>) -> TurnResult {
    let (mut last, mut usage) = (None, None);
    for event in said {
        match event {
            WbEvent::Text { text, parent: None, .. } => last = Some(text),
            WbEvent::Usage {
                input_tokens,
                output_tokens,
                cache_read_tokens,
                cache_write_tokens,
                ..
            } => {
                let sum = usage.get_or_insert_with(Usage::default);
                sum.input_tokens += input_tokens;
                sum.output_tokens += output_tokens;
                sum.cache_read_tokens += cache_read_tokens;
                sum.cache_write_tokens += cache_write_tokens;
            }
            _ => {}
        }
    }
    TurnResult {
        text: last.cloned(),
        text_length: None,
        next_offset: None,
        usage,
        cost_usd,
    }
}

/// A turn's whole result ([`result`]) with one page of its text. None when `offset` is not a place in the text: the
/// server answers `invalid_request`, with `param` naming `offset`. With no text, only 0 is a place.
pub fn paged(mut result: TurnResult, offset: u32, units: u32) -> Option<TurnResult> {
    let Some(text) = &result.text else {
        return (offset == 0).then_some(result);
    };
    let page = text_page(text, offset, units)?;
    result.text = Some(page.text);
    result.text_length = Some(page.length);
    result.next_offset = page.next;
    Some(result)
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

#[cfg(test)]
#[path = "turn_events_tests.rs"]
mod tests;
