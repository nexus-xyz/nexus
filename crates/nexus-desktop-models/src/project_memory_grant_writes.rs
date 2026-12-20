//! The writes of a project's bot grants (`project_memory_grants.rs` holds the reads and the authorization epoch). A
//! project admin gives a bot read, or read and write, access to the project's notes, and removes it. Each write is a
//! `PUT` or `DELETE` of `/v1/projects/{id}/memory/grants/{botId}` with its own idempotency key and no `If-Match`:
//! grants have no version. The row is busy until the Gateway answers, and nothing on screen changes before it. A
//! write that saved reads the grants again. One that did not leaves the row usable with one line on why; when its
//! outcome is unknown (no answer, a timeout, a 5xx), it reads the grants again too. A 403 demotes: the list goes. A
//! write's answer from an older epoch changes nothing. Adding a bot waits for a current grants list
//! ([`MemoryGrants::can_add`](super::project_memory_grants::MemoryGrants::can_add)).

use gpui_kit::Context;
use nexus_client::project_memory::{SetGrantRequest, grant};
use serde_json::Value;

use super::project_create::new_key;
use super::project_memory_settings::memory_refusal;
use super::project_store::offline;
use super::projects_mode::ProjectsMode;
use nexus_desktop_services::gateway_call::Verb;

/// Why a grant write did not save, and whether it was a 403 (the person is no admin of the project any more).
pub fn grant_refusal(error: &nexus_client::Error) -> (String, bool) {
    if offline(error) {
        return ("Nexus Gateway didn't answer.".into(), false);
    }
    let line = match error {
        nexus_client::Error::Core(core) if core.status == 403 => return (memory_refusal(error), true),
        nexus_client::Error::Core(core) => match core.code.as_deref() {
            Some("bot_not_found") => "This bot is gone. It was deleted, or it belongs to another organization.",
            Some("project_not_found") => "This project is gone, or you can't see it any more.",
            Some("project_archived") => "This project is archived. Unarchive it to change bot access.",
            _ => "Try again.",
        },
        _ => "Try again.",
    };
    (line.into(), false)
}

impl ProjectsMode {
    /// Give bot `bot` access to project `id`'s notes: read, or read and write (`write`, which implies read). It adds
    /// the bot's grant, or changes the one it has.
    /// An add (a bot with no row) waits for a current grants list: a bot whose grant the rows don't show yet would lose
    /// it.
    pub fn set_grant(&mut self, id: &str, bot: &str, write: bool, cx: &mut Context<Self>) {
        let Some(grants) = self.page(id).map(|page| &page.grants) else {
            return;
        };
        let granted = grants
            .rows
            .as_deref()
            .is_some_and(|rows| rows.iter().any(|row| row.bot_id == bot));
        if !granted && !grants.can_add() {
            return;
        }
        let failed = if granted {
            "Access wasn't changed."
        } else {
            "The bot wasn't added."
        };
        let body = serde_json::to_value(SetGrantRequest { read: true, write }).ok();
        self.grant_write(id, bot, Verb::Put, body, failed, cx);
    }

    /// Take bot `bot`'s access to project `id`'s notes away. No confirmation: it is added back as easily.
    pub fn remove_grant(&mut self, id: &str, bot: &str, cx: &mut Context<Self>) {
        self.grant_write(id, bot, Verb::Delete, None, "Access wasn't removed.", cx);
    }

    /// Send one grant write for bot `bot`'s row, unless the row is busy or the person is not a project admin.
    fn grant_write(
        &mut self,
        id: &str,
        bot: &str,
        verb: Verb,
        body: Option<Value>,
        failed: &'static str,
        cx: &mut Context<Self>,
    ) {
        let page = self.page_mut(id);
        let admin = matches!(&page.memory.value, Some(Some(state)) if state.access.admin);
        if !admin || page.grants.busy(bot) {
            return;
        }
        let epoch = page.grants.epoch();
        page.grants.next_write += 1;
        let write = page.grants.next_write;
        let (project, bot_id) = (id.to_string(), bot.to_string());
        let path = grant(id, bot);
        let task = self.send(verb, path, body, new_key(), cx, move |this, answer, cx| {
            this.grant_written(&project, &bot_id, epoch, write, failed, answer, cx)
        });
        if let Some(task) = task {
            let grants = &mut self.page_mut(id).grants;
            grants.lines.remove(bot);
            grants.writes.insert(bot.to_string(), (write, task));
            cx.notify();
        }
    }

    /// Write number `write` on bot `bot`'s row of project `id` answered. It changes nothing unless its epoch is still
    /// the current one and the row's write is still this one.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn grant_written(
        &mut self,
        id: &str,
        bot: &str,
        epoch: u64,
        write: u64,
        failed: &'static str,
        answer: nexus_client::Result<Value>,
        cx: &mut Context<Self>,
    ) {
        let grants = &mut self.page_mut(id).grants;
        let own = grants.writes.get(bot).map(|(number, _)| *number) == Some(write);
        if !grants.current(epoch) || !own {
            return;
        }
        grants.writes.remove(bot);
        let error = match answer {
            Ok(_) => {
                grants.lines.remove(bot);
                self.load_grants(id, cx);
                return;
            }
            Err(error) => error,
        };
        let (line, demoted) = grant_refusal(&error);
        if demoted {
            self.demote_memory(id);
            // The list goes with the demotion: the section's own line says why.
            self.page_mut(id).memory_writes.line = Some(format!("{failed} {line}"));
            return;
        }
        grants.lines.insert(bot.to_string(), format!("{failed} {line}"));
        // No definite refusal (no answer, a timeout, a 5xx): the write may have landed. The list is read again to show
        // what the Gateway holds.
        if !definite_refusal(&error) {
            self.load_grants(id, cx);
        }
    }
}

/// Whether a write's failure says for sure that nothing changed: a 4xx answer. Anything else (no answer, a timeout, a
/// 5xx) leaves the outcome unknown.
pub fn definite_refusal(error: &nexus_client::Error) -> bool {
    matches!(error, nexus_client::Error::Core(core) if (400..500).contains(&core.status))
}
