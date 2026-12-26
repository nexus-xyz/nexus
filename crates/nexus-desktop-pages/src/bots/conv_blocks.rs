//! A conversation bot's chat as the transcript's blocks (design "Bot conversation: triggers"). Each turn is the
//! person's message, or the event that woke the bot on its side, then the bot's answer from the conversation's history.
//! A turn the bot ended with nothing to say keeps its event and one faint line; quiet events of one trigger in a row
//! fold into one counted row, which opens in place. A worker session the bot started is a card under the turn that
//! started it. Where the conversation begins anew (Start fresh, another agent, a lost machine, a long idle), a divider
//! says so. A run with no turn (from before the conversation) draws as it always did.

use nexus_client::bot_conversation::{Turn, TurnKind, TurnState};
use nexus_client::bot_sessions::{CardRole, RunCard};
use nexus_desktop_models::bots::chat::live;
use nexus_desktop_models::bots::runs::{RunEvent, RunLog};
use nexus_desktop_models::code_blocks::Block;
use nexus_desktop_sessions::transcript_reading::Receipt;
use nexus_workbench::event::WbEvent;
use serde_json::Value;

use super::run_blocks::{ChatBlocks, Segment, answer, answered_at, base, chat_blocks, message, ms, numbered, push_run};

/// The faint line of an event the person skipped while it waited.
pub const SKIPPED: &str = "Skipped";

/// The most of an event's payload its row opens to.
const PAYLOAD_ROWS: usize = 8;

/// A row the bot page draws itself.
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum Head {
    Event(EventHead),
    Fold(Fold),
    Worker(WorkerCard),
    /// "New conversation" over the first turn of a generation, keyed by that turn's run: the turns under it start from a
    /// new context.
    Divider(String),
}

/// The event that woke the bot for one turn, on the bot's side of the chat.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct EventHead {
    pub run: String,
    /// `time`, `github`, `slack`, … as Gateway names it; `manual` for Run now.
    pub source: String,
    /// The event's own kind, such as `pull_request.opened`.
    pub kind: Option<String>,
    pub title: Option<String>,
    /// How many inputs of one trigger the turn took: more than one when they merged while the bot was busy.
    pub merged: usize,
    pub at: i64,
    /// What the event carried, as label and value, for the row that opens.
    pub payload: Vec<(String, String)>,
    /// The bot ended the turn with nothing to say.
    pub quiet: bool,
}

/// Quiet turns of one trigger in a row, as one counted row.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct Fold {
    /// Its first turn's run: the key that keeps it open.
    pub key: String,
    pub count: usize,
    pub source: String,
    pub kind: Option<String>,
    pub from: i64,
    pub to: i64,
    pub open: bool,
}

/// A session the bot started for real work.
#[derive(Debug, Clone, PartialEq, Hash)]
pub struct WorkerCard {
    pub session: String,
    /// Its title once it ended. None while it works.
    pub title: Option<String>,
    pub done: bool,
    /// Once it ended: the first line of what the bot said of its end, when that was read.
    pub result: Option<String>,
}

/// What the chat knows of a worker session's end, from the `worker_end` turn that reported it.
struct WorkerEnd<'a> {
    session: &'a str,
    title: Option<String>,
    result: Option<String>,
}

/// The first line of the bot's answer in a turn's `events`: its first top-level text, past the turn's own prompt. An
/// answer that opens with a tool call gives the first text after it. The bot's `OUTCOME:` line is for its memory, not
/// the person, so it is skipped, as the run's own answer skips it.
pub fn result_line(events: &[RunEvent]) -> Option<String> {
    events.iter().find_map(|(_, _, event)| match event {
        Some(WbEvent::Text { text, parent: None, .. }) => text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with("OUTCOME:"))
            .map(str::to_string),
        _ => None,
    })
}

/// The chat's blocks. `conversation` says the bot is one conversation here (`Bots::conversation`): without it the chat
/// is drawn run by run, as it was. `turn_events` are a turn's own events; `open` says which folds the person opened.
pub fn blocks<'a>(
    conversation: bool,
    cards: &[RunCard],
    older: usize,
    shown: impl Fn(&RunCard) -> bool,
    log: impl Fn(&str) -> &'a RunLog,
    turn_events: impl Fn(&RunCard) -> &'a [RunEvent],
    open: impl Fn(&str) -> bool,
) -> ChatBlocks {
    if !conversation {
        return chat_blocks(cards, older, shown, log);
    }
    let runs: Vec<(usize, &RunCard)> = numbered(cards, older).filter(|(_, card)| shown(card)).collect();
    let ends: Vec<WorkerEnd> = cards
        .iter()
        .filter_map(|card| {
            // Only a worker's own end says it finished, as History does.
            let turn = card.turn.as_ref().filter(|turn| turn.kind == TurnKind::WorkerEnd)?;
            let worker = turn.worker.as_ref()?;
            Some(WorkerEnd {
                session: &worker.session_id,
                title: worker.title.clone(),
                result: result_line(turn_events(card)),
            })
        })
        .collect();
    let mut chat = ChatBlocks::default();
    let mut generation = None;
    let mut at = 0;
    while at < runs.len() {
        let (n, card) = runs[at];
        let Some(turn) = &card.turn else {
            push_run(&mut chat, n, card, log(&card.run.id));
            at += 1;
            continue;
        };
        // A turn not sent yet has no generation (0): it neither starts one nor ends one.
        if turn.generation > 0 {
            if generation.is_some_and(|last| last != turn.generation) {
                head(&mut chat, Head::Divider(card.run.id.clone()));
            }
            generation = Some(turn.generation);
        }
        let fold = runs[at..]
            .iter()
            .take_while(|(_, next)| folds(next) && next.turn.as_ref().is_some_and(|next| same_quiet(turn, next)))
            .count();
        if fold >= 2 {
            let folded = &runs[at..at + fold];
            let key = card.run.id.clone();
            let open = open(&key);
            chat.heads.push((
                chat.blocks.len(),
                Head::Fold(Fold {
                    key: key.clone(),
                    count: fold,
                    source: source(turn).to_string(),
                    kind: first_event(turn).and_then(|event| event.kind.clone()),
                    from: ms(&card.run.queued_at),
                    to: ms(&folded[fold - 1].1.run.queued_at),
                    open,
                }),
            ));
            chat.blocks.push(Block::Notice(key));
            if open {
                for (n, card) in folded {
                    push_turn(&mut chat, *n, card, &[], &runs, &ends);
                }
            }
            at += fold;
            continue;
        }
        push_turn(&mut chat, n, card, turn_events(card), &runs, &ends);
        at += 1;
    }
    chat
}

/// Whether `card`'s turn can fold with quiet ones like it: the bot ended it with nothing to say, and no person started
/// it.
fn folds(card: &RunCard) -> bool {
    card.turn
        .as_ref()
        .is_some_and(|turn| turn.quiet && !turn.kind.by_person() && !live(card.run.status))
}

/// Whether turn `next` is quiet, from the same trigger as `turn`, and in its conversation.
fn same_quiet(turn: &Turn, next: &Turn) -> bool {
    next.quiet
        && next.generation == turn.generation
        && !next.kind.by_person()
        && source(next) == source(turn)
        && first_event(next).and_then(|event| event.kind.as_deref())
            == first_event(turn).and_then(|event| event.kind.as_deref())
}

/// One turn: its head, the bot's answer unless it was quiet, and the sessions it started.
fn push_turn(
    chat: &mut ChatBlocks,
    n: usize,
    card: &RunCard,
    events: &[RunEvent],
    runs: &[(usize, &RunCard)],
    ends: &[WorkerEnd],
) {
    let Some(turn) = &card.turn else {
        return;
    };
    let base = base(n);
    let first = chat.blocks.len();
    let by_person = turn.kind == TurnKind::Message && card.message.is_some();
    // A skipped event never reached the bot: like a quiet one, it keeps its event and one faint line.
    let quiet = (turn.quiet && !turn.kind.by_person()) || turn.skipped;
    match (by_person, turn.kind, &turn.worker) {
        (true, ..) => chat
            .blocks
            .push(message(base, card, card.message.as_deref().unwrap_or_default())),
        // The card under the turn that started the session stands for its end, while that turn is in the chat.
        (false, TurnKind::WorkerEnd, Some(worker)) if runs.iter().any(|(_, card)| card.run.id == worker.origin_run) => {
        }
        (false, TurnKind::WorkerEnd, Some(worker)) => head(
            chat,
            Head::Worker(WorkerCard {
                session: worker.session_id.clone(),
                title: worker.title.clone(),
                done: true,
                result: ends
                    .iter()
                    .find(|end| end.session == worker.session_id)
                    .and_then(|end| end.result.clone()),
            }),
        ),
        _ => head(chat, Head::Event(event_head(card, turn, quiet))),
    }
    if !quiet {
        chat.blocks.extend(answer(card, events, base));
    }
    let workers = card.sessions.iter().filter(|session| session.role == CardRole::Worker);
    for session in workers {
        let end = ends.iter().find(|end| end.session == session.id);
        head(
            chat,
            Head::Worker(WorkerCard {
                session: session.id.clone(),
                title: end.and_then(|end| end.title.clone()),
                done: end.is_some(),
                result: end.and_then(|end| end.result.clone()),
            }),
        );
    }
    if chat.blocks.len() == first {
        return;
    }
    chat.segments.push(Segment {
        run: card.run.id.clone(),
        base,
        first,
        last: chat.blocks.len() - 1,
        live: live(card.run.status),
        message: by_person.then_some(base),
        receipt: turn_receipt(turn, events),
        quiet: quiet.then(|| match turn.skipped {
            true => SKIPPED.to_string(),
            false => turn.quiet_reason.clone().unwrap_or_default(),
        }),
        posted: turn.posted.iter().map(|posted| posted.target.clone()).collect(),
        legacy: None,
    });
}

/// A row the page draws itself, with a stand-in block so the list keeps its place.
fn head(chat: &mut ChatBlocks, head: Head) {
    let ix = chat.blocks.len();
    chat.blocks.push(Block::Notice(match &head {
        Head::Event(event) => event.run.clone(),
        Head::Fold(fold) => fold.key.clone(),
        Head::Worker(worker) => worker.session.clone(),
        Head::Divider(run) => format!("{run}-new-conversation"),
    }));
    chat.heads.push((ix, head));
}

fn event_head(card: &RunCard, turn: &Turn, quiet: bool) -> EventHead {
    let event = turn.members.iter().rev().find_map(|member| member.event.as_ref());
    let mut payload = Vec::new();
    if let Some(kind) = event.and_then(|event| event.kind.as_deref()) {
        payload.push(("Trigger".to_string(), kind.to_string()));
    }
    if let Some(Value::Object(fields)) = event.and_then(|event| event.payload.as_ref()) {
        let scalars = fields
            .iter()
            .filter_map(|(key, value)| Some((key.clone(), scalar(value)?)));
        payload.extend(scalars.take(PAYLOAD_ROWS));
    }
    if let Some(id) = turn.members.iter().rev().find_map(|member| member.event_id.clone()) {
        payload.push(("Event".to_string(), id));
    }
    EventHead {
        run: card.run.id.clone(),
        source: source(turn).to_string(),
        kind: event.and_then(|event| event.kind.clone()),
        title: event
            .and_then(|event| event.title.clone())
            .or_else(|| card.message.clone()),
        merged: turn.members.len().max(1),
        at: ms(&card.run.queued_at),
        payload,
        quiet,
    }
}

/// A payload value that reads on one line.
fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn first_event(turn: &Turn) -> Option<&nexus_client::bot_conversation::MemberEvent> {
    turn.members.iter().find_map(|member| member.event.as_ref())
}

/// What woke the bot for `turn`, as Gateway names it.
fn source(turn: &Turn) -> &str {
    match (first_event(turn), turn.kind) {
        (Some(event), _) => &event.source,
        (None, TurnKind::RunNow) => "manual",
        (None, TurnKind::BotMessage) => "bot",
        (None, TurnKind::WorkerEnd) => "worker",
        (None, _) => "",
    }
}

/// Where a person's message stands with the bot: read once the bot answered in the conversation, or once its machine
/// took the turn.
fn turn_receipt(turn: &Turn, events: &[RunEvent]) -> Receipt {
    if let Some(at) = answered_at(events) {
        return Receipt::Read(Some(at));
    }
    match turn.state {
        TurnState::Accepted | TurnState::Stopping | TurnState::Done | TurnState::Stopped => Receipt::Read(None),
        _ => Receipt::Sent,
    }
}

#[cfg(test)]
#[path = "conv_blocks_tests.rs"]
mod tests;
