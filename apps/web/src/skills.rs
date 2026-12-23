//! The composer's `/` in a chat, in the browser: when the page reads the person's skills, and the menu's keys. The menu
//! is Desktop's (`nexus_desktop_composer::skills_menu`).

use gpui_kit::component::input::{Enter, Escape, MoveDown, MoveUp};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, Focusable as _, Window, px};
use nexus_client_core::skills::{self, Skill, Token};
use nexus_desktop_composer::skills_menu::{self, Complete, SkillsMenu};
use nexus_desktop_ui::palette::Palette;

use crate::app::NexusWeb;
use crate::composer::{NextControl, Stop};

/// The most room at each side of the menu.
const MARGIN: f32 = 12.;

#[derive(Default)]
pub struct Skills {
    menu: SkillsMenu,
    /// The `/` that the caret was in at the last change.
    token: Option<Token>,
}

impl NexusWeb {
    /// The text or its caret changed: the menu follows the `/` that the caret is in. A new `/` reads the list again, for
    /// a skill that is new since.
    pub(crate) fn follow_skills(&mut self, cx: &mut Context<Self>) {
        let token = self.skill_token(cx);
        if token == self.skills.token {
            return;
        }
        let opens = self.skills.token.is_none();
        self.skills.token = token;
        self.skills.menu.typed();
        if opens {
            self.skills.menu.error = None;
            self.read_skills(cx);
        }
        cx.notify();
    }

    /// The `/` that the caret is in. A Code session's agent has commands of its own, which the server does not list yet.
    fn skill_token(&self, cx: &App) -> Option<Token> {
        if self.open().code || self.start_project(cx).is_some() || self.is_preview() || self.open().missing {
            return None;
        }
        let input = self.composer.read(cx);
        if !input.selected_range().is_empty() {
            return None;
        }
        skills::token(&input.value(), input.cursor())
    }

    fn read_skills(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session().filter(|_| !self.skills.menu.loading) else {
            return;
        };
        let _token = session.token.clone();
        self.skills.menu.loading = true;
        cx.notify();
        #[cfg(target_family = "wasm")]
        cx.spawn(async move |this, cx| {
            let read = crate::gateway::skills(&_token).await;
            this.update(cx, |this, cx| this.set_skills(read, cx)).ok();
        })
        .detach();
    }

    #[cfg_attr(not(any(test, target_family = "wasm")), allow(dead_code))]
    pub(crate) fn set_skills(&mut self, read: Result<Vec<Skill>, crate::gateway::Failure>, cx: &mut Context<Self>) {
        let read = read.map_err(|failure| crate::notice::explain(&failure, crate::app::online()));
        self.skills.menu.landed(read);
        cx.notify();
    }

    fn pick_skill(&mut self, token: &Token, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        skills_menu::put(&self.composer, token, name, window, cx);
        self.follow_skills(cx);
        self.keep_drafts(cx);
    }

    /// The menu's keys, before the text takes them: the arrows, Enter or Tab to pick, Escape to close.
    pub(crate) fn takes_skill_keys(composer: Div, cx: &mut Context<Self>) -> Div {
        fn took(took: bool, cx: &mut Context<NexusWeb>) {
            if took {
                cx.stop_propagation();
                cx.notify();
            }
        }
        fn close(this: &mut NexusWeb, cx: &mut Context<NexusWeb>) {
            let closed = this.skills.menu.dismiss(this.skills.token.clone());
            took(closed, cx);
        }
        fn step(this: &mut NexusWeb, down: bool, cx: &mut Context<NexusWeb>) {
            let moved = this.skills.menu.step(this.skills.token.clone(), down);
            took(moved, cx);
        }
        fn complete(this: &mut NexusWeb, window: &mut Window, cx: &mut Context<NexusWeb>) {
            let does = this.skills.menu.complete(this.skills.token.clone());
            if let Complete::Pick(token, name) = &does {
                this.pick_skill(token, name, window, cx);
            }
            took(does != Complete::Closed, cx);
        }
        composer
            .capture_action(cx.listener(|this, _: &Stop, _, cx| close(this, cx)))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| close(this, cx)))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| step(this, false, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| step(this, true, cx)))
            .capture_action(cx.listener(|this, _: &NextControl, window, cx| complete(this, window, cx)))
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                if !enter.shift {
                    complete(this, window, cx);
                }
            }))
    }

    /// The menu over the composer, while the caret is in a `/`.
    pub(crate) fn render_skills(
        &self,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let focused = self.composer.focus_handle(cx).is_focused(window);
        let team = |id: &str| {
            let account = self.session()?.account.as_ref()?;
            let team = account.teams.iter().find(|team| team.id == id)?;
            Some(team.name.clone()).filter(|name| !name.is_empty())
        };
        let token = self.skills.token.clone().filter(|_| focused);
        let room = f32::from(window.viewport_size().width) - 2. * MARGIN;
        skills_menu::render(
            self.skills.menu.shown(token, team),
            self.skills.menu.scroll(),
            px(skills_menu::WIDTH.min(room)),
            palette,
            Self::pick_skill,
            |this, cx| {
                this.skills.menu.error = None;
                this.read_skills(cx);
            },
            cx,
        )
    }
}
