//! The Assistant's composer pieces (brand v5): the Auto chip with its model picker, the `@` context
//! menu, the `/` skills menu and the chips they leave in the box, as Nexus UI's `agent-composer.tsx` draws them. The
//! reads, the menus' rules and the words are `nexus_assistant::agent_composer`'s. A page takes them with [`Composes`].
//!
//! Menus open upward from the composer and take ↑ ↓ Enter Tab and Esc, read before the text field's own keys
//! (the page's keystroke hook). Enter still sends when no menu is open. Each read is quiet: while the agent API
//! has no route for it, or on any failure, the chip is not drawn and `@` lists nothing. The chat still sends.

use gpui_kit::component::input::TextareaState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_assistant::agent_composer::{self as words, ContextItem, MAX_CONTEXT, ModelView, Read, Skill, Trigger, Wire};
use nexus_assistant::gather::Reply;
use nexus_assistant::pane::Call;
use nexus_desktop_ui::glass::FloatingGround;
use nexus_desktop_ui::palette::Palette;

use crate::thread::quiet_ink;

/// One row of an open menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub hint: Option<String>,
    pub group: Option<&'static str>,
    pub pick: Pick,
}

/// What a row picks.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Skill(Skill),
    Context(ContextItem),
}

/// The open `@` or `/` menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    pub trigger: Trigger,
    pub rows: Vec<Row>,
    pub active: usize,
}

/// The rows the trigger's menu shows. `@` leaves out what is picked already and shows each kind under its heading.
pub fn rows(trigger: &Trigger, items: &[ContextItem], picks: &[ContextItem]) -> Vec<Row> {
    if trigger.skill {
        return words::filter_skills(&trigger.query)
            .into_iter()
            .map(|skill| Row {
                label: format!("/{}", skill.id),
                hint: Some(skill.hint.into()),
                group: None,
                pick: Pick::Skill(skill),
            })
            .collect();
    }
    let open: Vec<ContextItem> = items.iter().filter(|item| !picks.contains(item)).cloned().collect();
    words::filter_context(&open, &trigger.query)
        .into_iter()
        .map(|item| Row {
            label: item.label.clone(),
            hint: item.detail.clone(),
            group: Some(item.kind.group()),
            pick: Pick::Context(item),
        })
        .collect()
}

/// What the box holds beside its words, and the reads behind the menus.
#[derive(Default)]
pub struct ComposerBox {
    /// The saved model and the models to pick from; None while unread, off or failed (no chip).
    pub model: Option<ModelView>,
    pub model_open: bool,
    saving: bool,
    /// What `@` may pick, read each time `@` opens.
    pub items: Vec<ContextItem>,
    pub picks: Vec<ContextItem>,
    pub skill: Option<Skill>,
    pub menu: Option<Menu>,
    /// The trigger the person closed with Esc, by where its sign is.
    dismissed: Option<usize>,
    _model: Option<Task<()>>,
    _context: Option<Task<()>>,
    _save: Option<Task<()>>,
}

impl ComposerBox {
    /// The send's wire from the box's text, with the line the thread shows; None when there is nothing to send.
    pub fn wire(&self, text: &str) -> Option<(String, Wire)> {
        let wire = words::wire_of(text, &self.picks, self.skill)?;
        Some((words::display_of(text, &self.picks, self.skill), wire))
    }

    /// After a send: the chips go with the words.
    pub fn clear(&mut self) {
        self.picks.clear();
        self.skill = None;
        self.menu = None;
        self.dismissed = None;
    }

    pub fn has_chips(&self) -> bool {
        self.skill.is_some() || !self.picks.is_empty()
    }
}

/// A page with the Assistant's composer: it holds the box and the field, and makes the calls.
pub trait Composes: Sized + 'static {
    fn boxed(&self) -> &ComposerBox;
    fn boxed_mut(&mut self) -> &mut ComposerBox;
    fn field(&self) -> &Entity<TextareaState>;
    /// The organization, for the line that says no model is allowed.
    fn org_name(&self) -> SharedString;

    /// Makes `call` and gives its whole answer to `apply`, then draws again. Dropping the task stops the call.
    fn answer_of(
        &self,
        call: Call,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, Reply, &mut Window, &mut Context<Self>) + 'static,
    ) -> Task<()>;

    /// Whether the page's own menu beside the model's is open. One menu at a time.
    fn other_menu_open(&self) -> bool {
        false
    }

    fn close_other_menu(&mut self) {}

    /// The box's words.
    fn typed(&self, cx: &App) -> String {
        self.field().read(cx).value().to_string()
    }

    /// Reads the saved model once the page opens: its chip shows Auto or the saved model.
    fn load_model(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.boxed_mut()._model = Some(self.answer_of(Call::Model, window, cx, |page, reply, _, _| {
            if let Read::Ok(view) = words::model_read(reply.status, reply.body.as_ref()) {
                page.boxed_mut().model = Some(view);
            }
        }));
    }

    /// Saves a model from the picker; the chip shows it once saved.
    fn choose_model(&mut self, model: &str, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.boxed().model.as_ref().is_some_and(|view| view.model == model);
        // With no model allowed, nothing can be picked.
        let none = self.boxed().model.as_ref().is_some_and(words::no_model_allowed);
        if same || none || self.boxed().saving {
            self.boxed_mut().model_open = false;
            return cx.notify();
        }
        let Some(save) = Call::save_model(model) else {
            return;
        };
        self.boxed_mut().saving = true;
        self.boxed_mut()._save = Some(self.answer_of(save, window, cx, |page, reply, _, _| {
            page.boxed_mut().saving = false;
            if let Read::Ok(view) = words::model_read(reply.status, reply.body.as_ref()) {
                page.boxed_mut().model = Some(view);
                page.boxed_mut().model_open = false;
            }
        }));
        cx.notify();
    }

    /// The text changed: open, filter or close the menu the caret is in. `@` reads what it may pick each time it opens.
    fn composer_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (text, caret) = {
            let state = self.field().read(cx);
            (state.value().to_string(), state.cursor())
        };
        let found = words::trigger(&text, caret).filter(|found| {
            if found.skill {
                self.boxed().skill.is_none()
            } else {
                self.boxed().picks.len() < MAX_CONTEXT
            }
        });
        // Closed with Esc, and the sign gone: the next one opens its menu again.
        if found.is_none() {
            self.boxed_mut().dismissed = None;
        }
        let found = found.filter(|found| Some(found.start) != self.boxed().dismissed);
        let opened = found
            .as_ref()
            .is_some_and(|found| !found.skill && self.boxed().menu.as_ref().is_none_or(|menu| menu.trigger.skill));
        self.boxed_mut().menu = found.map(|trigger| {
            let rows = rows(&trigger, &self.boxed().items, &self.boxed().picks);
            let active = self
                .boxed()
                .menu
                .as_ref()
                .filter(|menu| menu.trigger.query == trigger.query && menu.trigger.skill == trigger.skill)
                .map_or(0, |menu| menu.active.min(rows.len().saturating_sub(1)));
            Menu { trigger, rows, active }
        });
        if opened {
            self.boxed_mut()._context = Some(self.answer_of(Call::Context, window, cx, |page, reply, window, cx| {
                page.boxed_mut().items = match words::context_read(reply.status, reply.body.as_ref()) {
                    Read::Ok(view) => view.items,
                    _ => Vec::new(),
                };
                page.composer_changed(window, cx);
            }));
        }
        cx.notify();
    }

    /// A menu is open and has rows.
    fn menu_open(&self) -> bool {
        self.boxed().menu.as_ref().is_some_and(|menu| !menu.rows.is_empty())
    }

    /// Whether a key belongs to the composer's menus or chips now: ↑ ↓ Enter Tab and Esc in an open menu, Esc in the
    /// model picker, and Backspace in an empty box with a chip.
    fn composer_wants(&self, key: &str, empty: bool) -> bool {
        match key {
            "up" | "down" | "enter" | "tab" => self.menu_open(),
            "escape" => self.boxed().menu.is_some() || self.boxed().model_open || self.other_menu_open(),
            "backspace" => empty && self.boxed().has_chips() && self.boxed().menu.is_none(),
            _ => false,
        }
    }

    /// Acts on a key `composer_wants` accepted.
    fn composer_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            "up" | "down" => {
                if let Some(menu) = &mut self.boxed_mut().menu {
                    menu.active = words::move_active(menu.active, menu.rows.len(), key == "down");
                }
            }
            "enter" | "tab" => {
                let active = self.boxed().menu.as_ref().map_or(0, |menu| menu.active);
                self.pick_row(active, window, cx);
            }
            "escape" => {
                if self.boxed().model_open {
                    self.boxed_mut().model_open = false;
                } else if self.other_menu_open() {
                    self.close_other_menu();
                } else if let Some(menu) = self.boxed_mut().menu.take() {
                    self.boxed_mut().dismissed = Some(menu.trigger.start);
                }
            }
            "backspace" => {
                let last = self.boxed_mut().picks.pop();
                if last.is_none() {
                    self.boxed_mut().skill = None;
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Picks a row: its sign and typed word leave the text, and a chip takes their place.
    fn pick_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.boxed_mut().menu.take() else {
            return;
        };
        let Some(row) = menu.rows.get(index) else {
            return;
        };
        let (text, caret) = {
            let state = self.field().read(cx);
            (state.value().to_string(), state.cursor())
        };
        let (next, at) = words::without_trigger(&text, &menu.trigger, caret);
        match &row.pick {
            Pick::Skill(skill) => self.boxed_mut().skill = Some(*skill),
            Pick::Context(item) if self.boxed().picks.len() < MAX_CONTEXT => self.boxed_mut().picks.push(item.clone()),
            Pick::Context(_) => {}
        }
        self.boxed_mut().dismissed = None;
        self.put_text(&next, at, window, cx);
        cx.notify();
    }

    /// Sets the field's text with the caret at byte `at`: `set_value` alone leaves a multi-line field's caret at 0.
    fn put_text(&mut self, text: &str, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let prefix = &text[..at.min(text.len())];
        let position = gpui_kit::component::input::Position {
            line: prefix.bytes().filter(|byte| *byte == b'\n').count() as u32,
            character: prefix.rsplit('\n').next().unwrap_or("").encode_utf16().count() as u32,
        };
        self.field().update(cx, |state, cx| {
            state.set_value(text.to_string(), window, cx);
            state.set_cursor_position(position, window, cx);
            state.focus(window, cx);
        });
    }

    /// The open menu, above the composer: a listbox, the active row marked.
    fn composer_menu(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.boxed().menu.as_ref().filter(|menu| !menu.rows.is_empty())?;
        let mut list = v_flex()
            .id("agent-composer-menu")
            .gap(px(1.))
            .max_h(px(280.))
            .overflow_y_scroll();
        let mut group = None;
        for (index, row) in menu.rows.iter().enumerate() {
            if row.group.is_some() && row.group != group {
                list = list.child(
                    div()
                        .px(px(8.))
                        .pt(px(6.))
                        .pb(px(2.))
                        .text_size(px(11.))
                        .text_color(quiet_ink(palette))
                        .child(row.group.unwrap_or_default()),
                );
            }
            group = row.group;
            list = list.child(menu_row(index, row, index == menu.active, palette, cx));
        }
        Some(
            popover("agent-menu-pop", list, palette)
                .left_0()
                .right_0()
                .into_any_element(),
        )
    }

    /// The skill and picks as chips above the field, each with a remove button.
    fn composer_chips(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        if !self.boxed().has_chips() {
            return None;
        }
        let mut chips = h_flex().flex_wrap().gap(px(6.));
        if let Some(skill) = self.boxed().skill {
            chips = chips.child(chip(
                "agent-chip-skill".into(),
                format!("/{}", skill.id),
                palette,
                cx.listener(|this, _, _, cx| {
                    this.boxed_mut().skill = None;
                    cx.notify();
                }),
            ));
        }
        for (index, pick) in self.boxed().picks.iter().enumerate() {
            chips = chips.child(chip(
                ElementId::NamedInteger("agent-chip".into(), index as u64),
                format!("@{}", pick.label),
                palette,
                cx.listener(move |this, _, _, cx| {
                    if index < this.boxed().picks.len() {
                        this.boxed_mut().picks.remove(index);
                    }
                    cx.notify();
                }),
            ));
        }
        Some(chips)
    }

    /// The Auto chip and its picker; None while the model is unread, off or failed.
    fn model_chip(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.boxed().model.as_ref()?;
        let open = self.boxed().model_open;
        let chip = h_flex()
            .id("agent-model")
            .h(px(26.))
            .pl(px(10.))
            .pr(px(6.))
            .gap(px(4.))
            .rounded_full()
            .border_1()
            .border_color(palette.border)
            .text_size(px(12.5))
            .text_color(if open { palette.strong } else { palette.muted })
            .cursor_pointer()
            .when(open, |chip| chip.bg(palette.hover))
            .hover(|style| style.bg(palette.hover))
            .on_click(cx.listener(|this, _, _, cx| {
                let open = !this.boxed().model_open;
                this.boxed_mut().model_open = open;
                if open {
                    this.close_other_menu();
                }
                cx.notify();
            }))
            .child(words::chip_label(&view.model, &view.models))
            .child(
                gpui_kit::component::Icon::new(gpui_kit::assets::IconName::ChevronDown)
                    .size(px(12.))
                    .text_color(palette.muted),
            );
        let mut picker = v_flex()
            .id("agent-model-menu")
            .w(px(320.))
            .max_h(px(320.))
            .overflow_y_scroll();
        if let Some(note) = no_model_note(view, &self.org_name()) {
            picker = picker
                .child(
                    div()
                        .px(px(8.))
                        .pt(px(7.))
                        .text_size(px(13.))
                        .text_color(palette.foreground)
                        .child(note),
                )
                .child(
                    div()
                        .px(px(8.))
                        .pb(px(7.))
                        .text_size(px(12.))
                        .text_color(quiet_ink(palette))
                        .child(words::ASK_ADMIN),
                );
        } else {
            for (index, (id, label, hint)) in words::MODEL_PICKS.iter().enumerate() {
                picker = picker.child(model_row(
                    index,
                    id,
                    label,
                    Some(hint),
                    "nexus",
                    &view.model,
                    palette,
                    cx,
                ));
            }
            let mut makers: Vec<&str> = Vec::new();
            for option in &view.models {
                if !makers.contains(&option.maker.as_str()) {
                    makers.push(&option.maker);
                }
            }
            let mut slot = words::MODEL_PICKS.len();
            for maker in makers {
                picker = picker.child(
                    div()
                        .px(px(8.))
                        .pt(px(6.))
                        .pb(px(2.))
                        .text_size(px(11.))
                        .text_color(quiet_ink(palette))
                        .child(maker.to_string()),
                );
                for option in view.models.iter().filter(|option| option.maker == maker) {
                    slot += 1;
                    picker = picker.child(model_row(
                        slot,
                        &option.id,
                        &option.name,
                        None,
                        &option.maker,
                        &view.model,
                        palette,
                        cx,
                    ));
                }
            }
        }
        if let Some(error) = &view.models_error {
            picker = picker.child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(px(11.5))
                    .text_color(quiet_ink(palette))
                    .child(error.clone()),
            );
        }
        Some(
            div()
                .relative()
                .child(chip)
                .when(open, |host| {
                    // Drawn last: the composer draws its border after its children, so its line would cross the menu.
                    host.child(deferred(popover("agent-model-pop", picker, palette).left_0()))
                })
                .into_any_element(),
        )
    }
}

/// A raised menu box above its parent, 8 px clear of it.
pub fn popover(id: &'static str, content: impl IntoElement, palette: Palette) -> Stateful<Div> {
    div().id(id).absolute().bottom(relative(1.)).pb(px(8.)).occlude().child(
        div()
            .p(px(6.))
            .rounded(px(12.))
            .floating_ground(12.0, palette.menu, true, &palette)
            .border_1()
            .border_color(palette.border)
            .child(content),
    )
}

fn menu_row<V: Composes>(
    index: usize,
    row: &Row,
    active: bool,
    palette: Palette,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    h_flex()
        .id(ElementId::NamedInteger("agent-menu-row".into(), index as u64))
        .px(px(8.))
        .py(px(7.))
        .gap(px(12.))
        .justify_between()
        .rounded(px(8.))
        .text_size(px(13.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .when(active, |row| row.bg(palette.menu_hover))
        .hover(|style| style.bg(palette.menu_hover))
        .on_click(cx.listener(move |this, _, window, cx| this.pick_row(index, window, cx)))
        .child(
            div()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(row.label.clone()),
        )
        .when_some(row.hint.clone(), |line, hint| {
            line.child(
                div()
                    .flex_none()
                    .text_size(px(11.5))
                    .text_color(quiet_ink(palette))
                    .child(hint),
            )
        })
}

/// One model of the picker, as the model panel draws it (`model_panel_parts::model_row`): the maker's mark, the name,
/// a quiet hint, and a check on the saved one.
#[allow(clippy::too_many_arguments)]
fn model_row<V: Composes>(
    slot: usize,
    id: &str,
    label: &str,
    hint: Option<&&str>,
    maker: &str,
    saved: &str,
    palette: Palette,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    use nexus_desktop_ui::model_panel_parts::{RowParts, model_row};
    let parts = RowParts {
        name: label.to_string(),
        runs_by: hint.map(|hint| hint.to_string()),
        mark: Some(nexus_desktop_transcript::marks::maker_mark(maker, 13., palette)),
        badge: None,
        picked: id == saved,
        cursor: false,
    };
    let id = id.to_string();
    model_row(
        ElementId::NamedInteger("agent-model-row".into(), slot as u64),
        parts,
        palette,
    )
    .on_click(cx.listener(move |this, _, window, cx| this.choose_model(&id, window, cx)))
}

/// A chip: the word in a pill with a remove mark.
fn chip(
    id: ElementId,
    label: String,
    palette: Palette,
    remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(px(24.))
        .max_w_full()
        .pl(px(9.))
        .pr(px(4.))
        .gap(px(4.))
        .rounded_full()
        .bg(palette.selected)
        .text_size(px(12.5))
        .text_color(palette.foreground)
        .child(div().min_w(px(0.)).overflow_hidden().whitespace_nowrap().child(label))
        .child(
            div()
                .id("agent-chip-remove")
                .size(px(18.))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .on_click(remove)
                .child(
                    gpui_kit::component::Icon::new(gpui_kit::assets::IconName::X)
                        .size(px(10.))
                        .text_color(palette.icon),
                ),
        )
}

/// The line the model menu shows when the policy allows no model; None otherwise.
pub fn no_model_note(view: &ModelView, org: &str) -> Option<String> {
    words::no_model_allowed(view).then(|| words::no_model_line(org))
}

#[cfg(test)]
mod tests {
    use super::{ComposerBox, rows};
    use nexus_assistant::agent_composer::{self as words, ContextItem, ContextKind, trigger};

    fn item(kind: ContextKind, id: &str, label: &str) -> ContextItem {
        ContextItem {
            kind,
            id: id.into(),
            label: label.into(),
            detail: None,
        }
    }

    #[test]
    fn lists_skills_for_a_slash_and_groups_context_for_an_at() {
        let skills = rows(&trigger("/re", 3).unwrap(), &[], &[]);
        assert_eq!(
            skills.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(),
            vec!["/remember"]
        );
        let items = vec![
            item(ContextKind::Connector, "gmail", "Gmail"),
            item(ContextKind::Connector, "linear", "Linear"),
            item(ContextKind::Note, "n6", "Vendor contracts"),
        ];
        let picked = vec![items[1].clone()];
        let at = rows(&trigger("@", 1).unwrap(), &items, &picked);
        assert_eq!(
            at.iter().map(|row| row.label.as_str()).collect::<Vec<_>>(),
            vec!["Gmail", "Vendor contracts"]
        );
        assert_eq!(
            at.iter().map(|row| row.group).collect::<Vec<_>>(),
            vec![Some("Accounts"), Some("Notes")]
        );
        assert_eq!(rows(&trigger("@ve", 3).unwrap(), &items, &[]).len(), 1);
    }

    #[test]
    fn the_box_sends_its_chips_with_the_words_and_forgets_them_after() {
        let mut boxed = ComposerBox::default();
        boxed.picks.push(item(ContextKind::Connector, "gmail", "Gmail"));
        let (shown, wire) = boxed.wire(" plan it ").unwrap();
        assert_eq!(shown, "@Gmail plan it");
        assert_eq!(wire.message, "plan it");
        assert_eq!(wire.context, vec![(ContextKind::Connector, "gmail".to_string())]);
        boxed.skill = Some(words::SKILLS[4]);
        assert!(boxed.wire("").is_none(), "web needs words");
        boxed.clear();
        assert!(boxed.wire("").is_none() && !boxed.has_chips());
    }
}
