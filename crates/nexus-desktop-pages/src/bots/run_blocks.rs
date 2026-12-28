//! A bot's chat as the session transcript's blocks: each run, oldest first, is the person's message (or a trigger's
//! notice), then what its own session did. The bot page draws them with the session's rows (`transcript.rs`).

use nexus_client::bot_conversation::LegacyReason;
use nexus_client::bot_sessions::{RunCard, RunReasonCode};
use nexus_client::bots::BotRunStatus;
use nexus_desktop_models::bots::chat::live;
use nexus_desktop_models::bots::runs::{RunEvent, RunLog};
use nexus_desktop_models::code_blocks::Block;
use nexus_desktop_sessions::code;
use nexus_desktop_sessions::machines::OMITTED;
use nexus_desktop_sessions::transcript_reading::Receipt;
use nexus_workbench::event::{TurnStatus, WbEvent};

pub use super::conv_blocks::Head;
use super::outcome_lines::without_outcome;

/// Each run's rows number from `run << RUN_BITS`, so two runs never share a row's number.
const RUN_BITS: u32 = 32;

/// The row of a run no person's message started.
pub const TRIGGERED: &str = "A trigger started this run.";

/// One run's rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub run: String,
    /// The number of its first row ([`base`]).
    pub base: i64,
    /// Its first row and its last, which its foot goes under.
    pub first: usize,
    pub last: usize,
    /// It is queued or at work.
    pub live: bool,
    /// Its message's number, when a person's message started it.
    pub message: Option<i64>,
    pub receipt: Receipt,
    /// A conversation's turn the bot ended with nothing to say: its faint line, under the event.
    pub quiet: Option<String>,
    /// Where else the bot's answer went, such as a Slack channel.
    pub posted: Vec<String>,
    /// Why a conversation bot's run ran on its own session (`legacyReason`).
    pub legacy: Option<LegacyReason>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChatBlocks {
    pub blocks: Vec<Block>,
    /// Oldest first.
    pub segments: Vec<Segment>,
    /// The rows the bot page draws itself, by row: a conversation's events, folds and worker sessions.
    pub heads: Vec<(usize, Head)>,
}

impl ChatBlocks {
    /// What row `ix` draws, when the bot page draws it itself.
    pub fn head(&self, ix: usize) -> Option<&Head> {
        self.heads.iter().find(|(at, _)| *at == ix).map(|(_, head)| head)
    }

    /// The run row `ix` belongs to.
    pub fn segment(&self, ix: usize) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|segment| (segment.first..=segment.last).contains(&ix))
    }

    /// The receipt of the person's message numbered `seq`.
    pub fn receipt(&self, seq: i64) -> Option<Receipt> {
        self.segments
            .iter()
            .find(|segment| segment.message == Some(seq))
            .map(|segment| segment.receipt)
    }

    /// Row `ix`'s number, which stays when older runs come in above it, so the list keeps its place and what is open.
    /// A run's row numbers from its [`base`]; a row the page draws itself, outside a run, numbers from what it shows.
    pub fn key(&self, ix: usize) -> i64 {
        // Segments sort by their first row: the last that starts at or before `ix` is the only one that may hold it.
        let at = self.segments.partition_point(|segment| segment.first <= ix);
        if let Some(segment) = at
            .checked_sub(1)
            .map(|at| &self.segments[at])
            .filter(|segment| ix <= segment.last)
        {
            return segment.base + (ix - segment.first) as i64;
        }
        let Some(Block::Notice(text)) = self.blocks.get(ix) else {
            return ix as i64 | i64::MIN;
        };
        let mut hasher = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(text, &mut hasher);
        // Negative, so it never meets a run's row number.
        (std::hash::Hasher::finish(&hasher) as i64) | i64::MIN
    }

    /// The run whose foot goes under row `ix`.
    pub fn foot(&self, ix: usize) -> Option<&Segment> {
        self.segments.iter().find(|segment| segment.last == ix)
    }
}

/// The rows of `cards` (newest first, as Gateway answers), with what `log` read of each run. `shown` says which runs
/// are in the chat: a message still on the composer's queue, or taken back, is not. `older` of the cards came from
/// older pages ([`numbered`]).
pub fn chat_blocks<'a>(
    cards: &[RunCard],
    older: usize,
    shown: impl Fn(&RunCard) -> bool,
    log: impl Fn(&str) -> &'a RunLog,
) -> ChatBlocks {
    let mut chat = ChatBlocks::default();
    for (n, card) in numbered(cards, older).filter(|(_, card)| shown(card)) {
        push_run(&mut chat, n, card, log(&card.run.id));
    }
    chat
}

/// The number the newest page's oldest run takes. An older page numbers below it, so the runs that show keep their
/// rows' numbers and the list keeps its place.
const FIRST_RUN: usize = 1 << 20;

/// `cards` (newest first) oldest first, each with its number: `older` of them came from older pages.
pub(super) fn numbered(cards: &[RunCard], older: usize) -> impl Iterator<Item = (usize, &RunCard)> {
    let first = FIRST_RUN.saturating_sub(older);
    cards.iter().rev().enumerate().map(move |(at, card)| (first + at, card))
}

/// The first row number of the run numbered `n`.
pub(super) fn base(n: usize) -> i64 {
    (n as i64 + 1) << RUN_BITS
}

/// Run `card`, the `n`th oldest, with what `log` read of it: its message or the trigger's notice, then its rows.
pub(super) fn push_run(chat: &mut ChatBlocks, n: usize, card: &RunCard, log: &RunLog) {
    let base = base(n);
    let first = chat.blocks.len();
    chat.blocks.push(match &card.message {
        Some(text) => message(base, card, text),
        None => Block::Notice(TRIGGERED.into()),
    });
    chat.blocks.extend(answer(card, log.events(), base));
    chat.segments.push(Segment {
        run: card.run.id.clone(),
        base,
        first,
        last: chat.blocks.len() - 1,
        live: live(card.run.status),
        message: card.message.is_some().then_some(base),
        receipt: receipt(card, log),
        quiet: None,
        posted: Vec::new(),
        legacy: card.legacy_reason,
    });
}

/// The person's message `text` that started `card`'s run, numbered `base`.
pub(super) fn message(base: i64, card: &RunCard, text: &str) -> Block {
    Block::User {
        seq: base,
        at: ms(&card.run.queued_at),
        text: text.to_string(),
        from: None,
        rewound: false,
        images: 0,
        image_data: Vec::new(),
    }
}

/// The rows of what `card`'s run did after its prompt, from its `events`.
pub(super) fn answer(card: &RunCard, events: &[RunEvent], base: i64) -> Vec<Block> {
    let mut blocks = run_blocks(events, base);
    if card
        .reason
        .as_ref()
        .is_some_and(|reason| reason.code == RunReasonCode::BudgetLimit)
    {
        drop_budget_errors(&mut blocks);
    }
    blocks
}

/// Where `card`'s message stands with the bot: read at the first event of its own session after its prompt, which the
/// agent answers to. The run's start says only that its machine is up. A run whose steps are not here was read once it
/// answered.
pub fn receipt(card: &RunCard, log: &RunLog) -> Receipt {
    if let Some(at) = answered_at(log.events()) {
        return Receipt::Read(Some(at));
    }
    match card.run.status {
        BotRunStatus::Done | BotRunStatus::NeedsDecision => {
            let ended = card.run.ended_at.as_deref().map(ms).filter(|at| *at > 0);
            Receipt::Read(ended.filter(|_| matches!(log, RunLog::Closed(_))))
        }
        _ => Receipt::Sent,
    }
}

/// When the agent answered: the time of the first event after its prompt.
pub(super) fn answered_at(events: &[RunEvent]) -> Option<i64> {
    let prompt = events
        .iter()
        .position(|(_, _, event)| matches!(event, Some(WbEvent::User { .. })))?;
    events.get(prompt + 1).map(|(_, at, _)| *at)
}

/// What a run did, from its `events`, numbered from `base`. The first message is the prompt Gateway put together from
/// the person's message and the bot's instructions: the person's own message stands for it. An approval shows on the
/// run's state, not as a row a person could answer here.
fn run_blocks(events: &[RunEvent], base: i64) -> Vec<Block> {
    let mut prompt = true;
    let events = events.iter().filter_map(|(seq, at, event)| {
        if prompt && matches!(event, Some(WbEvent::User { .. })) {
            prompt = false;
            return None;
        }
        let event = event
            .clone()
            .unwrap_or_else(|| nexus_workbench::event::NoticeKind::Omitted.notice(OMITTED));
        Some((base + seq, *at, without_outcome(event)?))
    });
    code::blocks_at(events.collect::<Vec<_>>())
        .into_iter()
        .filter(|block| !matches!(block.inner(), Block::Queued { .. } | Block::Approval { .. }))
        .collect()
}

/// A run the budget refused shows one note under it (`bots_run_state`). Its error, a notice with the same text, the
/// agent's own "API Error" answer and its failed turn's line would say it again in raw words.
fn drop_budget_errors(blocks: &mut Vec<Block>) {
    let errors: Vec<String> = blocks
        .iter()
        .filter_map(|block| match block.inner() {
            Block::Error(text, _) => Some(text.clone()),
            _ => None,
        })
        .collect();
    blocks.retain(|block| match block.inner() {
        Block::Error(..) => false,
        Block::Notice(text) => !errors.contains(text),
        Block::Text(text) => !text.trim_start().starts_with(API_ERROR),
        Block::Turn { status, .. } => *status == TurnStatus::Completed,
        _ => true,
    });
}

/// How Claude Code words a refused model call in its answer: "API Error: 402 …".
const API_ERROR: &str = "API Error:";

/// `time` (RFC 3339) in ms since 1970; 0 when it does not read.
pub fn ms(time: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(time).map_or(0, |time| time.timestamp_millis())
}

#[cfg(test)]
#[path = "run_blocks_tests.rs"]
mod tests;
