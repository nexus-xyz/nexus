//! The model picker of the composer: a chip with the picked model, and its menu, which a person searches and walks with
//! the arrow keys. The rows are Desktop's (`nexus_desktop_ui::model_panel_parts`). It draws what [`Offer`] gives it and
//! tells what the person picked; the owner says what a pick does.

use std::rc::Rc;

use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Context, Entity, EventEmitter, Focusable as _, MouseDownEvent, ScrollHandle, SharedString,
    Subscription, Window, div, px,
};
use nexus_desktop_transcript::marks::{self, maker_mark};
use nexus_desktop_ui::assets::has_mark;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::menu::{menu_box, menu_label, menu_layer};
use nexus_desktop_ui::model_panel_parts::{RowParts, model_row, reason_line};
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_protocol::args::ListModelsAnswer;

/// The menu's width, in a window with the room.
const WIDTH: f32 = 300.;
/// The most room at each side of the menu.
const MARGIN: f32 = 12.;

/// A model the person can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: SharedString,
}

/// Every model of `answer` once, in the server's order.
pub fn choices(answer: ListModelsAnswer) -> Rc<[Choice]> {
    let mut all: Vec<Choice> = Vec::new();
    for model in answer.agents.into_iter().flat_map(|agent| agent.models) {
        if !all.iter().any(|one| one.id == model.id) {
            all.push(Choice {
                id: model.id,
                name: model.name.into(),
            });
        }
    }
    all.into()
}

/// What the menu lists, and what is picked. No picked model: Nexus picks one for each message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offer {
    pub models: Rc<[Choice]>,
    pub picked: Option<String>,
}

impl Offer {
    /// The picked model's name. One that is not in the list any more has the end of its id.
    fn name(&self) -> SharedString {
        let Some(id) = &self.picked else { return tr("Auto") };
        let listed = self.models.iter().find(|model| model.id == *id);
        listed.map_or_else(
            || id.rsplit('/').next().unwrap_or(id).to_owned().into(),
            |model| model.name.clone(),
        )
    }

    /// The rows for what the person typed: every word is in the model's name or id. None is Auto.
    fn rows(&self, query: &str) -> Vec<Option<Choice>> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let fits = |text: String| words.iter().all(|word| text.contains(word.as_str()));
        let auto = fits(tr("Auto").to_lowercase()).then_some(None);
        let models = self
            .models
            .iter()
            .filter(|model| fits(format!("{} {}", model.name, model.id).to_lowercase()));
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
    Picked(Option<String>),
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
        let picked = |row: &Option<Choice>| row.as_ref().map(|model| &model.id) == self.offer.picked.as_ref();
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

    fn pick(&mut self, model: Option<String>, cx: &mut Context<Self>) {
        cx.emit(Told::Picked(model));
        self.close(cx);
    }

    fn render_menu(&self, open: &Open, palette: Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.rows(cx);
        let cursor = open.cursor.min(rows.len().saturating_sub(1));
        let nothing = rows.is_empty();
        let rows = rows.into_iter().enumerate().map(|(at, model)| {
            let id = model.as_ref().map(|model| model.id.clone());
            let parts = RowParts {
                name: model
                    .as_ref()
                    .map_or_else(|| tr("Auto"), |model| model.name.clone())
                    .to_string(),
                runs_by: id.is_none().then(|| tr("Nexus picks").to_string()),
                mark: maker(id.as_deref()).map(|maker| maker_mark(maker, 14., palette)),
                badge: None,
                picked: id == self.offer.picked,
                cursor: at == cursor,
            };
            model_row(("model", at), parts, palette)
                .debug_selector(move || format!("model-{at}"))
                .on_click(cx.listener(move |this, _, _, cx| this.pick(id.clone(), cx)))
        });
        let list = v_flex()
            .id("models")
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&open.scroll)
            .gap(px(1.))
            .children(rows);
        let width = WIDTH.min(f32::from(window.viewport_size().width) - 2. * MARGIN);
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
                    this.pick(model.map(|model| model.id), cx);
                }
                cx.stop_propagation();
            }))
            .child(menu_label(tr("Model"), palette))
            .child(h_flex().h(px(30.)).child(Input::new(&open.search).appearance(false)))
            .child(list)
            .when(nothing, |menu| {
                let none = reason_line(tr("No model has that name"), palette);
                menu.child(div().px(px(10.)).py(px(6.)).child(none))
            })
            .into_any_element()
    }
}

impl Render for ModelMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window);
        let chip = marks::chip(
            "model-chip",
            maker(self.offer.picked.as_deref()),
            self.offer.name(),
            self.open.is_some(),
            palette,
        )
        .debug_selector(|| "model-chip".into())
        .aria_label(format!("{}: {}", tr("Model"), self.offer.name()))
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
