//! The installed agents' model catalogs. Discovery sends no user prompt or inference request.

mod cache;

use std::path::Path;

use crate::Workbench;
use crate::api::AgentInfo;
use crate::event::SessionAgent;
use crate::harness::harness;
use crate::linked::{OrchCode, OrchError};
pub(crate) use cache::Cache;
use nexus_local_agents::model_alias::{self, UnknownModel};
pub use nexus_local_agents::models::Model;

pub async fn discover(agent: &AgentInfo, path: &str) -> Option<Vec<Model>> {
    let program = Path::new(agent.path.as_deref()?);
    nexus_local_agents::agents::local(agent.agent.coding()?)
        .models(program, path, agent.version.as_deref(), None)
        .await
}

impl Workbench {
    /// Resolve an explicit model against the agent's choices. Pass the supplied name through if the list is
    /// unavailable, empty, or incomplete and lacks a match, so the agent can accept IDs the picker does not list.
    pub(crate) async fn resolve_linked_model(
        &self,
        agent: SessionAgent,
        model: Option<&str>,
        tool: &str,
    ) -> Result<Option<String>, OrchError> {
        let Some(name) = model.map(str::trim).filter(|name| !name.is_empty()) else {
            return Ok(None);
        };
        let unchanged = || Ok(Some(name.to_string()));
        let (Some(cache), Some(coding)) = (&self.inner.agent_models, agent.coding()) else {
            return unchanged();
        };
        if coding.entry().billing.gateway.is_some() && nexus_client::agents::is_auto_name(Some(name)) {
            return unchanged();
        }
        let Ok(mut entry) = cache.get(agent).await else {
            return unchanged();
        };
        let mut can_refresh = true;
        loop {
            let Some(models) = entry.info.models.as_deref().filter(|models| !models.is_empty()) else {
                return unchanged();
            };
            let complete = nexus_local_agents::agents::local(coding).models_are_complete(entry.info.version.as_deref());
            // No `if let` guard: the workspace's rust-version is 1.94, and the CLI and host releases build on it.
            let refreshed = match model_alias::resolve(models, name, complete) {
                Ok(id) => return Ok(Some(id.to_string())),
                Err(UnknownModel::NoMatch(_)) if !complete => return unchanged(),
                Err(error @ UnknownModel::NoMatch(_)) if can_refresh => {
                    match cache.refresh_unknown(agent, &entry).await {
                        Some(refreshed) => refreshed,
                        None => return Err(model_refusal(agent, tool, name, error)),
                    }
                }
                Err(error) => return Err(model_refusal(agent, tool, name, error)),
            };
            entry = refreshed;
            can_refresh = false;
        }
    }
}

fn model_refusal(agent: SessionAgent, tool: &str, name: &str, error: UnknownModel<'_>) -> OrchError {
    const MAX_SHOWN: usize = 10;
    let label = harness(agent).label();
    let (problem, ids) = match error {
        UnknownModel::NoMatch(ids) => (format!("{label} has no model named {name:?}. Available models"), ids),
        UnknownModel::Ambiguous(ids) => (format!("{name:?} matches several {label} models"), ids),
    };
    let shown = ids.len().min(MAX_SHOWN);
    let choices = ids[..shown].join(", ");
    let more = ids.len() - shown;
    let remaining = if more == 0 {
        String::new()
    } else {
        format!(", and {more} more")
    };
    let message = format!(
        "{problem}: {choices}{remaining}. Call {tool} with agent {:?} and one of these as model.",
        agent.as_str()
    );
    let mut error = OrchError::new(OrchCode::UnknownModel, message);
    error.candidates = Some(ids.into_iter().map(String::from).collect());
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_refusal_leaves_the_model_choice_to_the_caller() {
        let refusal = model_refusal(
            SessionAgent::Antigravity,
            crate::orchestra::tools::START,
            "neon",
            UnknownModel::Ambiguous(vec!["gemini-4-neon", "gemini-pro-orchestrator-neon"]),
        );
        assert_eq!(
            refusal.message,
            "\"neon\" matches several Antigravity models: gemini-4-neon, gemini-pro-orchestrator-neon. \
             Call start_session with agent \"antigravity\" and one of these as model."
        );
    }

    #[test]
    fn unknown_name_refusal_shows_ten_ids_and_keeps_every_candidate() {
        let ids: Vec<_> = (0..12).map(|number| format!("model-{number:02}")).collect();
        let refusal = model_refusal(
            SessionAgent::Antigravity,
            crate::orchestra::tools::START,
            "neon",
            UnknownModel::NoMatch(ids.iter().map(String::as_str).collect()),
        );
        assert_eq!(refusal.candidates.as_ref(), Some(&ids));
        assert_eq!(
            refusal.message,
            "Antigravity has no model named \"neon\". Available models: model-00, model-01, model-02, model-03, \
             model-04, model-05, model-06, model-07, model-08, model-09, and 2 more. \
             Call start_session with agent \"antigravity\" and one of these as model."
        );
    }
}
