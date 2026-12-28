//! The model picker of the composer: a chip with the picked model, and its menu, which a person searches and walks with
//! the arrow keys. A Code session's menu has the reasoning and the permissions under the models. The rows and the
//! sections are Desktop's (`nexus_desktop_ui::model_panel_parts`). It draws what [`Offer`] gives it and tells what the
//! person picked; the owner says what a pick does.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Context, Div, Entity, EventEmitter, Focusable as _, KeyDownEvent, MouseDownEvent, Role,
    ScrollHandle, SharedString, Stateful, Subscription, Window, div, px,
};
use nexus_desktop_transcript::marks::{self, ModelChipLook, maker_mark, model_chip};
use nexus_desktop_ui::assets::has_mark;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{menu_box, menu_divider, menu_label, menu_layer};
use nexus_desktop_ui::model_panel_parts::{
    RowParts, mode_segment, model_row, permissions_section, reason_line, reasoning_section, segment,
};
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_protocol::rows::AgentModels;
use nexus_protocol::start;
use nexus_session_types::event::{PermissionMode, SessionAgent};
use nexus_session_types::mode_words::mode_words;

/// The menu's width, in a window with the room.
const WIDTH: f32 = 300.;
/// Its width with the reasoning and the permissions.
const WIDE: f32 = 340.;
/// The most height of the models, alone and over the reasoning and the permissions.
const MODELS: f32 = 320.;
const FEW_MODELS: f32 = 172.;
/// The most room at each side of the menu.
const MARGIN: f32 = 12.;

/// A model the person can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: SharedString,
    /// The agent that runs it in a Code session: its id and its name.
    pub agent: Option<(String, SharedString)>,
}

/// Every model of `agents` once, in the server's order.
pub fn choices(agents: &[AgentModels]) -> Rc<[Choice]> {
    let mut all: Vec<Choice> = Vec::new();
    for choice in choices_by_agent(agents).iter() {
        if !all.iter().any(|one| one.id == choice.id) {
            all.push(Choice {
                agent: None,
                ..choice.clone()
            });
        }
    }
    all.into()
}

/// Every model of each agent.
pub fn choices_by_agent(agents: &[AgentModels]) -> Rc<[Choice]> {
    let of = |agent: &AgentModels| {
        let by = (agent.agent.clone(), SharedString::from(agent.name.clone()));
        let choice = move |model: &nexus_protocol::rows::Model| Choice {
            id: model.id.clone(),
            name: model.name.clone().into(),
            agent: Some(by.clone()),
        };
        agent.models.iter().map(choice).collect::<Vec<_>>()
    };
    agents.iter().flat_map(of).collect()
}

/// What the menu lists, and what is picked. No picked model: Nexus picks one for each message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    pub models: Rc<[Choice]>,
    pub picked: Option<String>,
    /// How a Code session runs. None: a chat.
    pub run: Option<Run>,
}

/// The rest of what a Code session runs with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    pub agent: String,
    /// The efforts the model takes, and the picked one. None: the model's default.
    pub efforts: Vec<start::Choice>,
    pub effort: Option<String>,
    /// The modes the agent has, and the one in force.
    pub modes: Vec<start::Choice>,
    pub mode: Option<String>,
    /// The mode a session has when nobody picks one. The chip says nothing of it.
    pub usual_mode: Option<String>,
}

impl Run {
    fn agent(&self) -> Option<SessionAgent> {
        SessionAgent::parse(&self.agent)
    }

    fn effort_name(&self) -> Option<SharedString> {
        let Some(effort) = &self.effort else {
            return (!self.efforts.is_empty()).then(|| tr("Default"));
        };
        let known = self.efforts.iter().find(|choice| choice.value == *effort);
        Some(
            known
                .map_or_else(|| effort.clone(), |choice| choice.name.clone())
                .into(),
        )
    }

    /// The mode's name and what it does, in the agent's words.
    fn mode_words(&self) -> Option<(PermissionMode, (&'static str, &'static str))> {
        let mode = PermissionMode::parse(self.mode.as_deref()?)?;
        Some((mode, mode_words(self.agent()?, mode)))
    }

    /// The mode, when it is not the usual one.
    fn mode_note(&self) -> Option<(PermissionMode, &'static str)> {
        let (mode, (name, _)) = self.mode_words()?;
        (self.usual_mode.is_some() && self.mode != self.usual_mode).then_some((mode, name))
    }
}

impl Offer {
    /// The picked model's name. One that is not in the list any more has the end of its id.
    fn name(&self) -> SharedString {
        let Some(id) = &self.picked else {
            return tr(if self.run.is_some() { "Default" } else { "Auto" });
        };
        let listed = self.models.iter().find(|model| model.id == *id);
        listed.map_or_else(
            || id.rsplit('/').next().unwrap_or(id).to_owned().into(),
            |model| model.name.clone(),
        )
    }

    fn is_picked(&self, row: Option<&Choice>) -> bool {
        let agent = row.and_then(|model| model.agent.as_ref()).map(|(id, _)| id);
        row.map(|model| &model.id) == self.picked.as_ref() && agent == self.run.as_ref().map(|run| &run.agent)
    }

    /// The rows for what the person typed: every word is in the name or the id of the model, or in its agent's name.
    /// None is Auto, which a Code session does not have.
    fn rows(&self, query: &str) -> Vec<Option<Choice>> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let fits = |text: String| words.iter().all(|word| text.contains(word.as_str()));
        let auto = (self.run.is_none() && fits(tr("Auto").to_lowercase())).then_some(None);
        let models = self.models.iter().filter(|model| {
            let agent = model.agent.as_ref().map_or("", |(_, name)| name);
            fits(format!("{} {} {agent}", model.name, model.id).to_lowercase())
        });
        auto.into_iter().chain(models.cloned().map(Some)).collect()
    }
}

/// The key of a model's mark. None: its maker has none.
fn maker(model: Option<&str>) -> Option<&str> {
    let Some(id) = model else { return Some("nexus") };
    marks::maker_of(id).or_else(|| id.split('/').next().filter(|maker| has_mark(maker)))
}

/// What the picker tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// The menu opened: the list may be old.
    Opened,
    /// The person picked a model, or Auto (None).
    Picked(Option<Choice>),
    /// The person picked an effort, or the model's default (empty). The menu stays open.
    Effort(String),
    /// The person picked a permission mode. The menu stays open.
    Mode(String),
    /// The menu closed. The caret goes back to the message.
    Closed,
}

struct Open {
    search: Entity<InputState>,
    /// The row that Enter picks.
    cursor: usize,
    scroll: ScrollHandle,
    _typed: Subscription,
}

#[derive(Default)]
pub struct ModelMenu {
    offer: Offer,
    open: Option<Open>,
}

impl EventEmitter<Told> for ModelMenu {}

impl ModelMenu {
    pub fn offer(&mut self, offer: Offer, cx: &mut Context<Self>) {
        if self.offer != offer {
            self.offer = offer;
            cx.notify();
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.is_some() {
            return self.close(cx);
        }
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find a model")));
        let typed = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if let (InputEvent::Change, Some(open)) = (event, &mut this.open) {
                open.cursor = 0;
                open.scroll.scroll_to_item(0);
                cx.notify();
            }
        });
        search.focus_handle(cx).focus(window, cx);
        let rows = self.offer.rows("");
        let picked = |row: &Option<Choice>| self.offer.is_picked(row.as_ref());
        let open = Open {
            search,
            cursor: rows.iter().position(picked).unwrap_or(0),
            scroll: ScrollHandle::new(),
            _typed: typed,
        };
        open.scroll.scroll_to_item(open.cursor);
        self.open = Some(open);
        cx.emit(Told::Opened);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open.take().is_some() {
            cx.emit(Told::Closed);
            cx.notify();
        }
    }

    fn rows(&self, cx: &App) -> Vec<Option<Choice>> {
        let query = self.open.as_ref().map(|open| open.search.read(cx).value().to_string());
        self.offer.rows(&query.unwrap_or_default())
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.rows(cx).len();
        if let Some(open) = &mut self.open
            && count > 0
        {
            open.cursor = open.cursor.min(count - 1).saturating_add_signed(by).min(count - 1);
            open.scroll.scroll_to_item(open.cursor);
            cx.notify();
        }
    }

    fn pick(&mut self, model: Option<Choice>, cx: &mut Context<Self>) {
        cx.emit(Told::Picked(model));
        self.close(cx);
    }

    fn render_menu(&self, open: &Open, palette: Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.rows(cx);
        let cursor = open.cursor.min(rows.len().saturating_sub(1));
        let nothing = rows.is_empty();
        let rows = rows.into_iter().enumerate().map(|(at, model)| {
            let id = model.as_ref().map(|model| model.id.clone());
            let agent = model.as_ref().and_then(|model| model.agent.as_ref());
            let parts = RowParts {
                name: model
                    .as_ref()
                    .map_or_else(|| tr("Auto"), |model| model.name.clone())
                    .to_string(),
                runs_by: match agent {
                    Some((_, name)) => Some(name.to_string()),
                    None => id.is_none().then(|| tr("Nexus picks").to_string()),
                },
                mark: maker(id.as_deref()).map(|maker| maker_mark(maker, 14., palette)),
                badge: None,
                picked: self.offer.is_picked(model.as_ref()),
                cursor: at == cursor,
            };
            model_row(("model", at), parts, palette)
                .debug_selector(move || format!("model-{at}"))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(model.clone(), cx)))
        });
        let list = v_flex()
            .id("models")
            .max_h(px(if self.offer.run.is_some() { FEW_MODELS } else { MODELS }))
            .overflow_y_scroll()
            .track_scroll(&open.scroll)
            .gap(px(1.))
            .children(rows);
        let wide = if self.offer.run.is_some() { WIDE } else { WIDTH };
        let width = wide.min(f32::from(window.viewport_size().width) - 2. * MARGIN);
        menu_box("model-menu", width, palette)
            .debug_selector(|| "model-menu".into())
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                this.close(cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Enter, _, cx| {
                let rows = this.rows(cx);
                let at = this.open.as_ref().map_or(0, |open| open.cursor);
                if let Some(model) = rows.into_iter().nth(at) {
                    this.pick(model, cx);
                }
                cx.stop_propagation();
            }))
            // The keys are on one of the sections, which has no actions of its own.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(menu_label(tr("Model"), palette))
            .child(h_flex().h(px(30.)).child(Input::new(&open.search).appearance(false)))
            .child(list)
            .when(nothing, |menu| {
                let none = reason_line(tr("No model has that name"), palette);
                menu.child(div().px(px(10.)).py(px(6.)).child(none))
            })
            .children(
                self.offer
                    .run
                    .as_ref()
                    .and_then(|run| Self::render_run(run, palette, cx)),
            )
            .into_any_element()
    }

    /// The reasoning and the permissions, as in Desktop's model panel.
    fn render_run(run: &Run, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let level = |value: &str, name: SharedString| {
            let id = if value.is_empty() { "default" } else { value };
            let effort = value.to_owned();
            let on = run.effort.as_deref().unwrap_or_default() == value;
            let level = segment(
                format!("effort-{id}").into(),
                name.clone().into_any_element(),
                on,
                palette,
            )
            .role(Role::Button)
            .aria_label(name)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Told::Effort(effort.clone()))));
            focusable(level, palette)
        };
        let mut levels: Vec<Stateful<Div>> = Vec::new();
        if !run.efforts.is_empty() {
            levels.push(level("", tr("Default")));
            levels.extend(
                run.efforts
                    .iter()
                    .map(|each| level(&each.value, each.name.clone().into())),
            );
        }
        let agent = run.agent();
        let modes = run.modes.iter().filter_map(|each| {
            let mode = PermissionMode::parse(&each.value)?;
            let (name, _) = mode_words(agent?, mode);
            let id = format!("mode-{}", each.value);
            let on = run.mode.as_deref() == Some(&each.value);
            let segment = mode_segment(id.into(), mode, name.into(), on, palette)
                .role(Role::Button)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Told::Mode(mode.as_str().to_owned()))));
            Some(focusable(segment, palette))
        });
        let modes: Vec<_> = modes.collect();
        let modes = run
            .mode_words()
            .filter(|_| !modes.is_empty())
            .map(|(_, words)| (modes, words));
        (!levels.is_empty() || modes.is_some()).then(|| {
            let sections = v_flex()
                .px(px(8.))
                .pt(px(4.))
                .pb(px(6.))
                .gap(px(12.))
                .when(!levels.is_empty(), |all| all.child(reasoning_section(levels, palette)))
                .children(modes.map(|(modes, words)| permissions_section(modes, words, palette)));
            v_flex().child(menu_divider(palette)).child(sections)
        })
    }

    /// The chip: the model, and for a Code session its effort and the shield of a mode that is not the usual one.
    fn render_chip(&self, palette: Palette) -> Stateful<Div> {
        let model = self.offer.name();
        let picked = self.offer.picked.as_deref();
        let Some(run) = &self.offer.run else {
            return marks::chip("model-chip", maker(picked), model.clone(), self.open.is_some(), palette)
                .aria_label(format!("{}: {model}", tr("Model")));
        };
        let (effort, mode) = (run.effort_name(), run.mode_note());
        let mut said = format!("{}: {model}", tr("Model"));
        for more in [effort.clone(), mode.map(|(_, name)| name.into())]
            .into_iter()
            .flatten()
        {
            said = format!("{said}, {more}");
        }
        let shield = mode.map(|(mode, _)| match mode {
            PermissionMode::BypassPermissions => (Lucide::ShieldX, true),
            _ => (Lucide::Shield, false),
        });
        let look = ModelChipLook {
            maker: picked
                .and_then(marks::maker_of)
                .or_else(|| run.agent().map(SessionAgent::maker))
                .unwrap_or("nexus"),
            model,
            effort,
            shield,
            waiting: false,
            open: self.open.is_some(),
        };
        model_chip("model-chip", look, palette).aria_label(said)
    }
}

impl Render for ModelMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window, cx);
        let chip = self
            .render_chip(palette)
            .debug_selector(|| "model-chip".into())
            .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)));
        let menu = self.open.as_ref().map(|open| {
            let menu = self.render_menu(open, palette, window, cx);
            let size = window.viewport_size();
            // Under the menu, over the window: a press anywhere else only closes it.
            let veil = gpui_kit::deferred(
                gpui_kit::anchored().position(gpui_kit::point(px(0.), px(0.))).child(
                    div()
                        .id("model-veil")
                        .w(size.width)
                        .h(size.height)
                        .occlude()
                        .on_mouse_down(
                            gpui_kit::MouseButton::Left,
                            cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.close(cx);
                            }),
                        ),
                ),
            );
            let menu = motion::arrive(div().child(menu), "model-menu", 4.).into_any_element();
            // Each on its own: inside one box they would start under the chip, and the menu would cover it.
            [
                veil.into_any_element(),
                menu_layer(menu, Anchor::BottomRight).into_any_element(),
            ]
        });
        div()
            .relative()
            .min_w_0()
            .child(focusable(chip, palette))
            .children(menu.into_iter().flatten())
    }
}
