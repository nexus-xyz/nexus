//! The model picker of the message box: a chip with the picked model, and Desktop's model panel over it
//! (`nexus_desktop_new_session::model_panel`). It draws what [`Offer`] gives it and tells what the person picked; the
//! owner says what a pick does. A chat lists its models under Nexus; a Code session lists each agent's.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, Entity, EventEmitter, Focusable as _, KeyDownEvent,
    ScrollHandle, SharedString, Stateful, Subscription, Window, div, px,
};
use nexus_desktop_new_session::chips::effort_name;
use nexus_desktop_new_session::gateway_detail::{GatewayLook, render_gateway_detail};
use nexus_desktop_new_session::host::ModelPanelHost;
use nexus_desktop_new_session::menus::model_panel_width;
use nexus_desktop_new_session::model_detail::{DetailLook, DetailPick, ModeLook, render_model_detail};
use nexus_desktop_new_session::model_panel::{PanelParts, enter_hint, panel_keys, render_model_panel};
use nexus_desktop_new_session::model_row::{LaunchRow, ModelRowLook, render_model_row};
use nexus_desktop_new_session::model_rows::{render_empty, render_heading};
use nexus_desktop_new_session::panel_state::{self, PanelEffect, PanelEvent, PanelView, Place};
use nexus_desktop_transcript::marks::{self, ModelChipLook, maker_mark, model_chip};
use nexus_desktop_ui::assets::has_mark;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{MenuTrigger as _, menu_layer};
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_values::maker_name;
use nexus_protocol::rows::AgentModels;
use nexus_protocol::start;
use nexus_session_types::code_picker::{
    self, Catalog, PanelExtras, PanelItem, PanelList, Row, Source, panel_list, panel_rows,
};
use nexus_session_types::event::{Effort, PermissionMode, SessionAgent};
use nexus_session_types::mode_words::mode_words;

/// The most room at each side of the panel (`menu_layer`).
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
        let named = || known.map_or_else(|| effort.clone(), |choice| choice.name.clone());
        Some(Effort::parse(effort).map_or_else(|| named().into(), |effort| effort_name(effort).into()))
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

    /// The models, and the one in use when the server does not offer it any more: a Code session keeps it, and its
    /// reasoning and permissions are beside it.
    fn models(&self) -> Vec<Choice> {
        let mut models = self.models.to_vec();
        if let (Some(run), Some(id)) = (&self.run, &self.picked)
            && !models.iter().any(|model| self.is_picked(Some(model)))
        {
            let of = |model: &Choice| model.agent.clone().filter(|(agent, _)| *agent == run.agent);
            let agent = models.iter().find_map(of);
            let gone = Choice {
                id: id.clone(),
                name: self.name(),
                agent: Some(agent.unwrap_or_else(|| (run.agent.clone(), run.agent.clone().into()))),
            };
            models.insert(0, gone);
        }
        models
    }

    /// The agents of `models`, by id, in the list's order. A chat has one, with no id: Nexus.
    fn agents<'a>(&self, models: &'a [Choice]) -> Vec<Option<&'a (String, SharedString)>> {
        let mut agents = Vec::new();
        for model in models {
            let agent = model.agent.as_ref().filter(|_| self.run.is_some());
            if !agents.contains(&agent) {
                agents.push(agent);
            }
        }
        agents
    }

    /// What the panel lists for what the person typed, by Desktop's rules.
    fn listed(&self, query: &str) -> Listed {
        let models = self.models();
        let agents = self.agents(&models);
        let mut catalogs: Vec<Catalog<usize>> = agents
            .iter()
            .enumerate()
            .map(|(at, agent)| Catalog {
                agent: at,
                source: agent
                    .and_then(|(id, _)| SessionAgent::parse(id))
                    .map_or(Source::Gateway, Source::of),
                name: agent.map_or_else(|| "Nexus".into(), |(_, name)| name.to_string()),
                installed: true,
                // A Code session has no Auto here: its agent's default is one of the models.
                default_name: self.run.is_none().then(|| tr("Auto").to_string()),
                models: models
                    .iter()
                    .filter(|model| model.agent.as_ref() == *agent)
                    .map(|model| code_picker::Model {
                        id: model.id.clone(),
                        name: model.name.to_string(),
                    })
                    .collect(),
            })
            .collect();
        code_picker::order_by_source(&mut catalogs);
        let panel = panel_rows(&catalogs, true, None, &[], query, true);
        let extras = PanelExtras {
            empty: panel.rows.is_empty(),
            ..PanelExtras::default()
        };
        let items = panel_list(&panel, extras);
        let choice = |row: &Row<usize>| {
            let agent = agents.get(row.agent).copied().flatten();
            let is = |model: &&Choice| row.model.as_ref() == Some(&model.id) && model.agent.as_ref() == agent;
            models.iter().find(is).cloned()
        };
        Listed {
            rows: panel.rows.iter().map(choice).collect(),
            items,
        }
    }

    fn is_picked(&self, row: Option<&Choice>) -> bool {
        let agent = row.and_then(|model| model.agent.as_ref()).map(|(id, _)| id);
        row.map(|model| &model.id) == self.picked.as_ref() && agent == self.run.as_ref().map(|run| &run.agent)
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
    /// The panel opened: the list may be old.
    Opened,
    /// The person picked a model, or Auto (None).
    Picked(Option<Choice>),
    /// The person picked an effort, or the model's default (empty). The panel stays open.
    Effort(String),
    /// The person picked a permission mode. The panel stays open.
    Mode(String),
    /// The panel closed. The caret goes back to the message.
    Closed,
}

/// The rows of the panel, and the items it draws. A row of None is Auto.
struct Listed {
    rows: Vec<Option<Choice>>,
    items: PanelList,
}

#[derive(Default)]
pub struct ModelMenu {
    offer: Offer,
    open: bool,
    /// The row the pane shows, which Enter uses.
    cursor: usize,
    /// Kept after the panel closes: it still draws while it leaves.
    search: Option<(Entity<InputState>, Subscription)>,
    scroll: ScrollHandle,
}

impl EventEmitter<Told> for ModelMenu {}

impl ModelMenu {
    pub fn offer(&mut self, offer: Offer, cx: &mut Context<Self>) {
        if self.offer == offer {
            return;
        }
        let shown = self.listed(cx).rows.into_iter().nth(self.cursor);
        self.offer = offer;
        // The list can change under the person: the pane keeps its model.
        let rows = self.listed(cx).rows;
        self.cursor = shown
            .and_then(|shown| rows.iter().position(|row| *row == shown))
            .or_else(|| self.in_use(&rows))
            .unwrap_or(0);
        cx.notify();
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            return self.close(cx);
        }
        self.open = true;
        let kept = self.search.get_or_insert_with(|| {
            let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search models")));
            let typed = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && this.open {
                    this.happened(PanelEvent::Searched, cx);
                }
            });
            (search, typed)
        });
        let search = kept.0.clone();
        search.update(cx, |search, cx| search.set_value("", window, cx));
        search.focus_handle(cx).focus(window, cx);
        self.happened(PanelEvent::Opened, cx);
        cx.emit(Told::Opened);
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.open) {
            cx.emit(Told::Closed);
            cx.notify();
        }
    }

    fn listed(&self, cx: &App) -> Listed {
        let query = self.search.as_ref().map(|(search, _)| search.read(cx).value());
        self.offer.listed(&query.unwrap_or_default())
    }

    fn in_use(&self, rows: &[Option<Choice>]) -> Option<usize> {
        rows.iter().position(|row| self.offer.is_picked(row.as_ref()))
    }

    /// One step of the panel's state machine (`panel_state.rs`), and what it says to do.
    fn happened(&mut self, event: PanelEvent, cx: &mut Context<Self>) {
        let Listed { rows, items } = self.listed(cx);
        let view = PanelView {
            places: &vec![Place::Model; rows.len()],
            in_use: self.in_use(&rows),
        };
        let (cursor, effect) = panel_state::step(self.cursor, event, view);
        self.cursor = cursor;
        if let Some(item) = items.item_of_cursor(cursor) {
            // The first row brings the heading over it.
            self.scroll.scroll_to_item(if cursor == 0 { 0 } else { item });
        }
        if let Some(PanelEffect::Use(at) | PanelEffect::UseAndClose(at)) = effect
            && let Some(row) = rows.into_iter().nth(at)
        {
            cx.emit(Told::Picked(row));
        }
        if matches!(effect, Some(PanelEffect::UseAndClose(_) | PanelEffect::Close)) {
            self.close(cx);
        }
        cx.notify();
    }

    fn render_panel(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Listed { rows, items } = self.listed(cx);
        let searching = self
            .search
            .as_ref()
            .is_some_and(|(search, _)| !search.read(cx).value().trim().is_empty());
        let drawn: Vec<AnyElement> = items
            .items
            .iter()
            .filter_map(|item| match *item {
                PanelItem::Empty => Some(render_empty(searching, true, None, palette)),
                PanelItem::Heading(heading) => Some(render_heading(heading, palette)),
                PanelItem::Model(at) => {
                    let look = self.row_look(rows.get(at)?.as_ref(), palette);
                    Some(render_model_row(self, at, look, palette, cx))
                }
                // The rest is what a computer's agents add.
                _ => None,
            })
            .collect();
        let list = v_flex()
            .id("launch-models")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap(px(1.))
            .children(drawn);
        let parts = PanelParts {
            width: model_panel_width(f32::from(window.viewport_size().width))
                .min(f32::from(window.viewport_size().width) - 2. * MARGIN),
            frosted: false,
            search: self
                .search
                .as_ref()
                .map(|(search, _)| Input::new(search).appearance(false).into_any_element())
                .unwrap_or_else(|| div().into_any_element()),
            list: list.into_any_element(),
            keys: panel_keys(enter_hint(None, false), false, palette),
            detail: rows
                .get(self.cursor)
                .map(|row| self.render_detail(row.as_ref(), palette, cx).into_any_element()),
        };
        fn key(this: &mut ModelMenu, event: PanelEvent, cx: &mut Context<ModelMenu>) {
            this.happened(event, cx);
            cx.stop_propagation();
        }
        div()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| key(this, PanelEvent::Step { down: false }, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| key(this, PanelEvent::Step { down: true }, cx)))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| key(this, PanelEvent::Escape, cx)))
            .capture_action(cx.listener(|this, _: &Enter, _, cx| key(this, PanelEvent::Enter, cx)))
            // The keys are on one of the pane's segments, which has no actions of its own.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    key(this, PanelEvent::Escape, cx);
                }
            }))
            .child(render_model_panel(parts, palette, cx))
            .into_any_element()
    }

    fn row_look(&self, model: Option<&Choice>, palette: Palette) -> ModelRowLook {
        let agent = model
            .and_then(|model| model.agent.as_ref())
            .filter(|_| self.offer.run.is_some());
        ModelRowLook {
            name: model.map_or_else(|| tr("Auto"), |model| model.name.clone()).to_string(),
            runs_by: agent.map(|(_, name)| name.to_string()),
            mark: self.mark(model, 13., palette),
            favorite: false,
            picked: self.offer.is_picked(model),
        }
    }

    /// The mark of the agent that runs a Code session's model, or of a chat's model's maker.
    fn mark(&self, model: Option<&Choice>, size: f32, palette: Palette) -> Option<AnyElement> {
        let agent = model
            .and_then(|model| model.agent.as_ref())
            .filter(|_| self.offer.run.is_some());
        agent
            .and_then(|(id, _)| SessionAgent::parse(id))
            .map(SessionAgent::maker)
            .or_else(|| maker(model.map(|model| model.id.as_str())))
            .map(|maker| maker_mark(maker, size, palette))
    }

    /// The right pane: a chat's model, or a Code session's with its reasoning and permissions. Those are the session's:
    /// a model that is not in use shows none.
    fn render_detail(&self, model: Option<&Choice>, palette: Palette, cx: &mut Context<Self>) -> Div {
        let name = model.map_or_else(|| tr("Auto"), |model| model.name.clone());
        let mark = self.mark(model, 16., palette);
        let Some(run) = &self.offer.run else {
            let made = match model {
                Some(model) => maker(Some(model.id.as_str())).map(maker_name),
                None => Some("Nexus picks per message".into()),
            };
            let runs_on = ("Runs on", "Cloud · the Nexus agent".to_owned());
            let look = GatewayLook {
                mark,
                name,
                pin: None,
                facts: made.map(|made| ("Maker", made)).into_iter().chain([runs_on]).collect(),
                hint: None,
            };
            return render_gateway_detail(look, palette);
        };
        let in_use = self.offer.is_picked(model);
        let agent = model
            .and_then(|model| SessionAgent::parse(&model.agent.as_ref()?.0))
            .unwrap_or(SessionAgent::Nexus);
        let efforts = run.efforts.iter().filter_map(|each| Effort::parse(&each.value));
        let modes = run.modes.iter().filter_map(|each| PermissionMode::parse(&each.value));
        let look = DetailLook {
            mark: mark.unwrap_or_else(|| div().into_any_element()),
            name: name.to_string(),
            pin: None,
            configured: None,
            providers: Vec::new(),
            plan: None,
            who_pays: None,
            efforts: efforts
                .filter(|_| in_use)
                .map(|effort| (effort, effort_name(effort)))
                .collect(),
            effort: run.effort.as_deref().and_then(Effort::parse),
            speed: None,
            modes: modes
                .filter(|_| in_use)
                .map(|mode| ModeLook {
                    mode,
                    hint: mode_words(agent, mode).0.into(),
                    on: run.mode.as_deref() == Some(mode.as_str()),
                })
                .collect(),
            mode_words: run.mode_words().map_or(("", ""), |(_, words)| words),
            in_session: true,
            in_use,
            using: (!in_use).then(|| self.offer.name().to_string()),
        };
        let row = LaunchRow {
            agent,
            model: model.map(|model| model.id.clone()),
        };
        render_model_detail(row, look, palette, cx)
    }

    /// The chip: the model, and for a Code session its effort and the shield of a mode that is not the usual one.
    fn render_chip(&self, palette: Palette) -> Stateful<Div> {
        let model = self.offer.name();
        let picked = self.offer.picked.as_deref();
        let Some(run) = &self.offer.run else {
            return marks::chip("model-chip", maker(picked), model.clone(), self.open, palette)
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
            open: self.open,
        };
        model_chip("model-chip", look, palette).aria_label(said)
    }
}

impl ModelPanelHost for ModelMenu {
    fn dismiss_model_panel(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.close(cx);
    }

    fn picker_cursor(&self, _: &App) -> usize {
        self.cursor
    }

    fn panel_event(&mut self, event: PanelEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.happened(event, cx);
    }

    /// Only the model in use has controls, so a pick is always the session's own.
    fn pick_detail(&mut self, _: LaunchRow, pick: DetailPick, cx: &mut Context<Self>) {
        match pick {
            DetailPick::Effort { effort, .. } => {
                cx.emit(Told::Effort(effort.map_or("", Effort::as_str).to_owned()));
            }
            DetailPick::Mode(mode) => cx.emit(Told::Mode(mode.as_str().to_owned())),
            // A computer's: its providers, plans and fast mode.
            DetailPick::Provider(_) | DetailPick::ServerModel(_) | DetailPick::Plan | DetailPick::Fast(_) => {}
        }
    }
}

impl Render for ModelMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window, cx);
        let chip = self
            .render_chip(palette)
            .debug_selector(|| "model-chip".into())
            .menu_trigger(self.open, cx, |this: &Self| this.open, Self::toggle)
            // A press is the trigger's: this is Enter or Space on the chip.
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                if event.is_keyboard() {
                    this.toggle(window, cx);
                }
            }));
        let panel = motion::presence("launch-model-menu", self.open, cx).map(|phase| {
            let panel = self.render_panel(palette, window, cx);
            menu_layer(phase.menu("launch-model-menu-pop", 4., panel), Anchor::BottomRight)
        });
        div()
            .relative()
            .min_w_0()
            .child(focusable(chip, palette))
            .children(panel)
    }
}
