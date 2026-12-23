//! Reasoning and speed choices shared by the new and open Code composers.
use nexus_session_types::picker_values::Values;
pub use nexus_workbench::agent_models::levels::{is_auto, raw_id};
use nexus_workbench::agent_models::{Model, levels};
use nexus_workbench::event::{Effort, ModelEfforts, SessionAgent, Via};

/// The reasoning levels (`contract.ts`'s `EFFORTS`), without the model's default.
pub const EFFORTS: [(Effort, &str); 9] = [
    (Effort::Disabled, "None"),
    (Effort::Minimal, "Minimal"),
    (Effort::Low, "Low"),
    (Effort::Medium, "Medium"),
    (Effort::High, "High"),
    (Effort::Xhigh, "XHigh"),
    (Effort::Max, "Max"),
    (Effort::Ultra, "Ultra"),
    (Effort::Persistent, "Persistent"),
];

/// Whether `selected` (None: what Default runs) has a fast speed in a session of `agent` paid `via`
/// (`driver::fast_allowed`). Claude Code reports no speeds, so its fast models are a list (`claude::supports_fast`);
/// Codex reports a `priority` tier per model.
pub fn has_fast(agent: SessionAgent, via: Via, models: &[Model], selected: Option<&str>) -> bool {
    if !nexus_workbench::driver::fast_allowed(agent, via) {
        return false;
    }
    let entry = levels::entry(models, selected);
    match agent {
        SessionAgent::Claude => [selected, entry.and_then(|entry| entry.resolved_id.as_deref())]
            .into_iter()
            .flatten()
            .any(nexus_workbench::claude::supports_fast),
        _ => entry.is_some_and(|entry| entry.fast),
    }
}

/// The levels `agent` takes on `selected`, with their names.
pub fn options(agent: SessionAgent, models: &[Model], selected: Option<&str>) -> Vec<(Effort, &'static str)> {
    labels(&levels::levels(agent, models, selected))
}

/// The current model's live levels only apply to the model that reported them.
pub fn session_options(
    agent: SessionAgent,
    models: &[Model],
    shown: &Values,
    reported: Option<&ModelEfforts>,
) -> Vec<(Effort, &'static str)> {
    let selected = shown.model.as_deref();
    if let Some(reported) = reported
        && !shown.waiting_model
        && selected.is_none_or(|id| reported.model == id)
    {
        return labels(&reported.levels);
    }
    options(agent, models, selected)
}

fn labels(levels: &[Effort]) -> Vec<(Effort, &'static str)> {
    EFFORTS
        .iter()
        .copied()
        .filter(|(effort, _)| levels.contains(effort))
        .collect()
}

#[derive(Clone, Copy)]
pub enum ModelEffort {
    Unlinked(Option<Effort>),
    Linked(Option<Effort>),
}

impl ModelEffort {
    pub fn for_session(parent: Option<&str>, shown: Option<Effort>) -> Self {
        if parent.is_some() {
            Self::Linked(shown)
        } else {
            Self::Unlinked(shown)
        }
    }
}

/// Keep a supported level or use Default. For a linked session with an explicit level, prefer the highest
/// supported level at or below it. If all listed levels are higher, let Workbench check the lowest one.
pub fn effort_after_model_change(
    agent: SessionAgent,
    models: &[Model],
    model: Option<&str>,
    selection: ModelEffort,
) -> Option<Effort> {
    let picked = match selection {
        ModelEffort::Unlinked(picked) | ModelEffort::Linked(picked) => picked?,
    };
    let options = options(agent, models, model);
    if options.iter().any(|(level, _)| *level == picked) {
        return Some(picked);
    }
    let ModelEffort::Linked(_) = selection else {
        return None;
    };
    options
        .iter()
        .map(|&(level, _)| level)
        .filter(|level| *level <= picked)
        .max()
        .or_else(|| options.into_iter().map(|(level, _)| level).min())
}

pub struct EffortState {
    pub confirmed: Option<Effort>,
    pub shown: Option<Effort>,
}

/// Reapply explicit levels after selecting the model. Reset if either the saved or the pending choice is explicit.
pub fn model_effort_update(next: Option<Effort>, current: EffortState) -> Option<Option<Effort>> {
    (next.is_some() || current.confirmed.is_some() || current.shown.is_some()).then_some(next)
}

#[cfg(test)]
#[path = "effort_model_tests.rs"]
mod effort_model_tests;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn model(id: &str, efforts: &[Effort]) -> Model {
        Model {
            id: id.into(),
            name: id.into(),
            efforts: efforts.to_vec(),
            synthetic_default: false,
            resolved_id: None,
            fast: false,
        }
    }

    #[cfg(feature = "vibe")]
    #[test]
    fn live_levels_follow_the_confirmed_model_and_an_empty_report_clears_them() {
        use nexus_workbench::event::{Pending, PermissionMode};

        let agent = SessionAgent::Vibe;
        let models = [model("planned", &[Effort::High])];
        let mut reported = ModelEfforts {
            model: "running".into(),
            levels: vec![Effort::Low],
        };
        let active = Values::with_pending(Some("running"), None, PermissionMode::Default, None);
        assert_eq!(
            session_options(agent, &models, &active, Some(&reported)),
            [(Effort::Low, "Low")]
        );

        let pending = Pending {
            model: Some(Some("planned".into())),
            ..Pending::default()
        };
        let choosing = Values::with_pending(Some("running"), None, PermissionMode::Default, Some(&pending));
        assert_eq!(
            session_options(agent, &models, &choosing, Some(&reported)),
            [(Effort::High, "High")]
        );

        let picked = Values::with_pending(Some("planned"), None, PermissionMode::Default, None);
        assert_eq!(
            session_options(agent, &models, &picked, Some(&reported)),
            [(Effort::High, "High")]
        );
        reported.model = "planned".into();
        reported.levels.clear();
        assert!(session_options(agent, &models, &picked, Some(&reported)).is_empty());
        assert_eq!(
            session_options(agent, &models, &picked, None),
            options(agent, &models, Some("planned"))
        );
    }

    #[test]
    fn codex_default_exposes_the_displayed_models_efforts() {
        let models = [model("gpt-6.1", &[Effort::Low, Effort::Ultra])];
        assert_eq!(
            options(SessionAgent::Codex, &models, None),
            [(Effort::Low, "Low"), (Effort::Ultra, "Ultra")]
        );
        assert_eq!(
            options(SessionAgent::Codex, &models, Some("openai/gpt-6.1")),
            options(SessionAgent::Codex, &models, None)
        );
    }

    #[test]
    fn a_known_model_without_reasoning_does_not_inherit_other_models_efforts() {
        let models = [model("reasoner", &[Effort::High]), model("plain", &[])];
        assert!(options(SessionAgent::Codex, &models, Some("plain")).is_empty());
        assert!(!options(SessionAgent::Codex, &[], None).is_empty());
        assert!(options(SessionAgent::Nexus, &[], None).is_empty());
        // agy's thinking levels, and no other.
        assert_eq!(
            options(SessionAgent::Antigravity, &[], None)
                .into_iter()
                .map(|(effort, _)| effort)
                .collect::<Vec<_>>(),
            [Effort::Low, Effort::Medium, Effort::High]
        );
    }

    #[test]
    fn fast_is_claudes_listed_models_and_codexs_priority_tier_on_its_plan() {
        let mut sol = model("gpt-6-sol", &[]);
        sol.fast = true;
        let codex = [sol, model("gpt-6-mini", &[])];
        let plan = Via::Subscription;
        assert!(has_fast(SessionAgent::Codex, plan, &codex, Some("gpt-6-sol")));
        assert!(
            has_fast(SessionAgent::Codex, plan, &codex, None),
            "Default is the first model"
        );
        assert!(
            !has_fast(SessionAgent::Codex, plan, &codex, Some("gpt-6-mini")),
            "no priority tier"
        );
        assert!(
            !has_fast(SessionAgent::Codex, Via::Nexus, &codex, Some("gpt-6-sol")),
            "Gateway has no price for the tier"
        );

        let mut default = model("default", &[]);
        default.resolved_id = Some("claude-opus-5-5".into());
        let mut opus = model("opus", &[]);
        opus.resolved_id = Some("claude-opus-5-5".into());
        let claude = [default, opus, model("haiku", &[])];
        for via in [Via::Nexus, Via::Subscription] {
            assert!(has_fast(SessionAgent::Claude, via, &claude, None));
            assert!(
                has_fast(SessionAgent::Claude, via, &claude, Some("opus")),
                "an alias, by what it resolves to"
            );
            assert!(has_fast(
                SessionAgent::Claude,
                via,
                &claude,
                Some("anthropic/claude-opus-5.5")
            ));
            assert!(!has_fast(SessionAgent::Claude, via, &claude, Some("haiku")));
        }
    }

    #[test]
    fn default_entries_and_resolved_aliases_keep_their_reported_levels() {
        let mut default = model("default", &[Effort::Medium]);
        default.resolved_id = Some("resolved-model".into());
        let models = [model("first", &[Effort::Low]), default];
        assert_eq!(
            options(SessionAgent::Claude, &models, None),
            [(Effort::Medium, "Medium")]
        );
        assert_eq!(
            options(SessionAgent::Claude, &models, Some("maker/resolved-model")),
            [(Effort::Medium, "Medium")]
        );
    }
}
