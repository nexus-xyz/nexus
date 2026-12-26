//! Whether a bot's chat is one long conversation or today's chat of runs. Part of [`Bots`].
//!
//! Gateway's `features.botConversation` says it serves conversations to this sign-in: the flag, the tenant's cloud
//! history, and an image host that runs turns. The window passes it in with [`Bots::set_conversation_served`]. A bot
//! then talks as one conversation when it is a custom bot on a Nexus machine that a company owns or Nexus pays for, or
//! a personal bot on its owner's plan once the app has signed in its machine (`conversation.enrolled`). Anything else,
//! and every bot on an older Gateway, keeps today's chat, where each message starts a run.

use gpui_kit::Context;
use nexus_client::bot_conversation::{self, TurnState};
use nexus_client::bot_sessions::BotSession;
use nexus_client::bots::{Bot, BotKind, BotOwnerKind, BotPays, BotRunsOn};
use nexus_desktop_services::gateway_call::Verb;

use super::{Bots, BotsEvent, Call, WriteState};

/// Bot `bot` talks as one conversation. `served` is `features.botConversation`; `session` is its chat's session,
/// once read.
pub fn conversation(served: bool, bot: &Bot, session: Option<&BotSession>) -> bool {
    if !served || bot.kind != BotKind::Custom || bot.runs_on != BotRunsOn::Cloud {
        return false;
    }
    // Gateway runs a company bot and one Nexus pays for as a conversation. A personal bot on its own plan joins once
    // signed in; one on its own API key keeps a run per message.
    if bot.owner_kind == BotOwnerKind::Company || bot.pays == Some(BotPays::Credits) {
        return true;
    }
    bot.pays == Some(BotPays::Plan)
        && session
            .and_then(|session| session.conversation.as_ref())
            .is_some_and(|conversation| conversation.enrolled)
}

impl Bots {
    /// Gateway serves conversations to the window's sign-in (`features.botConversation`).
    pub fn conversation_served(&self) -> bool {
        self.conversation_served
    }

    /// The window read its account: take what it says of conversations.
    pub fn set_conversation_served(&mut self, served: bool, cx: &mut Context<Self>) {
        if self.conversation_served != served {
            self.conversation_served = served;
            cx.notify();
        }
    }

    /// Bot `id` talks as one conversation ([`conversation`]); false while the bot is unknown.
    pub fn is_conversation(&self, id: &str) -> bool {
        let session = self.chat(id).ready().map(|chat| &chat.session);
        self.bot(id)
            .is_some_and(|bot| conversation(self.conversation_served, bot, session))
    }

    /// Bot `id` talks as one conversation that has begun, so Start fresh has something to end, and nothing of that
    /// conversation is under way: no turn the bot works on, no Stop or Skip on its way. Those would act on a
    /// conversation the chat no longer follows. False until its chat was read.
    pub fn can_start_fresh(&self, id: &str) -> bool {
        let Some(chat) = self.chat(id).ready() else {
            return false;
        };
        let begun = chat
            .session
            .conversation
            .as_ref()
            .is_some_and(|conversation| conversation.session_id.is_some());
        let under_way = chat.cards.iter().any(|card| {
            let working = card.turn.as_ref().is_some_and(|turn| {
                matches!(
                    turn.state,
                    TurnState::Leased | TurnState::Sending | TurnState::Accepted | TurnState::Stopping
                )
            });
            working || self.skipping(&card.run.id) || *self.stopping(&card.run.id) == WriteState::Sending
        });
        begun && !under_way && self.is_conversation(id)
    }

    /// Whether bot `id`'s conversation is starting fresh now.
    pub fn starting_fresh(&self, id: &str) -> bool {
        self.calls.contains_key(&Call::Fresh(id.to_string()))
    }

    /// Start bot `id`'s conversation fresh: Start fresh in its "…" menu. Gateway begins a new conversation with the
    /// next input and removes nothing, so the old turns stay in History. The chat reads its session again after.
    /// When it fails, the box says why ([`Bots::sending`]).
    pub fn start_fresh(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(gateway) = self.gateway.clone().filter(|_| !self.starting_fresh(id)) else {
            return;
        };
        let Some(session) = self.chat(id).ready().map(|chat| chat.session.id.clone()) else {
            return;
        };
        let call = gateway.write_keyed(
            Verb::Post,
            bot_conversation::fresh(id, &session),
            None,
            uuid::Uuid::new_v4().to_string(),
        );
        let id = id.to_string();
        self.call_detailed(Call::Fresh(id.clone()), call, cx, move |this, answer, cx| {
            this.calls.remove(&Call::Fresh(id.clone()));
            if let Err(error) = answer {
                this.sending.insert(id.clone(), WriteState::Failed(error.to_string()));
            }
            this.open_chat(&id, cx);
            cx.emit(BotsEvent::Chat(id));
        });
        cx.notify();
    }
}

#[cfg(test)]
#[path = "bots_conversation_tests.rs"]
mod tests;
