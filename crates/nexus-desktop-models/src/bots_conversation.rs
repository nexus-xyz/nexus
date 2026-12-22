//! Whether a bot's chat is one long conversation or today's chat of runs. Part of [`Bots`].
//!
//! Gateway's `features.botConversation` says it serves conversations to this sign-in: the flag, the tenant's cloud
//! history, and an image host that runs turns. The window passes it in with [`Bots::set_conversation_served`]. A bot
//! then talks as one conversation when it is a custom bot on a Nexus machine that a company owns or Nexus pays for, or
//! a personal bot on its owner's plan once the app has signed in its machine (`conversation.enrolled`). Anything else,
//! and every bot on an older Gateway, keeps today's chat, where each message starts a run.

use gpui_kit::Context;
use nexus_client::bot_sessions::BotSession;
use nexus_client::bots::{Bot, BotKind, BotOwnerKind, BotPays, BotRunsOn};

use super::Bots;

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
}

#[cfg(test)]
#[path = "bots_conversation_tests.rs"]
mod tests;
