//! A chat's "/" menu: the person's skills and their organization's. A pick writes the skill's name in the message, and
//! Nexus reads the skill from there. A Code session's agent has commands of its own (`slash_menu.rs`).
//!
//! The host says where the caret's `/` is and reads the list: Desktop once per organization, the browser at each new
//! `/`. The rows, the keys' steps and the drawing are here, for both.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui_kit::component::input::TextareaState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client_core::skills::{self, Skill, Token};
use nexus_desktop_ui::glass::FloatingGround as _;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;

/// The menu's width, in a window with the room.
pub const WIDTH: f32 = 380.;

/// The skills, and where the person is in the menu.
#[derive(Default)]
pub struct SkillsMenu {
    /// None: not read yet, or the read failed.
    pub rows: Option<Vec<Skill>>,
    pub loading: bool,
    /// Why the list did not come. The menu then offers no name: one could mean another skill.
    pub error: Option<String>,
    active: usize,
    /// The `/` word the active row is for: another starts again at the top.
    key: String,
    /// The `/` word whose menu Esc closed.
    dismissed: Option<String>,
    scroll: ScrollHandle,
}

/// What Enter or Tab does while a `/` menu is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Complete {
    /// No menu, or no row in it: the key keeps its meaning.
    Closed,
    /// The list is on its way or did not come. The key does nothing, so half a name does not go out.
    Waits,
    /// Write this skill's name in place of the word ([`put`]).
    Pick(Token, String),
}

fn key(token: &Token) -> String {
    format!("{}:{}", token.start, token.query)
}

impl SkillsMenu {
    /// The text changed: the menu opens again, at its first row.
    pub fn typed(&mut self) {
        self.dismissed = None;
        self.active = 0;
        self.key.clear();
    }

    /// Whether the list still has to be read: no answer, no failure, and no read under way.
    pub fn unread(&self) -> bool {
        self.rows.is_none() && !self.loading && self.error.is_none()
    }

    /// A read ended.
    pub fn landed(&mut self, read: Result<Vec<Skill>, String>) {
        self.loading = false;
        match read {
            Ok(rows) => {
                self.rows = Some(rows);
                self.error = None;
            }
            Err(error) => {
                // A library failure must never offer ambiguous saved skill names.
                self.rows = None;
                self.error = Some(error);
            }
        }
    }

    /// The first list is on its way. A list read again shows the last one meanwhile.
    fn waits(&self) -> bool {
        self.loading && self.rows.is_none()
    }

    fn all(&self) -> &[Skill] {
        self.rows.as_deref().unwrap_or_default()
    }

    /// The skills `token` finds, without the names more than one skill has. None: Esc closed its menu.
    fn found(&self, token: &Token) -> Option<Vec<&Skill>> {
        if self.dismissed.as_ref() == Some(&key(token)) {
            return None;
        }
        let mut found = skills::matches(self.all(), &token.query);
        found.retain(|skill| !skill.duplicate_name);
        Some(found)
    }

    fn active_for(&self, token: &Token, count: usize) -> usize {
        if self.key == key(token) {
            self.active.min(count.saturating_sub(1))
        } else {
            0
        }
    }

    /// Up or Down: the next row, wrapping. False: there is no row, and the key keeps its meaning.
    pub fn step(&mut self, token: Option<Token>, down: bool) -> bool {
        let Some(token) = token else { return false };
        let count = self.found(&token).map_or(0, |found| found.len());
        if count == 0 {
            return false;
        }
        let active = self.active_for(&token, count);
        self.active = if down { active + 1 } else { active + count - 1 } % count;
        self.key = key(&token);
        self.scroll.scroll_to_item(self.active);
        true
    }

    /// Esc: the menu stays closed until the text changes. False: no menu shows, and the key keeps its meaning.
    pub fn dismiss(&mut self, token: Option<Token>) -> bool {
        let Some(token) = token.filter(|token| self.shown(Some(token.clone()), |_| None).is_some()) else {
            return false;
        };
        self.dismissed = Some(key(&token));
        true
    }

    /// What Enter or Tab does now.
    pub fn complete(&self, token: Option<Token>) -> Complete {
        let Some((token, found)) = token.and_then(|token| Some((token.clone(), self.found(&token)?))) else {
            return Complete::Closed;
        };
        match found.get(self.active_for(&token, found.len())) {
            Some(skill) => Complete::Pick(token, skill.name.clone()),
            None if self.waits() || self.error.is_some() => Complete::Waits,
            None => Complete::Closed,
        }
    }

    /// What the menu shows for the caret's `/` word, or None while it is closed. A word that finds nothing has no menu:
    /// it is only text. `team` names a team by its id.
    pub fn shown(&self, token: Option<Token>, team: impl Fn(&str) -> Option<String>) -> Option<Shown> {
        let token = token?;
        let found = self.found(&token)?;
        let blocked: BTreeSet<String> = skills::matches(self.all(), &token.query)
            .into_iter()
            .filter(|skill| skill.duplicate_name)
            .map(|skill| skill.name.clone())
            .collect();
        let nothing = found.is_empty() && blocked.is_empty();
        if nothing && !self.waits() && self.error.is_none() && !self.all().is_empty() {
            return None;
        }
        let whose = |skill: &Skill| match skill.scope.as_deref() {
            Some("org") => "organization".to_string(),
            Some("team") => skill
                .team_id
                .as_deref()
                .and_then(&team)
                .unwrap_or_else(|| "team".into()),
            _ => "your skills".into(),
        };
        let rows = found
            .iter()
            .map(|skill| (skill.name.clone(), whose(skill), skill.description.clone()))
            .collect();
        Some(Shown {
            active: self.active_for(&token, found.len()),
            rows,
            token,
            loading: self.waits(),
            error: self.error.clone(),
            none: self.all().is_empty(),
            blocked: blocked.into_iter().collect(),
        })
    }

    pub fn scroll(&self) -> &ScrollHandle {
        &self.scroll
    }
}

/// What the menu shows: kept while it leaves.
#[derive(Clone)]
pub struct Shown {
    token: Token,
    loading: bool,
    error: Option<String>,
    /// No skills at all.
    none: bool,
    /// Each match's name, whose it is, and its description.
    rows: Vec<(String, String, String)>,
    /// Names more than one skill has.
    blocked: Vec<String>,
    active: usize,
}

/// Write the skill `name` in place of `token`, with the caret after it.
pub fn put<T: 'static>(
    text: &Entity<TextareaState>,
    token: &Token,
    name: &str,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    let value = text.read(cx).value().to_string();
    let (value, caret) = skills::choose(&value, token, name);
    text.update(cx, |input, cx| {
        input.set_value(value, window, cx);
        input.set_selected_range(caret..caret, cx);
        input.focus(window, cx);
    });
}

/// The menu over the composer, `width` wide. It rises from the composer and leaves the same way, with the rows it
/// showed last (`motion::presence_of`). `pick` takes a pressed row's word and name; `again` reads the list once more.
pub fn render<T: 'static>(
    shown: Option<Shown>,
    scroll: &ScrollHandle,
    width: Pixels,
    p: Palette,
    pick: impl Fn(&mut T, &Token, &str, &mut Window, &mut Context<T>) + 'static,
    again: impl Fn(&mut T, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) -> Option<AnyElement> {
    let (phase, shown) = motion::presence_of("chat-skills-menu", shown, cx)?;
    let pick = Rc::new(pick);
    let mut menu = v_flex()
        .id("chat-skills-menu")
        .debug_selector(|| "skills-menu".into())
        .w(width)
        .max_h(px(320.))
        .overflow_y_scroll()
        .track_scroll(scroll)
        .p_2()
        .gap_1()
        .rounded_md()
        .floating_scroll_ground(6., p.menu, &p)
        .shadow_sm()
        .text_size(px(13.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    if shown.loading {
        menu = menu.child("Reading skills…");
    }
    if let Some(error) = &shown.error {
        menu = menu
            .child(
                div()
                    .text_color(p.destructive)
                    .child(format!("Skills did not load: {error}")),
            )
            .child(
                div()
                    .id("retry-chat-skills")
                    .cursor_pointer()
                    .child("Try again")
                    .on_click(cx.listener(move |this, _, _, cx| again(this, cx))),
            );
    } else if shown.none && !shown.loading {
        menu = menu.child("No skills yet. Add skills in Nexus UI.");
    }
    for (ix, (name, whose, description)) in shown.rows.into_iter().enumerate() {
        let (at, pick) = (shown.token.clone(), pick.clone());
        menu = menu.child(
            v_flex()
                .id(SharedString::from(format!("chat-skill-{name}")))
                .debug_selector(move || format!("skill-{ix}"))
                .p_2()
                .gap_1()
                .rounded_md()
                .cursor_pointer()
                .when(ix == shown.active, |s| s.bg(p.menu_hover))
                .hover(|s| s.bg(p.menu_hover))
                .child(
                    h_flex()
                        .gap_2()
                        .child(format!("/{name}"))
                        .child(div().text_color(p.faint).child(whose)),
                )
                .child(div().text_color(p.muted).child(description))
                .on_click(cx.listener(move |this, _, window, cx| pick(this, &at, &name, window, cx))),
        );
    }
    for name in shown.blocked {
        menu = menu.child(div().text_color(p.muted).child(format!(
            "/{name} is unavailable: more than one skill has this name. Rename yours or ask an approver to withdraw a duplicate."
        )));
    }
    Some(
        div()
            .absolute()
            .bottom_full()
            .left_0()
            .mb(px(8.))
            .child(phase.menu("chat-skills-menu", 4., menu))
            .into_any_element(),
    )
}

#[cfg(test)]
#[path = "skills_menu_tests.rs"]
mod tests;
