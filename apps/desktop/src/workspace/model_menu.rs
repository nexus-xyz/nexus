//! Model picker state, model list helpers, and model and agent marks.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::overlay::OverlaySlot;
use nexus_workbench::event::SessionAgent;

use super::new_code::agent_maker;
use crate::catalog::{CatalogProvider, key_access::KeyRequirement, parse_providers};
use crate::model::{AUTO, maker_name, provider_of};
use crate::palette::Palette;

/// How far past the screen the model list lays its rows out, so a fast scroll shows no gap.
const OVERDRAW: f32 = 400.;
/// The height a row is taken to have until the list measures it: a row and the 1px under it. Without it an unmeasured
/// row counts as 0px, and the list cannot scroll the cursor's row into view.
const ROW_HINT: f32 = 29.;

/// The model panel's search, whether it browses every model (More models), the row under the cursor and the list's
/// places. The composer holds it (`ComposerState::picker`).
pub(super) struct ModelPicker {
    pub(super) search: Entity<gpui_kit::component::input::InputState>,
    pub(super) query: String,
    pub(super) browse: bool,
    pub(super) cursor: usize,
    pub(super) cursor_on_open: bool,
    /// The row whose Who pays select is open; `None` when it is closed.
    pub(super) who_pays_open: Option<super::new_code::LaunchRow>,
    pub(super) visible_rows: Vec<String>,
    pub(super) provider_access: ProviderAccess,
    /// The list lays out and builds only the rows near the screen.
    pub(super) list: ListState,
    /// The width the list last gave its unmeasured rows the hint's height for.
    hinted: std::cell::Cell<Option<Pixels>>,
}

#[derive(Default)]
pub(super) struct ProviderAccess {
    team: Option<String>,
    pub(super) providers: Vec<CatalogProvider>,
    _read: Option<Task<()>>,
}

impl Workspace {
    fn provider_access_team(&self, cx: &App) -> Option<String> {
        if self.chat_picker() {
            self.pending_chat_choices(self.choices.session_web_search, cx).0.team
        } else {
            None
        }
    }

    pub(super) fn refresh_provider_access(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account_gateway() else {
            return;
        };
        let team = self.provider_access_team(cx);
        let request = account.provider_access(team.clone());
        let read = cx.spawn(async move |this, cx| {
            let result = request.await;
            if let Err(error) = this.update(cx, |this, cx| {
                if account.current() {
                    this.composer.edit(cx, |composer, _| {
                        let access = &mut composer.picker.provider_access;
                        if let Ok(page) = result {
                            access.providers = parse_providers(&page);
                        }
                    });
                    cx.notify();
                }
            }) {
                eprintln!("nexus-desktop-gpui: provider access: {error}");
            }
        });
        self.composer.edit(cx, |composer, _| {
            let access = &mut composer.picker.provider_access;
            if access.team != team {
                access.providers.clear();
            }
            access.team = team;
            access._read = Some(read);
        });
    }

    pub(super) fn model_key_requirement<'a>(&self, model: &str, cx: &'a App) -> Option<(&'a str, KeyRequirement)> {
        let access = &self.composer.state(cx).picker.provider_access;
        if access.team != self.provider_access_team(cx) {
            return None;
        }
        let route = self
            .models_page
            .models
            .as_ref()?
            .iter()
            .find(|entry| entry.id == model)?;
        let serving = route.provider.as_deref()?;
        let provider = access.providers.iter().find(|provider| provider.id == serving)?;
        Some((&provider.name, provider.key_access.requirement()?))
    }

    pub(super) fn row_key_requirement<'a>(
        &self,
        row: &super::new_code::LaunchRow,
        source: super::code_picker::Source,
        cx: &'a App,
    ) -> Option<(&'a str, KeyRequirement)> {
        use super::code_picker::Source;
        let gateway = source == Source::Gateway
            || (self.opencode_sets() == super::opencode_rows::RowSets::Route && self.opencode_on_gateway(row.agent));
        if gateway {
            self.model_key_requirement(row.model.as_deref()?, cx)
        } else {
            None
        }
    }

    pub(super) fn check_chat_model_key(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((name, requirement)) = self
            .model
            .as_ref()
            .and_then(|model| self.model_key_requirement(&model.id, cx))
        else {
            return true;
        };
        let note = format!("{}. {}", requirement.label(name), requirement.reason());
        self.refresh_provider_access(cx);
        self.composer.edit(cx, |composer, _| composer.note = Some(note.into()));
        cx.notify();
        false
    }
}

impl ModelPicker {
    pub(super) fn new(search: Entity<gpui_kit::component::input::InputState>) -> Self {
        ModelPicker {
            search,
            query: String::new(),
            browse: false,
            cursor: 0,
            cursor_on_open: false,
            who_pays_open: None,
            visible_rows: Vec::new(),
            provider_access: ProviderAccess::default(),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            hinted: std::cell::Cell::new(None),
        }
    }

    /// Show the list from its first row, as a new search does.
    pub(super) fn to_top(&self) {
        self.list.scroll_to(ListOffset::default());
    }

    /// Keep the list's places in step with the items it draws: its count, and the height its unmeasured rows are taken
    /// to have. The list drops every height hint on its first layout and whenever its width changes, so the hint is
    /// given again then. Without it an unmeasured row counts as 0px, and a row far below the screen cannot be
    /// scrolled into view.
    pub(super) fn sync(&self, items: usize) {
        if self.list.item_count() != items {
            self.list.reset(items);
            self.hinted.set(None);
        }
        let width = self.list.viewport_bounds().size.width;
        if width > px(0.) && self.hinted.get() != Some(width) {
            self.list.clone().with_uniform_item_height(px(ROW_HINT));
            self.hinted.set(Some(width));
        }
    }
}

impl Workspace {
    /// Empty the search and show the list from the top.
    pub(super) fn reset_model_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.composer.state(cx).picker.search.clone();
        let mut query = self
            .composer
            .edit(cx, |composer, _| std::mem::take(&mut composer.picker.query));
        super::picker_navigation::clear_search(&mut query, &search, window, cx);
        self.composer.edit(cx, |composer, _| {
            composer.picker.query = query;
            composer.picker.cursor = 0;
            composer.picker.cursor_on_open = false;
            composer.picker.visible_rows.clear();
            composer.picker.to_top();
        });
        self.reveal_model_cursor(cx);
    }

    /// Scroll the list to the item that shows the cursor's row.
    pub(super) fn reveal_model_cursor(&self, cx: &App) {
        let launch = self.launch_list(cx);
        let picker = &self.composer.state(cx).picker;
        picker.sync(launch.items_len());
        let Some(item) = launch.item_of_cursor(picker.cursor) else {
            return;
        };
        picker.list.scroll_to_reveal_item(item);
    }

    /// Keep the active identity through asynchronous catalog changes and Favorites edits. The open model menu calls it
    /// as it draws, before it reads the rows (`render_launch_model_menu`), and the menu's keys before they move.
    pub(super) fn sync_model_rows(&self, cx: &mut App) {
        let keys: Vec<String> = if self.overlay.launch_menu() == Some(super::new_code::LaunchMenu::Model)
            || self.dock_menu_is(super::code_dock::Menu::Model)
        {
            self.launch_rows(cx)
                .iter()
                .map(|row| {
                    format!(
                        "code:{}:{}",
                        row.agent.as_str(),
                        row.model.as_deref().unwrap_or("<default>")
                    )
                })
                .chain(self.launch_panel(cx).calm.then(|| "all-models".to_string()))
                .chain(self.missing_panel_rows(cx).into_iter().map(|row| row.key()))
                .collect()
        } else {
            self.composer
                .edit(cx, |composer, _| composer.picker.visible_rows.clear());
            return;
        };
        if keys == self.composer.state(cx).picker.visible_rows {
            return;
        }
        let picked = self.composer.state(cx).picker.cursor_on_open.then(|| {
            let (agent, model) = self.picked_pair();
            let model = self.listed_pick(agent, model.as_deref());
            format!("code:{}:{}", agent.as_str(), model.as_deref().unwrap_or("<default>"))
        });
        self.composer.edit(cx, |composer, _| {
            let picker = &mut composer.picker;
            picker.cursor = super::picker_navigation::reconcile(picker.cursor, &picker.visible_rows, &keys);
            if let Some(picked) = picked.filter(|_| !keys.is_empty()) {
                picker.cursor = keys.iter().position(|key| key == &picked).unwrap_or(0);
                picker.cursor_on_open = false;
            }
            picker.visible_rows = keys;
        });
        self.reveal_model_cursor(cx);
    }
}

/// The models a picker lists beside its "Default" row: the agent's own, without its default entry and without the
/// model that entry runs, which the "Default" row already names ("Opus 5.5 · Default"). Claude Code reports Opus both
/// as its default and as itself; listing both shows "Opus 5.5" twice.
pub(super) fn listed_models(
    models: &[nexus_workbench::agent_models::Model],
) -> Vec<nexus_workbench::agent_models::Model> {
    // "anthropic/claude-opus-5-5" and "claude-opus-5-5-20261101" are the same model; "claude-opus-5-5[1m]" isn't.
    let raw = |id: &str| crate::code::model_label(id.rsplit('/').next().unwrap_or(id));
    let runs = models
        .iter()
        .find(|model| crate::code::is_default_entry(model))
        .and_then(|model| model.resolved_id.as_deref())
        .map(raw);
    models
        .iter()
        .filter(|model| !crate::code::is_default_entry(model))
        .filter(|model| {
            runs.as_ref().is_none_or(|runs| {
                ![Some(model.id.as_str()), model.resolved_id.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|id| raw(id) == *runs)
            })
        })
        .cloned()
        .collect()
}

/// A 16px fade into the menu's fill at the foot of a scrolling list, so a row the edge cuts reads as "more below"
/// rather than as clipped.
pub(super) fn bottom_fade(color: Hsla) -> impl IntoElement {
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(px(16.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(color.opacity(0.), 0.),
            linear_color_stop(color, 1.),
        ))
}

/// Every model in a harness takes the agent's mark.
pub(super) fn harness_mark(agent: SessionAgent) -> &'static str {
    agent_maker(agent)
}

/// The mark for a raw provider model, or None when its maker is unknown.
pub(super) fn provider_model_maker(model: Option<&str>, catalog_maker: Option<&str>) -> Option<String> {
    use crate::assets::has_mark;

    let model = match model {
        None | Some(AUTO | super::code_picker::AUTO) => return Some("nexus".into()),
        Some(model) => model,
    };
    let catalog_maker = catalog_maker.filter(|maker| !maker.trim().is_empty());
    catalog_maker
        .filter(|maker| has_mark(maker))
        .or_else(|| maker_of(model))
        .map(str::to_owned)
        .or_else(|| provider_of(model).filter(|maker| has_mark(maker)))
        .or_else(|| {
            let (route, _) = model.rsplit_once('/')?;
            let (_, maker) = route.rsplit_once('/')?;
            let maker = maker.to_ascii_lowercase();
            has_mark(&maker).then_some(maker)
        })
        .or_else(|| catalog_maker.map(str::to_owned))
}

/// Which maker's mark a model ID carries.
fn maker_of(model: &str) -> Option<&'static str> {
    let model = model.to_ascii_lowercase();
    if model.starts_with("xai/") {
        return Some("xai");
    }
    let model = model.rsplit('/').next().unwrap_or(&model);
    if model.starts_with("claude") || ["opus", "sonnet", "haiku"].iter().any(|name| model.starts_with(name)) {
        Some("anthropic")
    } else if model.starts_with("gpt") || model.contains("codex") || model.starts_with("o3") || model.starts_with("o4")
    {
        Some("openai")
    } else if model.starts_with("gemini") {
        Some("google")
    } else if model.starts_with("grok") {
        Some("xai")
    } else {
        None
    }
}

/// Draws a brand mark, or a neutral chip when the key has no artwork.
pub(super) fn maker_mark(maker: &str, size: f32, palette: Palette) -> AnyElement {
    match crate::assets::mark(maker, palette.dark) {
        Some(crate::assets::Mark::Colored { path, inset }) => {
            super::logo::colored_mark(path, size, inset).into_any_element()
        }
        Some(crate::assets::Mark::Tinted(path)) => {
            let ink = if maker == "nexus" {
                palette.foreground
            } else if path.as_ref() == crate::assets::MARK_STAND_IN {
                palette.strong
            } else {
                crate::assets::mark_color(maker).unwrap_or(palette.strong)
            };
            svg()
                .path(path)
                .size(px(size))
                .flex_none()
                .text_color(ink)
                .into_any_element()
        }
        None => div()
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(3.))
            .bg(palette.selected)
            .text_size(px((size * 0.64).round()))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.muted)
            .child(maker_initial(maker))
            .into_any_element(),
    }
}

fn maker_initial(maker: &str) -> String {
    maker_name(maker).chars().take(1).flat_map(char::to_uppercase).collect()
}

#[cfg(test)]
#[path = "model_menu_tests.rs"]
mod tests;
