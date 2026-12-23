//! The composer's `/` in a chat: a menu of the person's skills and their organization's. A pick writes the skill's name
//! in the message, and Nexus reads the skill from there. The rules are Desktop's (`nexus_client_core::skills`).

use std::collections::BTreeSet;

use gpui_kit::component::input::{Enter, Escape, MoveDown, MoveUp};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Anchor, AnyElement, App, Context, Div, Focusable as _, ScrollHandle, SharedString, Window, div, px};
use nexus_client_core::skills::{self, Skill, Token};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{menu_box, menu_item_hover, menu_layer};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{buttons, motion};

use crate::app::NexusWeb;
use crate::composer::{NextControl, Stop, end_of};

/// The menu's width, in a window with the room.
const WIDTH: f32 = 380.;
/// The most room at each side of the menu.
const MARGIN: f32 = 12.;

/// The skills, and where the person is in the menu.
#[derive(Default)]
pub struct Skills {
    /// None: not read yet.
    rows: Option<Vec<Skill>>,
    reading: bool,
    /// Why the list did not come. The menu then offers no name: one could mean another skill.
    error: Option<SharedString>,
    /// The `/` whose menu is open.
    token: Option<Token>,
    /// The row that Enter picks.
    cursor: usize,
    /// Escape closed the menu, until the person types on.
    closed: bool,
    scroll: ScrollHandle,
}

impl Skills {
    /// The skills that `token` finds, without the names that more than one skill has.
    fn found(&self, token: &Token) -> Vec<&Skill> {
        let all = self.rows.as_deref().unwrap_or_default();
        let mut found = skills::matches(all, &token.query);
        found.retain(|skill| !skill.duplicate_name);
        found
    }

    /// The names that `token` finds and more than one skill has.
    fn unclear(&self, token: &Token) -> BTreeSet<&str> {
        let all = self.rows.as_deref().unwrap_or_default();
        let found = skills::matches(all, &token.query).into_iter();
        found
            .filter(|skill| skill.duplicate_name)
            .map(|skill| skill.name.as_str())
            .collect()
    }

    /// The `/` of the menu that shows. A word that finds nothing has no menu: it is only text.
    fn shown(&self) -> Option<&Token> {
        let token = self.token.as_ref().filter(|_| !self.closed)?;
        let nothing = self.rows.as_ref().is_some_and(|rows| !rows.is_empty())
            && self.error.is_none()
            && self.found(token).is_empty()
            && self.unclear(token).is_empty();
        (!nothing).then_some(token)
    }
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
        self.skills.cursor = 0;
        self.skills.closed = false;
        self.skills.scroll.scroll_to_item(0);
        if opens {
            self.skills.error = None;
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
        let Some(session) = self.session().filter(|_| !self.skills.reading) else {
            return;
        };
        let _token = session.token.clone();
        self.skills.reading = true;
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
        self.skills.reading = false;
        match read {
            Ok(rows) => {
                self.skills.rows = Some(rows);
                self.skills.error = None;
            }
            Err(failure) => {
                self.skills.rows = None;
                self.skills.error = Some(crate::notice::explain(&failure, crate::app::online()).into());
            }
        }
        cx.notify();
    }

    fn step_skill(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.skills.shown().map_or(0, |token| self.skills.found(token).len());
        if count > 0 {
            let at = self.skills.cursor.min(count - 1) as isize + by;
            self.skills.cursor = at.rem_euclid(count as isize) as usize;
            self.skills.scroll.scroll_to_item(self.skills.cursor);
            cx.notify();
        }
    }

    /// Writes the skill under the cursor in the message. False: there is none to pick.
    fn pick_skill(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(token) = self.skills.shown().cloned() else {
            return false;
        };
        let found = self.skills.found(&token);
        let at = at.unwrap_or(self.skills.cursor).min(found.len().saturating_sub(1));
        let Some(name) = found.get(at).map(|skill| skill.name.clone()) else {
            return false;
        };
        let text = self.composer.read(cx).value().to_string();
        let (text, caret) = skills::choose(&text, &token, &name);
        let caret = end_of(&text[..caret]);
        self.composer.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.set_cursor_position(caret, window, cx);
            input.focus(window, cx);
        });
        self.follow_skills(cx);
        self.keep_drafts(cx);
        true
    }

    /// The menu's keys, before the text takes them: the arrows, Enter or Tab to pick, Escape to close.
    pub(crate) fn takes_skill_keys(&self, composer: Div, window: &Window, cx: &mut Context<Self>) -> Div {
        let focused = self.composer.focus_handle(cx).is_focused(window);
        let Some(token) = self.skills.shown().filter(|_| focused) else {
            return composer;
        };
        let picks = !self.skills.found(token).is_empty();
        // While the list is on its way, Enter does not send half a name.
        let waits = self.skills.reading && self.skills.rows.is_none();
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.skills.closed = true;
            cx.stop_propagation();
            cx.notify();
        };
        composer
            .capture_action(cx.listener(move |this, _: &Stop, _, cx| close(this, cx)))
            .capture_action(cx.listener(move |this, _: &Escape, _, cx| close(this, cx)))
            .capture_action(cx.listener(move |this, enter: &Enter, window, cx| {
                if !enter.shift && (waits || this.pick_skill(None, window, cx)) {
                    cx.stop_propagation();
                }
            }))
            .when(picks, |composer| {
                composer
                    .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                        this.step_skill(-1, cx);
                        cx.stop_propagation();
                    }))
                    .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                        this.step_skill(1, cx);
                        cx.stop_propagation();
                    }))
                    .capture_action(cx.listener(|this, _: &NextControl, window, cx| {
                        this.pick_skill(None, window, cx);
                        cx.stop_propagation();
                    }))
            })
    }

    /// Whose skill it is, as the menu says it.
    fn whose(&self, skill: &Skill) -> SharedString {
        match skill.scope.as_deref() {
            Some("org") => "organization".into(),
            Some("team") => {
                let teams = self.session().and_then(|session| session.account.as_ref());
                let mut teams = teams.into_iter().flat_map(|account| &account.teams);
                teams
                    .find(|team| Some(&team.id) == skill.team_id.as_ref() && !team.name.is_empty())
                    .map_or("team".into(), |team| team.name.clone().into())
            }
            _ => "your skills".into(),
        }
    }

    /// The menu over the composer, while the caret is in a `/`.
    pub(crate) fn render_skills(
        &self,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let token = self
            .skills
            .shown()
            .filter(|_| self.composer.focus_handle(cx).is_focused(window))?;
        let found = self.skills.found(token);
        let cursor = self.skills.cursor.min(found.len().saturating_sub(1));
        let says = |text: SharedString| {
            div()
                .px(px(10.))
                .py(px(6.))
                .text_size(px(12.5))
                .text_color(palette.muted)
                .child(text)
        };
        let rows = found.iter().enumerate().map(|(at, skill)| {
            v_flex()
                .id(("skill", at))
                .debug_selector(move || format!("skill-{at}"))
                .w_full()
                .px(px(10.))
                .py(px(6.))
                .gap(px(2.))
                .rounded(px(8.))
                .cursor_pointer()
                .when(at == cursor, |row| row.bg(palette.menu_hover))
                .hover(|style| menu_item_hover(style, palette))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .child(div().truncate().child(format!("/{}", skill.name)))
                        .child(
                            div()
                                .flex_none()
                                .text_size(px(11.5))
                                .text_color(palette.faint)
                                .child(self.whose(skill)),
                        ),
                )
                .when(!skill.description.is_empty(), |row| {
                    row.child(
                        div()
                            .text_size(px(12.))
                            .text_color(palette.muted)
                            .line_clamp(2)
                            .child(skill.description.clone()),
                    )
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.pick_skill(Some(at), window, cx);
                }))
        });
        let list = v_flex()
            .id("skills")
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&self.skills.scroll)
            .gap(px(1.))
            .children(rows);
        let unclear = self.skills.unclear(token).into_iter().map(|name| {
            let why = "more than one skill has this name. Rename yours, or ask an approver to withdraw one.";
            says(format!("/{name} is unavailable: {why}").into())
        });
        let none = self.skills.rows.as_ref().is_some_and(Vec::is_empty);
        let width = WIDTH.min(f32::from(window.viewport_size().width) - 2. * MARGIN);
        let menu =
            menu_box("skills-menu", width, palette)
                .debug_selector(|| "skills-menu".into())
                // A press in the menu keeps the caret in the message.
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, window, _| window.prevent_default())
                .when(!found.is_empty(), |menu| menu.child(list))
                .children(unclear)
                .when(self.skills.reading && self.skills.rows.is_none(), |menu| {
                    menu.child(says("Reading skills…".into()))
                })
                .when(none, |menu| menu.child(says("No skills yet.".into())))
                .children(self.skills.error.clone().map(|error| {
                    h_flex().child(says(error)).child(
                        buttons::button("skills-again", tr("Try again"), palette).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.skills.error = None;
                                this.read_skills(cx);
                            },
                        )),
                    )
                }));
        let menu = motion::arrive(div().child(menu), "skills-menu", 4.).into_any_element();
        Some(menu_layer(menu, Anchor::BottomLeft).into_any_element())
    }
}
