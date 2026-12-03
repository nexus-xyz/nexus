//! What the model picker (`new_code.rs`'s model panel, the only one) shares with the rest of the app: its search and
//! cursor across catalog refreshes, the models a picker lists beside an agent's Default row, the list's foot fade
//! and the makers' marks.

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Workspace;
use super::overlay::OverlaySlot;
use crate::model::maker_name;
use crate::palette::Palette;

/// The model panel's search, whether it browses every model (All models), the row under the cursor and the list's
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
        super::picker_navigation::clear_search(
            &mut self.composer.picker.query,
            &self.composer.picker.search,
            window,
            cx,
        );
        self.composer.picker.cursor = 0;
        self.composer.picker.cursor_on_open = false;
        self.composer.picker.visible_rows.clear();
        self.composer.picker.scroll.set_offset(point(px(0.), px(0.)));
        self.reveal_model_cursor();
    }

    pub(super) fn reveal_model_cursor(&self) {
        self.composer.picker.scroll.scroll_to_item(self.composer.picker.cursor);
    }

    /// Keep the active identity through asynchronous catalog changes and Favorites edits.
    pub(super) fn sync_model_rows(&mut self) {
        let keys: Vec<String> = if self.overlay.launch_menu() == Some(super::new_code::LaunchMenu::Model)
            || self.dock_menu_is(super::code_dock::Menu::Model)
        {
            self.launch_rows()
                .iter()
                .map(|row| {
                    format!(
                        "code:{}:{}",
                        row.agent.as_str(),
                        row.model.as_deref().unwrap_or("<default>")
                    )
                })
                .chain(self.launch_panel().calm.then(|| "all-models".to_string()))
                .chain(self.missing_panel_rows().into_iter().map(|row| row.key()))
                .collect()
        } else {
            self.composer.picker.visible_rows.clear();
            return;
        };
        if keys != self.composer.picker.visible_rows {
            self.composer.picker.cursor = super::picker_navigation::reconcile(
                self.composer.picker.cursor,
                &self.composer.picker.visible_rows,
                &keys,
            );
            if self.composer.picker.cursor_on_open && !keys.is_empty() {
                let (agent, model) = self.picked_pair();
                let model = self.listed_pick(agent, model.as_deref());
                let picked = format!("code:{}:{}", agent.as_str(), model.as_deref().unwrap_or("<default>"));
                self.composer.picker.cursor = keys.iter().position(|key| key == &picked).unwrap_or(0);
                self.composer.picker.cursor_on_open = false;
            }
            self.composer.picker.visible_rows = keys;
            self.reveal_model_cursor();
        }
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

/// A maker's mark (`ModelLogo`): its icon in its brand colour, or in the strongest ink for the black-and-white marks;
/// a neutral initial chip where the app carries no mark (xAI).
pub(super) fn maker_mark(maker: &str, size: f32, palette: Palette) -> AnyElement {
    // Nexus's mark is the app icon's spiral without its tile, in the theme's ink.
    if maker == "nexus" {
        return svg()
            .path(crate::assets::APP_MARK)
            .size(px(size))
            .flex_none()
            .text_color(palette.foreground)
            .into_any_element();
    }
    match crate::assets::mark(maker) {
        Some(path) => svg()
            .path(path)
            .size(px(size))
            .flex_none()
            .text_color(crate::assets::mark_color(maker).unwrap_or(palette.strong))
            .into_any_element(),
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
            .child(
                maker_name(maker)
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string(),
            )
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::listed_models;

    #[test]
    fn a_picker_lists_the_default_model_once() {
        let model = |id: &str, name: &str, resolved: Option<&str>| nexus_workbench::agent_models::Model {
            id: id.into(),
            name: name.into(),
            efforts: Vec::new(),
            resolved_id: resolved.map(Into::into),
            fast: false,
        };
        let models = vec![
            model("default", "Default (recommended)", Some("claude-opus-5-5")),
            model("opus", "Opus 5.5", Some("claude-opus-5-5")),
            model("claude-opus-5-5[1m]", "Opus 5.5 (1M)", None),
            model("sonnet", "Sonnet 5.5", Some("claude-sonnet-5-5")),
        ];
        let ids: Vec<String> = listed_models(&models).into_iter().map(|model| model.id).collect();
        assert_eq!(ids, ["claude-opus-5-5[1m]", "sonnet"]);
        // Without a resolved default, nothing but the default entry is dropped.
        let ids: Vec<String> = listed_models(&models[1..]).into_iter().map(|model| model.id).collect();
        assert_eq!(ids.len(), 3);
    }
}
