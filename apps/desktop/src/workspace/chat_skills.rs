//! Gateway Chat's slash list: when the window reads it, and its keys. The menu is the composer crate's
//! (`nexus_desktop_composer::skills_menu`), as in the browser app. Code's reported agent skills stay in slash.rs.
use super::{View, Workspace};
use crate::palette::Palette;
use gpui_kit::*;
use nexus_client::skills::{self as model, Token};
use nexus_desktop_composer::skills_menu::{self, Complete, SkillsMenu};

#[derive(Default)]
pub(super) struct SkillsState {
    /// The Gateway, organization and sign-in the list was read for.
    scope: String,
    menu: SkillsMenu,
}

impl Workspace {
    fn chat_skill_token(&self, cx: &App) -> Option<Token> {
        if !matches!(self.view, View::Chat) || self.chat_turns.asking.is_some() {
            return None;
        }
        let input = self.composer.text.read(cx);
        if !input.selected_range().is_empty() {
            return None;
        }
        model::token(&input.value(), input.cursor())
    }

    pub(super) fn chat_skills_typed(&mut self, cx: &mut Context<Self>) {
        self.chat_skills.menu.typed();
        // The skills menu is the composer's: typing draws the composer, not the window.
        self.composer.edit(cx, |_, cx| cx.notify());
        // A `/` typed reads the list now: the Workspace was not notified, so its render does not.
        self.read_chat_skills(cx);
    }

    /// The composer's text changed without an edit (its caret moved, or it blinked): a caret on a token reads the list
    /// if no read has started. Cheap when there is nothing to read, as it runs at each blink.
    pub(super) fn chat_skills_caret(&mut self, cx: &mut Context<Self>) {
        if !self.chat_skills.menu.unread() || !matches!(self.view, View::Chat) {
            return;
        }
        self.read_chat_skills(cx);
    }

    /// Reads the skill list when the composer holds a `/` token, and forgets a list another scope read. Typing, the
    /// caret, the view, the account and the Gateway changing call it; drawing does not.
    pub(super) fn read_chat_skills(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        let Some(account) = self.org_scope.account(cx) else {
            return;
        };
        let scope = format!(
            "{}|{}|{}",
            self.gateway.url(),
            account.org,
            self.gateway.marker().unwrap_or_default()
        );
        if self.chat_skills.scope != scope {
            self.chat_skills = SkillsState {
                scope: scope.clone(),
                ..Default::default()
            };
        }
        if self.chat_skill_token(cx).is_none() || !self.chat_skills.menu.unread() {
            return;
        }
        self.chat_skills.menu.loading = true;
        let mut read = account_gateway.skill_query();
        if read.current()
            && let Some(value) = read.take_cached()
            && let Ok(rows) = model::catalog(&value)
        {
            self.chat_skills.menu.landed(Ok(rows));
        }
        let generation = read.generation.clone();
        cx.spawn(async move |this, cx| {
            let result = read.await.and_then(|value| model::catalog(&value));
            if generation
                .as_ref()
                .is_some_and(|(epoch, expected)| epoch.load(std::sync::atomic::Ordering::SeqCst) != *expected)
            {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                if this.chat_skills.scope != scope {
                    return;
                }
                this.chat_skills.menu.landed(result);
                cx.notify();
            });
        })
        .detach();
    }

    /// The caret's `/` while the composer has the focus: the word the menu is for.
    fn chat_skill_word(&self, cx: &App) -> Option<Token> {
        self.composer
            .state(cx)
            .focused
            .then(|| self.chat_skill_token(cx))
            .flatten()
    }

    pub(super) fn chat_skill_move(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let word = self.chat_skill_word(cx);
        let moved = self.chat_skills.menu.step(word, down);
        if moved {
            cx.notify();
        }
        moved
    }

    pub(super) fn chat_skill_dismiss(&mut self, cx: &mut Context<Self>) -> bool {
        let word = self.chat_skill_word(cx);
        let closed = self.chat_skills.menu.dismiss(word);
        if closed {
            cx.notify();
        }
        closed
    }

    pub(super) fn chat_skill_complete(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.chat_skills.menu.complete(self.chat_skill_word(cx)) {
            Complete::Closed => false,
            Complete::Waits => true,
            Complete::Pick(word, name) => {
                self.pick_chat_skill(&word, &name, window, cx);
                true
            }
        }
    }

    fn pick_chat_skill(&mut self, word: &Token, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        skills_menu::put(&self.composer.text, word, name, window, cx);
        self.composer.edit(cx, |composer, _| composer.empty = false);
        cx.notify();
    }

    /// The skills menu over the composer (`skills_menu::render`).
    pub(super) fn render_chat_skills(&self, p: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let team = |id: &str| {
            let account = self.org_scope.account(cx)?;
            let team = account.teams.iter().find(|team| team.id == id)?;
            Some(team.name.clone())
        };
        let shown = self.chat_skills.menu.shown(self.chat_skill_word(cx), team);
        skills_menu::render(
            shown,
            self.chat_skills.menu.scroll(),
            px(skills_menu::WIDTH),
            p,
            Self::pick_chat_skill,
            |this, cx| {
                this.chat_skills.menu.error = None;
                this.read_chat_skills(cx);
                cx.notify();
            },
            cx,
        )
    }
}

#[cfg(test)]
#[path = "chat_skills_trigger_tests.rs"]
mod trigger_tests;
