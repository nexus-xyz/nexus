//! Where a message to a bot stands, and the one line under it. A message is in one place: on the composer's queue until
//! the bot can take it, then in the chat. A finished run says nothing of itself: its answer is the end. No state and
//! no Gateway: the views call [`stand`].

use nexus_client::bot_conversation::{Conversation, TurnState};
use nexus_client::bot_sessions::{RunCard, RunReason, RunReasonCode};
use nexus_client::bots::{Bot, BotPauseReason, BotRun, BotRunStatus};
use nexus_desktop_services::model::epoch_ms;
use nexus_desktop_ui::format::{duration_hours_minutes, duration_precise, usd_rounded_cents};

use crate::bot_run_stops::not_started;

/// The longest a start normally takes: Gateway looks for queued runs every 30 seconds.
pub const SLOW_START_MS: i64 = 2 * 60_000;

/// The longest a run waits and still starts. Gateway ends an older one, because its message is out of date.
pub const MAX_WAIT_MS: i64 = 6 * 60 * 60_000;

/// Where a run's message shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// On the composer, "On queue".
    Queue,
    Chat,
    /// Nowhere: the person took it back before it started.
    Gone,
}

/// What the person can do about a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    TakeBack,
    SendAgain,
    /// Open the account list of the who-pays strip: the plan is used up on this one.
    SwitchAccount,
    /// Open Settings › Cloud: no computer of the person has the plan's sign-in.
    Connect,
    /// The budget refused it: run the bot on the person's Claude plan.
    UsePlan,
}

/// What happened to a run, or what it waits for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Note {
    /// It ended without an answer.
    pub trouble: bool,
    pub title: String,
    pub detail: Option<String>,
    pub act: Option<Act>,
}

/// The line under a run in the chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    None,
    /// Its machine or its agent starts.
    Starting,
    Working,
    Note(Note),
}

/// Where a run stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub place: Place,
    pub line: Line,
}

/// Where `card`'s run of `bot` stands at `now_ms`. `cards` are the chat's cards, newest first, this one too. `read`
/// says its session's steps show in the chat: an outcome line would then say the answer twice.
pub fn stand(bot: &Bot, card: &RunCard, cards: &[RunCard], read: bool, now_ms: i64) -> Standing {
    let run = &card.run;
    let outcome = run.outcome_line.clone().filter(|_| !read);
    let chat = |line| Standing {
        place: Place::Chat,
        line,
    };
    if let Some(note) = turn_doubt(card) {
        return chat(Line::Note(note));
    }
    // An event the person skipped while it waited: the chat keeps it, with a faint line and nothing to do.
    if card.turn.as_ref().is_some_and(|turn| turn.skipped) {
        return chat(Line::None);
    }
    match run.status {
        BotRunStatus::Queued if held(bot) || !next(run, cards) => Standing {
            place: Place::Queue,
            line: Line::None,
        },
        BotRunStatus::Queued => chat(match card.reason.as_ref().and_then(waits_for) {
            Some(note) => Line::Note(note),
            None => starting(run, cards, now_ms),
        }),
        BotRunStatus::Running => chat(Line::Working),
        BotRunStatus::Failed | BotRunStatus::Expired => chat(Line::Note(match &card.reason {
            Some(reason) if reason.code == RunReasonCode::BudgetLimit => budget_limit(reason),
            _ => ended(card, outcome),
        })),
        BotRunStatus::NeedsDecision => chat(Line::Note(Note {
            trouble: false,
            title: "Needs your decision".into(),
            detail: outcome,
            act: None,
        })),
        BotRunStatus::Cancelled if run.started_at.is_none() => Standing {
            place: Place::Gone,
            line: Line::None,
        },
        BotRunStatus::Cancelled => chat(Line::Note(Note {
            trouble: false,
            title: "It was cancelled".into(),
            detail: outcome,
            act: None,
        })),
        BotRunStatus::Done | BotRunStatus::Unknown => chat(Line::None),
    }
}

/// A conversation's turn that may not have reached the bot (`delivery_uncertain`).
pub const DELIVERY_UNCERTAIN: &str = "Nexus can't tell if the bot got this message";

/// A conversation's turn that ended because cloud history went off (`history_off`).
pub const HISTORY_OFF: &str = "This turn couldn't finish: cloud history was turned off";

/// A conversation's turn whose Stop the machine never confirmed (`stopped_uncertain`).
pub const STOP_UNCERTAIN: &str = "Nexus couldn't confirm that this turn stopped";
/// The line under [`STOP_UNCERTAIN`].
pub const STOP_UNCERTAIN_DETAIL: &str = "Part of it may have run.";
/// The line under [`DELIVERY_UNCERTAIN`].
pub const DELIVERY_UNCERTAIN_DETAIL: &str = "Send it again if you still need it.";

/// What a conversation's turn that ended in doubt says: it may have run in part, or not reached the bot. None for
/// any other run.
fn turn_doubt(card: &RunCard) -> Option<Note> {
    let turn = card.turn.as_ref()?;
    let code = card.reason.as_ref().map(|reason| reason.code);
    let (title, detail, act) = if turn.state == TurnState::StoppedUncertain {
        (STOP_UNCERTAIN, Some(STOP_UNCERTAIN_DETAIL), None)
    } else if code == Some(RunReasonCode::DeliveryUncertain) {
        let again = card.message.is_some().then_some(Act::SendAgain);
        (DELIVERY_UNCERTAIN, Some(DELIVERY_UNCERTAIN_DETAIL), again)
    } else if code == Some(RunReasonCode::HistoryOff) {
        (HISTORY_OFF, None, None)
    } else {
        return None;
    };
    Some(Note {
        trouble: true,
        title: title.into(),
        detail: detail.map(String::from),
        act,
    })
}

/// What the composer's queue says over its rows while a pause holds `bot`'s runs.
pub fn hold_line(bot: &Bot) -> Option<&'static str> {
    held(bot).then(|| {
        if bot.paused_reason.is_some_and(BotPauseReason::by_hand) {
            "The bot is paused. These start when you resume it."
        } else {
            "The bot is paused. These start when the pause ends."
        }
    })
}

/// Whether nothing has started `run` for longer than a start takes.
pub fn overdue(run: &BotRun, now_ms: i64) -> bool {
    run.status == BotRunStatus::Queued && waited_ms(run, now_ms) >= SLOW_START_MS
}

/// Whether a pause holds `bot`'s queued runs. A quota pause stops new triggers only.
fn held(bot: &Bot) -> bool {
    bot.paused && bot.paused_reason != Some(BotPauseReason::Quota)
}

/// Where a waiting card goes in its bot's line. Gateway runs a run with no turn first (from before the conversation, or
/// moved out of it), then the person's messages, then the events, each group oldest first.
pub fn drain_rank(card: &RunCard) -> u8 {
    match &card.turn {
        None => 0,
        Some(turn) if turn.kind.by_person() => 1,
        Some(_) => 2,
    }
}

/// Whether `run` is the one the bot takes next: a bot runs one thing at a time, in [`drain_rank`] order.
fn next(run: &BotRun, cards: &[RunCard]) -> bool {
    let busy = cards.iter().any(|card| card.run.status == BotRunStatus::Running);
    // Cards are newest first, and `min_by_key` keeps the first of equals: reversed, that is the oldest of the rank.
    let first = cards
        .iter()
        .rev()
        .filter(|card| card.run.status == BotRunStatus::Queued)
        .min_by_key(|card| drain_rank(card));
    !busy && first.is_none_or(|card| card.run.id == run.id)
}

/// When waiting run `run` could start: once it was sent, or once the run before it ended.
pub fn due_ms(run: &BotRun, cards: &[RunCard]) -> Option<i64> {
    let freed = cards.iter().filter_map(|card| ms(card.run.ended_at.as_deref())).max();
    ms(Some(&run.queued_at)).max(freed)
}

/// The line of the run the bot takes next.
fn starting(run: &BotRun, cards: &[RunCard], now_ms: i64) -> Line {
    let waited = due_ms(run, cards).map_or(0, |due| now_ms - due);
    if waited < SLOW_START_MS {
        return Line::Starting;
    }
    Line::Note(Note {
        trouble: false,
        title: format!("Not started yet · {}", duration_hours_minutes(waited)),
        detail: Some("It stays in line. You don't need to send it again.".into()),
        act: Some(Act::TakeBack),
    })
}

/// What a run the person's plan pays for waits for, as Gateway says on its card. None: it only waits its turn.
fn waits_for(reason: &RunReason) -> Option<Note> {
    let (title, detail, act) = match reason.code {
        RunReasonCode::PlanUsedUp => {
            let until = reason.until_ms.and_then(clock).map(|at| format!(" until {at}"));
            (
                format!("Your Claude plan is used up{}", until.unwrap_or_default()),
                Some("This starts then, or now on another account."),
                Some(Act::SwitchAccount),
            )
        }
        RunReasonCode::NoPlan => (
            "Connect your Claude plan to start this".into(),
            Some("Or change who pays in the gauge."),
            Some(Act::Connect),
        ),
        // The computer with the sign-in is off: it starts when that computer is back, with nothing to do here.
        RunReasonCode::WaitingForComputer => ("Waiting for your computer".into(), None, None),
        // A run that ended says these in its own note; a queued run never carries them.
        RunReasonCode::BudgetLimit
        | RunReasonCode::CloudUnavailable
        | RunReasonCode::StartFailed
        | RunReasonCode::DeliveryUncertain
        | RunReasonCode::HistoryOff
        | RunReasonCode::Unknown => return None,
    };
    Some(Note {
        trouble: false,
        title,
        detail: detail.map(String::from),
        act,
    })
}

/// `standing` of `card` in a chat whose conversation is `conversation`: None when the bot does not talk as one
/// conversation. While its machine waits for the owner's computer to sign it in (`needsSignIn`), the turn the bot takes
/// next says so, as a run that waits for that computer does. A late one keeps Take back: the computer may stay off
/// for hours. A run that is not a turn does not wait for that sign-in, and a line that says what else a run waits for
/// stays.
pub fn in_conversation(standing: Standing, card: &RunCard, conversation: Option<&Conversation>) -> Standing {
    let signing_in = conversation.is_some_and(|conversation| conversation.needs_sign_in);
    let act = match &standing.line {
        Line::Starting => None,
        // The late-start note.
        Line::Note(note) if note.act == Some(Act::TakeBack) => Some(Act::TakeBack),
        Line::Note(_) | Line::None | Line::Working => return standing,
    };
    if !signing_in || card.turn.is_none() || standing.place != Place::Chat {
        return standing;
    }
    Standing {
        place: Place::Chat,
        line: Line::Note(Note {
            trouble: false,
            title: WAITING_FOR_SIGN_IN.into(),
            detail: None,
            act,
        }),
    }
}

/// The line of a turn whose conversation waits for the owner's computer to sign it in.
pub const WAITING_FOR_SIGN_IN: &str = "Waiting for your computer";

/// A run the budget refused. One note: the run's own error says the same (`run_blocks` drops it).
fn budget_limit(reason: &RunReason) -> Note {
    let limit = reason
        .limit_micros
        .filter(|_| reason.level.as_deref().is_none_or(|level| level == "person"))
        .map(|micros| format!("Your limit is {} a month.", usd_rounded_cents(micros as f64 / 1e6)));
    Note {
        trouble: true,
        title: "You've reached your monthly limit".into(),
        detail: Some(limit.unwrap_or_else(|| "A Nexus budget refused this run.".into())),
        act: Some(Act::UsePlan),
    }
}

/// `ms` as this computer's clock shows it: "15:50".
fn clock(ms: i64) -> Option<String> {
    let at = chrono::DateTime::from_timestamp_millis(ms)?;
    Some(at.with_timezone(&chrono::Local).format("%H:%M").to_string())
}

/// What a run that failed or expired says. A trigger's run has no message to send again.
fn ended(card: &RunCard, outcome: Option<String>) -> Note {
    let run = &card.run;
    let started = ms(run.started_at.as_deref());
    // An older Gateway took a run that had waited too long only to end it.
    let late = started.is_some_and(|at| waited_ms(run, at) > MAX_WAIT_MS);
    let (title, detail) = if let Some((title, detail)) = not_started(card) {
        (title, Some(detail))
    } else if late {
        ("It did not start".into(), Some("It waited more than 6 hours.".into()))
    } else {
        let worked = started.zip(ms(run.ended_at.as_deref())).map(|(from, to)| to - from);
        let after = worked
            .and_then(|ms| u64::try_from(ms).ok())
            .map(|ms| format!("After {}.", duration_precise(ms)));
        ("It stopped before it could answer".into(), outcome.or(after))
    };
    Note {
        trouble: true,
        title,
        detail,
        act: card.message.is_some().then_some(Act::SendAgain),
    }
}

fn ms(time: Option<&str>) -> Option<i64> {
    time.and_then(epoch_ms)
}

/// How long `run` had waited at `at_ms`; 0 when its time does not read.
fn waited_ms(run: &BotRun, at_ms: i64) -> i64 {
    epoch_ms(&run.queued_at).map_or(0, |queued| (at_ms - queued).max(0))
}

#[cfg(test)]
#[path = "bots_run_state_tests.rs"]
mod tests;
