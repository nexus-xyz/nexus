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
        let (Some(name), Some(cache), Some(coding)) = (model, &self.inner.agent_models, agent.coding()) else {
            return Ok(None);
        };
        let name = name.trim();
        if name.is_empty()
            || (coding.entry().billing.gateway.is_some() && nexus_client::agents::is_auto_name(Some(name)))
        {
            return Ok(None);
        }
        let Ok(entry) = cache.get(agent).await else {
            return Ok(None);
        };
        let Some(models) = entry.info.models.filter(|_| entry.discovered) else {
            return Ok(None);
        };
        let complete = nexus_local_agents::agents::local(coding).models_are_complete(entry.info.version.as_deref());
        match model_alias::resolve(&models, name) {
            Ok(id) => Ok(Some(id.into())),
            Err(UnknownModel::NoMatch(_)) if !complete => Ok(None),
            Err(error) => {
                let label = harness(agent).label();
                let (problem, ids) = match error {
                    UnknownModel::NoMatch(ids) => (format!("{label} has no model named {name:?}."), ids),
                    UnknownModel::Ambiguous(ids) => (format!("{name:?} matches several {label} models."), ids),
                };
                Err(model_refusal(agent, tool, &problem, ids))
            }
        }
    }
}

fn model_refusal(agent: SessionAgent, tool: &str, problem: &str, ids: Vec<&str>) -> OrchError {
    use std::fmt::Write as _;

    const MAX_SHOWN: usize = 10;
    let mut message = problem.to_string();
    if let Some((first, others)) = ids.split_first() {
        let _ = write!(
            message,
            " Call {tool} with agent {:?} and model {first:?}.",
            agent.as_str()
        );
        let shown = others.len().min(MAX_SHOWN - 1);
        if shown != 0 {
            let _ = write!(message, " Other IDs: {}", others[..shown].join(", "));
            let more = others.len() - shown;
            if more != 0 {
                let _ = write!(message, ", and {more} more");
            }
            message.push('.');
        }
    }
    let mut error = OrchError::new(OrchCode::UnknownModel, message);
    error.candidates = Some(ids.into_iter().map(String::from).collect());
    error
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_shows_ten_ids_and_keeps_every_candidate() {
        let ids: Vec<_> = (0..12).map(|number| format!("model-{number:02}")).collect();
        let refusal = model_refusal(
            SessionAgent::Antigravity,
            crate::orchestra::tools::START,
            "No model named neon.",
            ids.iter().map(String::as_str).collect(),
        );
        assert_eq!(refusal.candidates.as_ref(), Some(&ids));
        assert!(refusal.message.contains("model-09, and 2 more."));
        assert!(!refusal.message.contains("model-10"));
    }
}
