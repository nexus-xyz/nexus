//! What each turn of a conversation bot's chat did. Part of [`Bots`]: a conversation's turns have no session of their
//! own. Their events are in the conversation's session, one per generation, which the chat reads once and follows
//! while a turn in it is live ([`Bots::follow_turns`]). Each turn shows only its own part of it ([`window`]).
//!
//! The events come from Gateway's stored history, as a run's do (`bots_runs.rs`), so reading never wakes the bot's
//! machine. Reading only reads: it never sends a message, a claim or a sign-in.

use gpui_kit::{AsyncApp, Context, WeakEntity};
use nexus_client::bot_conversation::{Conversation, Turn};
use nexus_client::bot_sessions::RunCard;
use nexus_cloud::desktop::history::HistoryPage;

use super::chat::{FOLLOW_EVERY, RETRY_EVERY, live};
use super::runs::{self, Found, LATE_READS, Next, READ_AT_OPEN, RunEvent, RunEvents, RunLog};
use super::{Bots, BotsEvent, Call};

/// The session whose history holds `card`'s turn: the turn's own, or else the conversation's when the turn is of its
/// generation. None for a card with no turn: a run of today's chat.
pub fn turn_session<'a>(card: &'a RunCard, conversation: Option<&'a Conversation>) -> Option<&'a str> {
    let turn = card.turn.as_ref()?;
    turn.session_id.as_deref().or_else(|| {
        conversation
            .filter(|conversation| conversation.generation == turn.generation)
            .and_then(|conversation| conversation.session_id.as_deref())
    })
}

/// The part of `events` that is `turn`'s: from its start event to its end event, both in. A turn with no end yet stops
/// before `next_start`, the start of the next turn in its session, so a card read late never shows the next turn's
/// events. A turn the machine has not taken yet has none.
pub fn window<'a>(events: &'a [RunEvent], turn: &Turn, next_start: Option<i64>) -> &'a [RunEvent] {
    let Some(start) = turn.start_event else {
        return &[];
    };
    let from = events.partition_point(|event| event.0 < start);
    let to = match turn.end_event.or(next_start.map(|next| next - 1)) {
        Some(end) => events.partition_point(|event| event.0 <= end),
        None => events.len(),
    };
    &events[from..to.max(from)]
}

/// The start of the first turn after `turn` among `cards` in the same session `session`.
fn next_start(cards: &[RunCard], conversation: Option<&Conversation>, session: &str, turn: &Turn) -> Option<i64> {
    let start = turn.start_event?;
    cards
        .iter()
        .filter(|card| turn_session(card, conversation) == Some(session))
        .filter_map(|card| card.turn.as_ref()?.start_event)
        .filter(|other| *other > start)
        .min()
}

impl Bots {
    /// What was read of conversation session `session`.
    pub fn conversation_log(&self, session: &str) -> &RunLog {
        self.turn_logs.get(session).unwrap_or(&RunLog::Unread)
    }

    /// The events of run `run`'s turn in bot `id`'s chat, in order. Empty for a run with no turn, or one not read yet.
    pub fn turn_events(&self, id: &str, run: &str) -> &[RunEvent] {
        let Some(chat) = self.chat(id).ready() else {
            return &[];
        };
        let conversation = chat.session.conversation.as_ref();
        let Some(card) = chat.cards.iter().find(|card| card.run.id == run) else {
            return &[];
        };
        let (Some(turn), Some(session)) = (card.turn.as_ref(), turn_session(card, conversation)) else {
            return &[];
        };
        let next = next_start(&chat.cards, conversation, session, turn);
        window(self.conversation_log(session).events(), turn, next)
    }

    /// Read the conversation sessions bot `id`'s open chat shows: those of its newest turns and of each live one, and
    /// follow each while a turn in it is live. A session already read or being read is left as it is.
    pub fn follow_turns(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(chat) = self.chat(id).ready() else {
            return;
        };
        let conversation = chat.session.conversation.as_ref();
        let mut wanted: Vec<String> = Vec::new();
        let turns = chat.cards.iter().filter(|card| card.turn.is_some());
        for (at, card) in turns.enumerate() {
            let Some(session) = turn_session(card, conversation) else {
                continue;
            };
            let other = match self.conversation_log(session) {
                RunLog::Unread => true,
                RunLog::Failed => live(card.run.status),
                // A turn came live after the last read ended: read on. A read still going keeps on by itself.
                RunLog::Read(_) => live(card.run.status),
                RunLog::Reading | RunLog::Closed(_) => false,
            };
            if other && (at < READ_AT_OPEN || live(card.run.status)) && !wanted.iter().any(|seen| seen == session) {
                wanted.push(session.to_string());
            }
        }
        for session in wanted {
            self.read_turns(id, &session, cx);
        }
    }

    /// Read conversation session `session` of bot `id`'s chat, and follow it while a turn in it is live.
    fn read_turns(&mut self, id: &str, session: &str, cx: &mut Context<Self>) {
        let call = Call::Turns(session.to_string());
        let Some(gateway) = self.gateway.clone() else {
            return;
        };
        if self.calls.contains_key(&call) {
            return;
        }
        if !matches!(self.conversation_log(session), RunLog::Read(_)) {
            self.turn_logs.insert(session.into(), RunLog::Reading);
        }
        let (id, session, org) = (id.to_string(), session.to_string(), self.org.clone());
        let task = cx.spawn(async move |this, cx| {
            let (mut late, mut place) = (0, None);
            loop {
                let after = last_seq(&this, &session, cx);
                let found = runs::read(&gateway, &session, &mut place, after).await;
                let next = this
                    .update(cx, |this, cx| {
                        if this.org != org {
                            return Next::Done;
                        }
                        let next = this.take_turns(&id, &session, found, &mut late);
                        if matches!(next, Next::Done) {
                            this.calls.remove(&Call::Turns(session.clone()));
                        }
                        cx.emit(BotsEvent::Chat(id.clone()));
                        cx.notify();
                        next
                    })
                    .unwrap_or(Next::Done);
                match next {
                    Next::Now => {}
                    Next::After(wait) => cx.background_executor().timer(wait).await,
                    Next::Done => return,
                }
            }
        });
        self.calls.insert(call, task);
        cx.notify();
    }

    /// The cards of bot `id`'s chat whose turns are in session `session`. None once the chat no longer shows any:
    /// after Start fresh, or in another organization.
    fn turns_in(&self, id: &str, session: &str) -> Option<Vec<&RunCard>> {
        let chat = self.chat(id).ready()?;
        let conversation = chat.session.conversation.as_ref();
        let cards: Vec<&RunCard> = chat
            .cards
            .iter()
            .filter(|card| turn_session(card, conversation) == Some(session))
            .collect();
        let current = conversation.and_then(|conversation| conversation.session_id.as_deref()) == Some(session);
        (current || !cards.is_empty()).then_some(cards)
    }

    /// Put what a read of conversation session `session` `found` in its log, and say when to read next.
    fn take_turns(&mut self, id: &str, session: &str, found: Found, late: &mut usize) -> Next {
        let Some(cards) = self.turns_in(id, session) else {
            // A reply for a session the chat let go of changes nothing.
            self.turn_logs.remove(session);
            return Next::Done;
        };
        let running = cards.iter().any(|card| live(card.run.status));
        let last_end = cards.iter().filter_map(|card| card.turn.as_ref()?.end_event).max();
        let log = self.turn_logs.entry(session.into()).or_default();
        let (started, page) = match found {
            Found::Closed(why) => {
                *log = RunLog::Closed(why);
                return Next::Done;
            }
            Found::Failed if running => return Next::After(FOLLOW_EVERY),
            // A failed read of turns that ended is tried again a few times: nothing reads them again once it gives up,
            // and the chat would show those turns without the bot's answers.
            Found::Failed if *late < LATE_READS => {
                *late += 1;
                return Next::After(RETRY_EVERY);
            }
            Found::Failed => {
                if *log == RunLog::Reading {
                    *log = RunLog::Failed;
                }
                return Next::Done;
            }
            Found::Starting => (false, HistoryPage::default()),
            Found::Page(page) => (true, page),
        };
        if !matches!(log, RunLog::Read(_)) {
            *log = RunLog::Read(RunEvents {
                session: session.into(),
                ..Default::default()
            });
        }
        let RunLog::Read(read) = log else {
            return Next::Done;
        };
        if runs::append(read, started, page) {
            return Next::Now;
        }
        if running {
            return Next::After(FOLLOW_EVERY);
        }
        let held = read.events.last().map(|event| event.0);
        let complete = last_end.is_some_and(|end| held >= Some(end));
        if complete || *late >= LATE_READS {
            return Next::Done;
        }
        *late += 1;
        Next::After(FOLLOW_EVERY)
    }
}

/// The last event held of conversation session `session`.
fn last_seq(bots: &WeakEntity<Bots>, session: &str, cx: &mut AsyncApp) -> i64 {
    bots.read_with(cx, |bots, _| {
        bots.conversation_log(session)
            .events()
            .last()
            .map_or(0, |event| event.0)
    })
    .unwrap_or_default()
}
