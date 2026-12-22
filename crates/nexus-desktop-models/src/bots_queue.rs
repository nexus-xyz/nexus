//! Taking back a message that waits for its bot: the X and Edit on the composer's queue, and "Take back" on a late
//! start. Skipping a trigger's waiting events: the X on their row. Part of [`Bots`]. Gateway has the last word: a run
//! that started meanwhile goes on.

use std::time::Duration;

use gpui_kit::Context;
use nexus_client::Error;
use nexus_client::bots::BotRunStatus;
use nexus_client::{bot_conversation, bot_work};
use nexus_desktop_services::gateway_call::Verb;

use super::{Bots, BotsEvent, Call, Load, WriteState};

/// How many times a skip is sent while Gateway answers that the bot is busy, and the wait between them.
pub const SKIP_TRIES: u32 = 3;
pub const SKIP_WAIT: Duration = Duration::from_millis(300);

/// What the box says when every try of a skip found the bot busy.
pub const SKIP_BUSY: &str = "The bot was busy, so these were not skipped. Try again.";
/// What the box says when the events started before the skip reached Gateway.
pub const SKIP_STARTED: &str = "It already started, so it was not skipped.";

impl Bots {
    /// Whether a waiting message can be taken back. False once Gateway answered that it has no such route.
    pub fn takes_back(&self) -> bool {
        !self.keeps_queued
    }

    /// Whether run `run` is being taken back now.
    pub fn taking_back(&self, run: &str) -> bool {
        self.calls.contains_key(&Call::TakeBack(run.to_string()))
    }

    /// Take back waiting run `run` of bot `id`. It ends with [`BotsEvent::TakenBack`], which carries the message when
    /// the person took it to `edit` it. When it cannot be taken back, the box says why ([`Bots::sending`]).
    pub fn take_back(&mut self, id: &str, run: &str, edit: bool, cx: &mut Context<Self>) {
        let Some(gateway) = self.gateway.clone().filter(|_| !self.taking_back(run)) else {
            return;
        };
        let call = gateway.write_keyed(
            Verb::Post,
            bot_work::cancel_run(id, run),
            None,
            uuid::Uuid::new_v4().to_string(),
        );
        let (id, run) = (id.to_string(), run.to_string());
        self.call_detailed(Call::TakeBack(run.clone()), call, cx, move |this, answer, cx| {
            this.calls.remove(&Call::TakeBack(run.clone()));
            match answer {
                Ok(_) => {
                    let text = this.cancelled(&id, &run).filter(|_| edit);
                    cx.emit(BotsEvent::TakenBack { id: id.clone(), text });
                    this.load_runs(&id, cx);
                }
                Err(error) => {
                    let status = match &error {
                        Error::Core(error) => Some(error.status),
                        _ => None,
                    };
                    this.keeps_queued |= status.is_some_and(bot_work::not_served);
                    let line = match status {
                        Some(409) => "It already started, so it was not taken back.".into(),
                        Some(status) if bot_work::not_served(status) => {
                            "This message can't be taken back here.".to_string()
                        }
                        _ => error.to_string(),
                    };
                    this.sending.insert(id.clone(), WriteState::Failed(line));
                }
            }
            // The run may have moved on: show where it is now.
            this.open_chat(&id, cx);
            cx.emit(BotsEvent::Chat(id));
        });
        cx.notify();
    }

    /// Whether the waiting group of run `run` is being skipped now.
    pub fn skipping(&self, run: &str) -> bool {
        self.calls.contains_key(&Call::Skip(run.to_string()))
    }

    /// Skip the waiting events of conversation bot `id` that run `run` merges with: the ✕ on a trigger's queue row.
    /// Gateway drops them all, and the chat keeps a faint "Skipped" line for each. While another write holds the bot,
    /// Gateway answers 409 `bot_busy`: the skip is tried again [`SKIP_TRIES`] times in all, then the box says why.
    pub fn skip(&mut self, id: &str, run: &str, cx: &mut Context<Self>) {
        if self.skipping(run) {
            return;
        }
        self.skip_try(id, run, 1, cx);
    }

    /// Each try has a key of its own: Gateway keeps a keyed write's answer, so a try with the same key could get the
    /// same `bot_busy` back. Skipping a group twice is safe, so a fresh key never skips more than the person asked.
    fn skip_try(&mut self, id: &str, run: &str, tried: u32, cx: &mut Context<Self>) {
        let Some(gateway) = self.gateway.clone() else {
            return;
        };
        let key = uuid::Uuid::new_v4().to_string();
        let call = gateway.write_keyed(Verb::Post, bot_conversation::skip_run(id, run), None, key);
        let (id, run) = (id.to_string(), run.to_string());
        self.call_detailed(Call::Skip(run.clone()), call, cx, move |this, answer, cx| {
            this.calls.remove(&Call::Skip(run.clone()));
            let busy = |error: &Error| match error {
                Error::Core(error) => error.status == 409 && error.code.as_deref() == Some(bot_conversation::BOT_BUSY),
                _ => false,
            };
            match answer {
                Err(error) if busy(&error) && tried < SKIP_TRIES => {
                    // The wait holds the call's place, so the row stays busy and a second ✕ does nothing.
                    let waiting = Call::Skip(run.clone());
                    let again = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(SKIP_WAIT).await;
                        let _ = this.update(cx, |this, cx| {
                            this.calls.remove(&Call::Skip(run.clone()));
                            this.skip_try(&id, &run, tried + 1, cx);
                        });
                    });
                    this.calls.insert(waiting, again);
                    return;
                }
                Ok(_) => {}
                Err(error) => {
                    let line = match &error {
                        _ if busy(&error) => SKIP_BUSY.to_string(),
                        Error::Core(error) if error.status == 409 => SKIP_STARTED.into(),
                        _ => error.to_string(),
                    };
                    this.sending.insert(id.clone(), WriteState::Failed(line));
                }
            }
            this.load_runs(&id, cx);
            this.open_chat(&id, cx);
            cx.emit(BotsEvent::Chat(id));
        });
        cx.notify();
    }

    /// Show run `run` as cancelled at once, and answer its message.
    fn cancelled(&mut self, id: &str, run: &str) -> Option<String> {
        let Some(Load::Ready(chat)) = self.chats.get_mut(id) else {
            return None;
        };
        let card = chat.cards.iter_mut().find(|card| card.run.id == run)?;
        card.run.status = BotRunStatus::Cancelled;
        card.message.clone()
    }
}
