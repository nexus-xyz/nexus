//! The Models catalog (`ui/src/components/nexus-ui/models/catalog.tsx`): every model Gateway knows, with its prices and
//! context window, and whether the organization's policies let the person use it. A search, a maker filter, and older
//! versions folded under one row, as in the model menu. A second tab lists the providers (`models_providers.rs`), as
//! the Nexus app's Models › Providers.

use crate::ui::format;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::model_menu::{maker_mark, provider_model_maker};
use super::{Place, View, Workspace, glyph};
use crate::catalog::{CatalogModel, CatalogProvider, ModelCategory, Policy};
use crate::model::{maker_name, older_ids};
use crate::palette::Palette;

const MAX_WIDTH: f32 = 1080.;

#[cfg(test)]
#[path = "models_view_tests.rs"]
mod tests;

/// The Models view's tabs: the Nexus app draws these two. Its other tabs read Nexus UI's server, in both apps.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum ModelsTab {
    #[default]
    Catalog,
    Providers,
}

/// What the Models view shows.
pub(super) struct ModelsState {
    pub tab: ModelsTab,
    /// The catalog last read with the model list; `None` until it arrives.
    pub models: Option<Vec<CatalogModel>>,
    /// The Gateway's providers with their rates, for the Providers tab; `None` until they arrive.
    pub providers: Option<Result<Vec<CatalogProvider>, String>>,
    pub search: Entity<InputState>,
    pub query: String,
    pub maker: Option<String>,
    pub show_older: bool,
    pub scroll: ScrollHandle,
    pub makers_scroll: ScrollHandle,
    stacked_prices: bool,
    _subscription: Subscription,
}

impl ModelsState {
    pub fn new(window: &mut Window, cx: &mut Context<Workspace>) -> ModelsState {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models"));
        let subscription = cx.subscribe_in(&search, window, |this, state, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                this.models_page.query = state.read(cx).value().to_string();
                cx.notify();
            }
        });
        ModelsState {
            tab: ModelsTab::default(),
            models: None,
            providers: None,
            search,
            query: String::new(),
            maker: None,
            show_older: false,
            scroll: ScrollHandle::new(),
            makers_scroll: ScrollHandle::new(),
            stacked_prices: false,
            _subscription: subscription,
        }
    }
}

impl Workspace {
    pub(super) fn open_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if !matches!(self.view, View::Models) {
            self.visit(Place::Models, cx);
        }
        self.reset_chat(cx);
        self.set_view(View::Models, cx);
        self.open_chat.edit_head(cx, |head| head.set_title("Models".into()));
        // The catalog comes with the model list; the Providers tab also reads the providers.
        account_gateway.list_models();
        account_gateway.list_providers();
        self.models_page.search.update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub(super) fn render_models(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.models_page;
        let stacked = state.stacked_prices;
        let view = cx.weak_entity();
        let models = state.models.as_deref().unwrap_or_default();
        let mut makers: Vec<&str> = Vec::new();
        for model in models {
            if !makers.contains(&model.maker.as_str()) {
                makers.push(&model.maker);
            }
        }
        let lines: Vec<(&str, bool)> = models
            .iter()
            .map(|model| (model.id.as_str(), model.supported && model.policy != Policy::Denied))
            .collect();
        let older = older_ids(&lines);
        let searching = !state.query.trim().is_empty();
        let shown: Vec<&CatalogModel> = models
            .iter()
            .filter(|model| state.maker.as_deref().is_none_or(|maker| model.maker == maker))
            .filter(|model| model.matches(&state.query))
            .collect();
        // A search finds older versions too; otherwise they wait behind "Show older".
        let folded = if searching || state.show_older {
            0
        } else {
            shown.iter().filter(|model| older.contains(&model.id)).count()
        };
        let rows: Vec<&CatalogModel> = shown
            .into_iter()
            .filter(|model| searching || state.show_older || !older.contains(&model.id))
            .collect();
        let groups = group_catalog(&rows);

        let chip = |id: SharedString, label: String, picked: bool| {
            let debug = id.clone();
            div()
                .id(id)
                .debug_selector(move || debug.to_string())
                .flex_none()
                .h(px(28.))
                .flex()
                .items_center()
                .px(px(10.))
                .rounded(px(6.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(picked, |chip| chip.bg(palette.selected).text_color(palette.strong))
                .when(!picked, |chip| {
                    chip.text_color(palette.muted)
                        .hover(|style| style.text_color(palette.strong))
                })
                .child(label)
        };
        // One line whatever the number of makers: it scrolls sideways, fading at its right edge, rather than wrapping
        // one maker onto a second line.
        let filters = h_flex()
            .id("models-makers")
            .debug_selector(|| "models-makers".into())
            .w_full()
            .min_w(px(0.))
            .overflow_x_scroll()
            .track_scroll(&state.makers_scroll)
            .p(px(2.))
            .gap(px(2.))
            .child(
                chip("models-maker-all".into(), "All".into(), state.maker.is_none()).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.models_page.maker = None;
                        cx.notify();
                    },
                )),
            )
            .children(makers.iter().map(|maker| {
                let pick = maker.to_string();
                chip(
                    SharedString::from(format!("models-maker-{maker}")),
                    maker_name(maker),
                    state.maker.as_deref() == Some(*maker),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.models_page.maker = Some(pick.clone());
                    cx.notify();
                }))
            }));
        let filters = div()
            .debug_selector(|| "models-filters".into())
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h(px(32.))
            .rounded(px(8.))
            .bg(palette.hover)
            .overflow_hidden()
            .child(filters)
            .child(
                // The strip clips to a rectangle, not to its rounded corners: the fade rounds its own.
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(24.))
                    .rounded_r(px(8.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(palette.hover.opacity(0.), 0.),
                        linear_color_stop(palette.hover, 1.),
                    )),
            );
        let search = h_flex()
            .debug_selector(|| "models-search".into())
            .flex_none()
            .w(px(220.))
            .max_w_full()
            .min_w(px(0.))
            .h(px(32.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(8.))
            .bg(palette.hover)
            .child(glyph(Lucide::Search, palette.faint))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(px(13.))
                    .child(Input::new(&state.search).appearance(false)),
            );

        let body: AnyElement = if state.models.is_none() {
            message("Reading the catalog…", "", palette).into_any_element()
        } else if models.is_empty() {
            message(
                "Couldn't read the catalog",
                "Gateway gave no models. Try again in a moment.",
                palette,
            )
            .into_any_element()
        } else if rows.is_empty() {
            message(
                &format!("Nothing matches “{}”", state.query.trim()),
                "Search looks at names, ids and makers.",
                palette,
            )
            .into_any_element()
        } else {
            let head = row_shape()
                .min_h(px(32.))
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.faint)
                .child(identity(
                    div()
                        .debug_selector(|| "models-heading".into())
                        .whitespace_nowrap()
                        .child("Model"),
                    div().child("ID"),
                ))
                .when(!stacked, |row| row.child(numbers(None, false, palette)));
            v_flex()
                .gap(px(2.))
                .when(!groups.comparisons.is_empty(), |list| list.child(head))
                .children(groups.comparisons.iter().map(|model| {
                    let mut sub = maker_name(&model.maker);
                    if !model.default_for.is_empty() {
                        sub = format!("{sub} · default for {}", model.default_for.join(", "));
                    }
                    row_shape()
                        .id(SharedString::from(format!("models-row-{}", model.id)))
                        .debug_selector(|| format!("models-row-{}", model.id))
                        .min_h(px(52.))
                        .py(px(6.))
                        .rounded(px(8.))
                        .text_size(px(13.))
                        .hover(|style| style.bg(palette.hover))
                        .when(!model.supported || model.policy == Policy::Denied, |row| {
                            row.opacity(0.6)
                        })
                        .child(identity(
                            v_flex()
                                .debug_selector(|| "models-identity".into())
                                .child(
                                    h_flex()
                                        .min_w(px(0.))
                                        .flex_wrap()
                                        .gap_x(px(8.))
                                        .when_some(
                                            provider_model_maker(Some(&model.id), Some(&model.maker)),
                                            |row, maker| row.child(maker_mark(&maker, 14., palette)),
                                        )
                                        .child(
                                            div()
                                                .flex_basis(px(130.))
                                                .flex_grow(1.)
                                                .min_w(px(0.))
                                                .debug_selector(|| "models-name".into())
                                                .text_color(palette.strong)
                                                .child(model.name.clone()),
                                        )
                                        .when_some(tag_list(model, palette), |row, tags| row.child(tags)),
                                )
                                .child(
                                    div()
                                        .debug_selector(|| format!("models-sub-{}", model.id))
                                        .text_size(px(12.))
                                        .text_color(palette.faint)
                                        .child(sub),
                                ),
                            div()
                                .debug_selector(|| "models-id".into())
                                .font_family("Geist Mono")
                                .text_size(px(12.))
                                .text_color(palette.muted)
                                .child(model.id.clone()),
                        ))
                        .child(numbers(Some(model), stacked, palette))
                }))
                .when(!groups.other.is_empty(), |list| {
                    list.child(
                        div()
                            .debug_selector(|| "models-other-section".into())
                            .mt(px(16.))
                            .text_size(px(13.))
                            .text_color(palette.muted)
                            .child("Other catalog entries without comparable chat prices"),
                    )
                    .children(groups.other.iter().map(|model| other_row(model, palette)))
                })
                .when(folded > 0 || (state.show_older && !searching), |list| {
                    let label = if state.show_older {
                        "Hide older models".to_string()
                    } else {
                        format!("Show {folded} older models")
                    };
                    list.child(
                        div()
                            .id("models-older")
                            .mt(px(10.))
                            .px(px(8.))
                            .text_size(px(13.))
                            .text_color(palette.muted)
                            .cursor_pointer()
                            .hover(|style| style.text_color(palette.strong))
                            .child(label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.models_page.show_older = !this.models_page.show_older;
                                cx.notify();
                            })),
                    )
                })
                .into_any_element()
        };
        let tabs = h_flex()
            .debug_selector(|| "models-tabs".into())
            .flex_none()
            .max_w_full()
            .flex_wrap()
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(8.))
            .bg(palette.hover)
            .children(
                [(ModelsTab::Catalog, "Catalog"), (ModelsTab::Providers, "Providers")].map(|(tab, label)| {
                    chip(
                        SharedString::from(format!("models-tab-{label}")),
                        label.into(),
                        state.tab == tab,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.models_page.tab = tab;
                        // The Providers tab asks again after a read that failed.
                        if tab == ModelsTab::Providers && matches!(this.models_page.providers, Some(Err(_))) {
                            if let Some(account) = this.account_gateway() {
                                account.list_providers();
                            }
                        }
                        cx.notify();
                    }))
                }),
            );
        let providers = state.tab == ModelsTab::Providers;
        let body: AnyElement = if !providers {
            body
        } else {
            match &state.providers {
                Some(Err(error)) => message("The providers could not be read", error, palette).into_any_element(),
                Some(Ok(providers)) if state.models.is_some() => {
                    super::models_providers::render(providers, models, palette).into_any_element()
                }
                _ => message("Reading the catalog…", "", palette).into_any_element(),
            }
        };
        let count = catalog_count(models, providers);
        let header = v_flex()
            .debug_selector(|| "models-header".into())
            .w_full()
            .gap(px(4.))
            .mb(px(18.))
            .child(
                div()
                    .debug_selector(|| "models-title".into())
                    .text_size(px(28.))
                    .line_height(px(34.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.strong)
                    .child("Models"),
            )
            .child(
                div()
                    .debug_selector(|| "models-count".into())
                    .text_size(px(13.))
                    .text_color(palette.faint)
                    .child(count),
            );
        let toolbar = h_flex()
            .debug_selector(|| "models-toolbar".into())
            .w_full()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.))
            .gap_y(px(8.))
            .mb(px(12.))
            .child(tabs)
            .when(!providers, |row| {
                row.child(
                    h_flex()
                        .flex_basis(px(220.))
                        .flex_grow(1.)
                        .min_w(px(0.))
                        .justify_end()
                        .child(search),
                )
            });
        // Measure the scroll viewport, not its content. A tracked scroller keeps its child bounds for itself.
        let pane = div()
            .size_full()
            .debug_selector(|| "models-pane".into())
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(viewport) = bounds.first() else { return };
                let width = viewport.size.width;
                let next = width < px(328.) || (stacked && width < px(332.));
                if next != stacked {
                    let view = view.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |workspace, cx| {
                            workspace.models_page.stacked_prices = next;
                            cx.notify();
                        });
                    });
                }
            });
        pane.child(
            div()
                .id("models")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&state.scroll)
                .child(
                    v_flex()
                        .w_full()
                        .max_w(px(MAX_WIDTH))
                        // Centred in the main area, as every page there.
                        .mx_auto()
                        .px(px(if stacked { 8. } else { 48. }))
                        .pt(px(28.))
                        .pb(px(40.))
                        .child(header)
                        .child(toolbar)
                        .when(!providers, |page| {
                            page.child(h_flex().w_full().mb(px(12.)).child(filters))
                        })
                        .child(body),
                ),
        )
    }
}

struct CatalogGroups<'a> {
    comparisons: Vec<&'a CatalogModel>,
    other: Vec<&'a CatalogModel>,
}

fn group_catalog<'a>(rows: &[&'a CatalogModel]) -> CatalogGroups<'a> {
    let (comparisons, other) = rows.iter().copied().partition(|model| model.comparison().is_some());
    CatalogGroups { comparisons, other }
}
fn model_tags(model: &CatalogModel) -> Vec<&'static str> {
    let mut tags = match model.comparison() {
        Some(_) => Vec::new(),
        None => match model.category {
            ModelCategory::SupportedChat => vec!["Price unavailable"],
            ModelCategory::NonChatService => vec!["Service"],
            ModelCategory::Upcoming => vec!["Coming soon"],
            ModelCategory::Unknown => vec!["Unknown"],
        },
    };
    if model.policy == Policy::Denied {
        tags.push("Off by policy");
    }
    tags
}
fn tag_list(model: &CatalogModel, palette: Palette) -> Option<Div> {
    let labels = model_tags(model);
    if labels.is_empty() {
        return None;
    }
    Some(
        div()
            .debug_selector(|| format!("models-status-{}", model.id))
            .flex_none()
            .max_w_full()
            .px(px(6.))
            .rounded(px(4.))
            .bg(palette.hover)
            .text_size(px(11.))
            .line_height(px(18.))
            .text_color(palette.muted)
            .child(
                div()
                    .debug_selector(|| format!("models-tags-{}", model.id))
                    .max_w_full()
                    .child(labels.join(" · ")),
            ),
    )
}
fn other_row(model: &CatalogModel, palette: Palette) -> Stateful<Div> {
    row_shape()
        .id(SharedString::from(format!("models-row-{}", model.id)))
        .debug_selector(|| format!("models-row-{}", model.id))
        .py(px(4.))
        .rounded(px(8.))
        .text_size(px(13.))
        .when(!model.supported || model.policy == Policy::Denied, |row| {
            row.opacity(0.6)
        })
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_x(px(8.))
                        .child(div().text_color(palette.strong).child(model.name.clone()))
                        .when_some(tag_list(model, palette), |row, tags| row.child(tags)),
                )
                .child(
                    div()
                        .debug_selector(|| "models-other-context".into())
                        .text_size(px(12.))
                        .text_color(palette.faint)
                        .child(format!(
                            "{} · {} · Context {}",
                            maker_name(&model.maker),
                            model.id,
                            format::context_window(model.context)
                        )),
                ),
        )
}
fn catalog_count(models: &[CatalogModel], providers: bool) -> String {
    if providers {
        return "Who serves each model, and how they charge.".to_string();
    }
    if models.is_empty() {
        return "Every model on Nexus Gateway, its price and whether you can use it.".to_string();
    }
    if models.iter().any(|model| model.policy == Policy::Unknown) {
        return format!("{} models. Prices are dollars per million tokens.", models.len());
    }
    let available = models
        .iter()
        .filter(|model| model.category == ModelCategory::SupportedChat && model.policy == Policy::Allowed)
        .count();
    format!(
        "{} models, {available} available to you. Prices are dollars per million tokens.",
        models.len()
    )
}

/// A row of the table: no rules between rows, a hover fill instead.
fn row_shape() -> Div {
    h_flex().w_full().flex_wrap().gap_x(px(12.)).gap_y(px(4.)).px(px(8.))
}

/// Stack the ID first. Move the numbers together below the name only when the name would get squeezed.
fn identity(name: Div, id: Div) -> Div {
    h_flex()
        .flex_basis(px(220.))
        .flex_grow(1.)
        .min_w(px(0.))
        .flex_wrap()
        .gap_x(px(12.))
        .child(name.flex_basis(px(220.)).flex_grow(1.).min_w(px(0.)))
        .child(id.w(px(260.)).max_w_full().flex_none())
}

fn numbers(model: Option<&CatalogModel>, stacked: bool, palette: Palette) -> Div {
    let cell = |id: &'static str, label: &'static str, text: Option<String>| {
        let heading = div()
            .debug_selector(|| format!("models-{id}-heading"))
            .text_size(px(11.))
            .text_color(palette.faint)
            .child(label);
        if !stacked {
            let Some(text) = text else {
                return heading.w(px(64.)).text_right();
            };
            return div()
                .debug_selector(|| format!("models-{id}"))
                .w(px(64.))
                .flex_none()
                .text_right()
                .child(text);
        }
        let heading = heading.max_w_full().min_w(px(0.));
        let Some(text) = text else {
            return heading;
        };
        let value = div()
            .debug_selector(|| format!("models-{id}"))
            .w(px(64.))
            .max_w_full()
            .min_w(px(0.))
            .flex_none()
            .text_right()
            .child(text);
        h_flex()
            .w_full()
            .flex_wrap()
            .gap_x(px(4.))
            .gap_y(px(2.))
            .child(heading)
            .child(value.ml_auto())
    };
    let group = if stacked {
        v_flex().w_full()
    } else {
        h_flex().gap_x(px(12.)).flex_none()
    };
    let rates = model.and_then(CatalogModel::comparison);
    group
        .child(cell(
            "input",
            "In/1M",
            model.map(|_| format::usd_per_million(rates.map(|(input, _)| input))),
        ))
        .child(cell(
            "output",
            "Out/1M",
            model.map(|_| format::usd_per_million(rates.map(|(_, output)| output))),
        ))
        .child(cell(
            "context",
            "Context",
            model.map(|m| format::context_window(m.context)),
        ))
}

fn message(title: &str, detail: &str, palette: Palette) -> Div {
    v_flex()
        .w_full()
        .items_center()
        .py(px(64.))
        .gap(px(6.))
        .child(
            div()
                .debug_selector(|| "models-message-title".into())
                .max_w_full()
                .min_w(px(0.))
                .line_clamp(2)
                .text_ellipsis()
                .text_center()
                .text_size(px(15.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.strong)
                .child(title.to_string()),
        )
        .when(!detail.is_empty(), |column| {
            column.child(
                div()
                    .w_full()
                    .max_w(px(420.))
                    .min_w(px(0.))
                    .text_center()
                    .text_size(px(13.))
                    .text_color(palette.faint)
                    .child(detail.to_string()),
            )
        })
}
