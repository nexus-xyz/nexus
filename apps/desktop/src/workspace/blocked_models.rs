//! The model panel's blocked models: Gateway's catalog lists a model the organization's policy turns off with
//! `allowed: false`. It stays listed, under the models that can be picked, with the organization's lock
//! (`setup::org_lock`). A model the organization hides is not in the catalog, so it is not listed. The rows sit past
//! the keyboard's rows: the arrows never land on a model that can't be picked.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use nexus_workbench::event::SessionAgent;

use super::model_menu::{maker_mark, provider_model_maker};
use super::new_code::agent_maker;
use crate::model::{AUTO, ModelChoice};
use crate::palette::Palette;
use crate::setup::Fixer;
use crate::setup::org_lock::{Item, org_lock};

/// The blocked models that match the panel's search, by name.
pub(super) fn blocked_models<'a>(models: &'a [ModelChoice], query: &str) -> Vec<&'a ModelChoice> {
    let query = query.trim().to_lowercase();
    let mut rows: Vec<_> = models
        .iter()
        .filter(|model| model.off && model.id != AUTO)
        .filter(|model| model.name.to_lowercase().contains(&query) || model.id.to_lowercase().contains(&query))
        .collect();
    rows.sort_by_key(|model| model.name.to_lowercase());
    rows
}

/// The blocked models' rows, after the panel's models: the mark, the name and the lock on a second line. `org` names
/// the organization in the request; `fixer` runs Request access, or the admin's link to the rule.
pub(super) fn render_blocked_models(
    models: &[ModelChoice],
    harness: Option<SessionAgent>,
    query: &str,
    org: &str,
    fixer: &Fixer,
    palette: Palette,
    cx: &App,
) -> Vec<AnyElement> {
    blocked_models(models, query)
        .into_iter()
        .map(|model| {
            let maker = harness.map_or_else(
                || provider_model_maker(Some(&model.id), Some(&model.maker)),
                |agent| Some(agent_maker(agent).into()),
            );
            let lock = org_lock(Item::Model, &model.id, &model.name, org);
            v_flex()
                .id(SharedString::from(format!("blocked-model-{}", model.id)))
                .flex_none()
                .px(px(8.))
                .py(px(4.))
                .gap(px(2.))
                .text_size(px(13.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .text_color(palette.muted)
                        .when_some(maker, |row, maker| {
                            row.child(div().opacity(0.6).child(maker_mark(&maker, 13., palette)))
                        })
                        .child(div().flex_1().min_w(px(0.)).truncate().child(model.name.clone())),
                )
                .child(div().pl(px(21.)).child(lock.render(fixer, palette, cx)))
                .into_any_element()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn model(id: &str, name: &str, off: bool) -> ModelChoice {
        ModelChoice {
            id: id.into(),
            name: name.into(),
            maker: "openai".into(),
            hint: None,
            usable: !off,
            off,
            output_usd: None,
        }
    }

    #[test]
    fn only_blocked_models_list_by_name_and_follow_the_search() {
        let models = [
            model("openai/gpt-6", "GPT-6", true),
            model("anthropic/opus", "Opus", false),
            model("openai/gpt-5", "GPT-5", true),
            model("x/coming", "Soon", false),
        ];
        let names = |query| {
            blocked_models(&models, query)
                .iter()
                .map(|model| model.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(""), ["GPT-5", "GPT-6"]);
        assert_eq!(names(" gpt-6 "), ["GPT-6"]);
        assert_eq!(names("OPENAI/"), ["GPT-5", "GPT-6"]);
        assert!(names("opus").is_empty(), "an allowed model is not locked");
    }
}
