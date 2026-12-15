//! Rename and delete a bot, for its "…" menu (`bots_menu.rs`). Part of [`Bots`].
//!
//! A rename's answered bot replaces it in the list. A delete takes the bot out of the list, with what was read for
//! it, and ends with [`BotsEvent::Deleted`] or [`BotsEvent::DeleteFailed`]. Gateway answers 404 for a bot deleted
//! already, which counts as deleted.

use gpui_kit::Context;
use nexus_client::bot_work::UpdateBotRequest;
use nexus_client::bots::{self, Bot};
use nexus_client::error::Error;
use nexus_desktop_services::gateway_call::Verb;

use super::{Bots, BotsEvent, Call, Load, WriteState};

impl Bots {
    /// Bot `id`'s last rename.
    pub fn renaming(&self, id: &str) -> &WriteState {
        self.renaming.get(id).unwrap_or(&WriteState::Idle)
    }

    /// Bot `id`'s delete.
    pub fn deleting(&self, id: &str) -> &WriteState {
        self.deleting.get(id).unwrap_or(&WriteState::Idle)
    }

    /// Rename bot `id` to `name` (checked with `bots_menu::new_name`). Ends with [`BotsEvent::Updated`].
    pub fn rename(&mut self, id: &str, name: String, cx: &mut Context<Self>) {
        let Some(gateway) = self.gateway.clone() else {
            return;
        };
        let body = UpdateBotRequest {
            name: Some(name),
            ..Default::default()
        };
        let body = serde_json::to_value(&body).ok();
        let call = gateway.write_keyed(Verb::Patch, bots::one(id), body, uuid::Uuid::new_v4().to_string());
        let key = id.to_string();
        self.renaming.insert(key.clone(), WriteState::Sending);
        self.call(Call::Rename(key.clone()), call, cx, move |this, answer, cx| {
            let state = match answer.map(|value| bots::read_bot(&value)) {
                Ok(Some(bot)) => {
                    this.put(bot);
                    WriteState::Idle
                }
                Ok(None) => WriteState::Failed("Nexus answered with no bot. Try again.".into()),
                Err(error) => WriteState::Failed(error),
            };
            this.renaming.insert(key.clone(), state);
            cx.emit(BotsEvent::Updated(key));
        });
        cx.notify();
    }

    /// Delete bot `id`. The bot stays in the list until Gateway answers.
    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(gateway) = self.gateway.clone() else {
            return;
        };
        let call = gateway.write_keyed(Verb::Delete, bots::one(id), None, uuid::Uuid::new_v4().to_string());
        let key = id.to_string();
        self.deleting.insert(key.clone(), WriteState::Sending);
        self.call_detailed(
            Call::Delete(key.clone()),
            call,
            cx,
            move |this, answer, cx| match deleted(answer) {
                Ok(()) => {
                    this.forget(&key);
                    cx.emit(BotsEvent::Deleted(key));
                }
                Err(line) => {
                    this.deleting.insert(key.clone(), WriteState::Failed(line.clone()));
                    cx.emit(BotsEvent::DeleteFailed(key, line));
                }
            },
        );
        cx.notify();
    }

    /// Take bot `id` out of the list, with everything read or sent for it. Its calls still running land in maps nobody
    /// reads, and go with the next organization.
    fn forget(&mut self, id: &str) {
        if let Load::Ready(list) = &mut self.list {
            list.retain(|bot: &Bot| bot.id != id);
        }
        self.runs.remove(id);
        self.memory.remove(id);
        self.chats.remove(id);
        self.toggling.remove(id);
        self.saving.remove(id);
        self.sending.remove(id);
        self.renaming.remove(id);
        self.deleting.remove(id);
    }
}

/// A delete's answer: done, or the line to show. A 404 means the bot is gone already.
fn deleted(answer: nexus_client::Result<serde_json::Value>) -> Result<(), String> {
    match answer {
        Ok(_) => Ok(()),
        Err(Error::Core(error)) if error.status == 404 => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}
