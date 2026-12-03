//! The installed agents' model catalogs. Discovery sends no user prompt or inference request.

use std::path::Path;
use std::time::Duration;

use crate::Workbench;
use crate::api::AgentInfo;
use crate::event::{Effort, SessionAgent};
use crate::harness::harness;
use crate::linked::{OrchCode, OrchError};
use nexus_local_agents::model_alias::{self, UnknownModel};
pub use nexus_local_agents::models::Model;

pub async fn discover(agent: &AgentInfo, path: &str) -> Option<Vec<Model>> {
    let program = Path::new(agent.path.as_deref()?);
    nexus_local_agents::agents::local(agent.agent.coding()?)
        .models(program, path, agent.version.as_deref(), None)
        .await
}

impl Workbench {
    /// Resolve an explicit model against the agent's own choices. Pass the name through when discovery is unavailable
    /// so an older or signed-out agent can still handle it at launch.
    pub(crate) async fn resolve_linked_model(
        &self,
        agent: SessionAgent,
        model: &mut Option<String>,
    ) -> Result<Option<Effort>, OrchError> {
        let (Some(name), Some(machine), Some(coding)) = (model.as_deref(), self.inner.machine.get(), agent.coding())
        else {
            return Ok(None);
        };
        let name = name.trim();
        if name.is_empty()
            || (coding.entry().billing.gateway.is_some() && nexus_client::agents::is_auto_name(Some(name)))
        {
            return Ok(None);
        }
        let models = tokio::time::timeout(Duration::from_secs(20), async {
            let machine_for_probe = machine.clone();
            let (info, path) =
                tokio::task::spawn_blocking(move || (machine_for_probe.agent(agent), machine_for_probe.tool_path()))
                    .await
                    .ok()?;
            machine.discover_models(&info, &path).await
        })
        .await
        .ok()
        .flatten();
        let Some(models) = models else {
            return Ok(None);
        };
        match model_alias::resolve(&models, name) {
            Ok((id, effort)) => {
                *model = Some(id.to_string());
                Ok(effort)
            }
            Err(error) => {
                let label = harness(agent).label();
                let (problem, ids) = match error {
                    UnknownModel::NoMatch(ids) => (format!("No model named {name:?}."), ids),
                    UnknownModel::Ambiguous(ids) => (format!("Choose a model id for {name:?}."), ids),
                };
                let message = if ids.is_empty() {
                    format!("{problem} {label} offers no models.")
                } else {
                    format!("{problem} {label} offers: {}.", ids.join(", "))
                };
                let mut error = OrchError::new(OrchCode::UnknownModel, message);
                error.candidates = Some(ids.into_iter().map(String::from).collect());
                Err(error)
            }
        }
    }
}
