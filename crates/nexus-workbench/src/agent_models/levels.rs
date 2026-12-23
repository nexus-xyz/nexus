//! The reasoning levels a new session may pick on a model, for the desktop's menus and the start resolver.

use super::Model;
use crate::event::{Effort, SessionAgent};
use crate::harness::harness;

/// A model id without its maker's prefix (`anthropic/claude-opus-5-5` as `claude-opus-5-5`).
pub fn raw_id(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

/// Whether `model` is Auto: Gateway's router picks the model when the session starts.
pub fn is_auto(model: &str) -> bool {
    matches!(model, "auto" | "nexus/auto")
}

/// The catalog's entry for `selected`, by its id or the id it resolves to. For None, the Default entry, else the first:
/// Codex has no Default entry, and the composer names its first model.
pub fn entry<'a>(models: &'a [Model], selected: Option<&str>) -> Option<&'a Model> {
    let Some(id) = selected else {
        return models.iter().find(|model| model.id == "default").or(models.first());
    };
    let resolved = |same: &dyn Fn(&str) -> bool| models.iter().find(|m| m.resolved_id.as_deref().is_some_and(same));
    models
        .iter()
        .find(|model| model.id == id)
        .or_else(|| resolved(&|resolved| resolved == id))
        .or_else(|| models.iter().find(|model| raw_id(&model.id) == raw_id(id)))
        .or_else(|| resolved(&|resolved| raw_id(resolved) == raw_id(id)))
}

/// The levels `agent` takes on `selected` (None: its default model), lowest first. A model that no catalog lists has
/// the agent's usual ones, and Auto has none.
pub fn levels(agent: SessionAgent, models: &[Model], selected: Option<&str>) -> Vec<Effort> {
    let features = harness(agent).session_features();
    if selected.is_some_and(is_auto) || !features.effort_selection {
        return Vec::new();
    }
    let mut levels = match entry(models, selected) {
        Some(model) => {
            let advertised = model.efforts.iter().copied();
            advertised
                .filter(|level| features.accepts_advertised_effort(*level))
                .collect()
        }
        None => harness(agent).usual_efforts().to_vec(),
    };
    levels.sort();
    levels.dedup();
    levels
}
