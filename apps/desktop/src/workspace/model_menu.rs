//! Model picker state, model list helpers, and model and agent marks.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::overlay::OverlaySlot;
use nexus_workbench::event::SessionAgent;

use super::new_code::agent_maker;
use crate::model::{AUTO, maker_name, provider_of};
use crate::palette::Palette;

/// The model panel's search, whether it browses every model (More models), the row under the cursor and the list's
/// scroll. The composer holds it (`ComposerState::picker`).
pub(super) struct ModelPicker {
    pub(super) search: Entity<gpui_kit::component::input::InputState>,
    pub(super) query: String,
    pub(super) browse: bool,
    pub(super) cursor: usize,
    pub(super) cursor_on_open: bool,
    /// The row whose Who pays select is open; `None` when it is closed.
    pub(super) who_pays_open: Option<super::new_code::LaunchRow>,
    pub(super) visible_rows: Vec<String>,
    pub(super) scroll: ScrollHandle,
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
            scroll: ScrollHandle::new(),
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
            composer.picker.scroll.set_offset(point(px(0.), px(0.)));
        });
        self.reveal_model_cursor(cx);
    }

    pub(super) fn reveal_model_cursor(&self, cx: &App) {
        let picker = &self.composer.state(cx).picker;
        picker.scroll.scroll_to_item(picker.cursor);
    }

    /// Keep the active identity through asynchronous catalog changes and Favorites edits.
    pub(super) fn sync_model_rows(&mut self, cx: &mut App) {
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
pub(super) fn harness_model_maker(agent: SessionAgent, _model: Option<&str>) -> &'static str {
    agent_maker(agent)
}

/// Choose the mark for a row shared by harness and direct Gateway pickers.
pub(super) fn model_row_maker(
    harness: Option<SessionAgent>,
    model: Option<&str>,
    catalog_maker: Option<&str>,
) -> Option<String> {
    match harness {
        Some(agent) => Some(harness_model_maker(agent, model).into()),
        None => provider_model_maker(model, catalog_maker),
    }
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
        Some(crate::assets::Mark::Colored(path)) => super::logo::colored_mark(path, size).into_any_element(),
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
