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
                let (problem, ids) = match error {
                    UnknownModel::NoMatch(ids) => (format!("No model named {name:?}."), ids),
                    UnknownModel::Ambiguous(ids) => (format!("Choose a model ID for {name:?}."), ids),
                };
                Err(model_refusal(harness(agent).label(), &problem, ids))
            }
        }
    }
}

fn model_refusal(label: &str, problem: &str, ids: Vec<&str>) -> OrchError {
    const MAX_SHOWN: usize = 10;
    let shown = ids.len().min(MAX_SHOWN);
    let choices = ids[..shown].join(", ");
    let more = ids.len() - shown;
    let message = if more == 0 {
        format!("{problem} {label} offers {choices}.")
    } else {
        format!("{problem} {label} offers {choices}, and {more} more.")
    };
    let mut error = OrchError::new(OrchCode::UnknownModel, message);
    error.candidates = Some(ids.into_iter().map(String::from).collect());
    error
}
