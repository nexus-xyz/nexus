//! OpenCode's rows in the model panel. On its own providers OpenCode lists their models, as its model discovery reads
//! them. On Gateway it runs only Gateway's models (its injected `nexus` provider), so its rows are Gateway's catalog
//! then: the chat models the organization may use.

use nexus_workbench::agent_models::Model;
use nexus_workbench::event::{SessionAgent, Via};

use super::{View, Workspace};
use crate::model::{AUTO, ModelChoice};

/// Gateway's usable chat models as OpenCode rows. OpenCode lists no reasoning levels for a model it reaches through
/// Gateway, so they carry none.
pub(super) fn gateway_models(models: &[ModelChoice]) -> Vec<Model> {
    models
        .iter()
        .filter(|model| model.usable && model.id != AUTO)
        .map(|model| Model {
            id: model.id.clone(),
            name: model.name.clone(),
            efforts: Vec::new(),
            synthetic_default: false,
            resolved_id: None,
            fast: false,
        })
        .collect()
}

impl Workspace {
    /// Whether `agent` is OpenCode running on Gateway: the open session's route, or for a new session the route its
    /// Who pays pick resolves to. False until Gateway's catalog is read, so the rows never go empty.
    pub(super) fn opencode_on_gateway(&self, agent: SessionAgent) -> bool {
        if agent != SessionAgent::Opencode || self.models.is_empty() {
            return false;
        }
        let session = matches!(self.view, View::Code(_))
            .then(|| self.code_session())
            .flatten()
            .filter(|session| session.agent == agent);
        let via = match session {
            Some(session) => session.via,
            None if self.code_form.local_subscription => Via::Subscription,
            None => self.code_form.row_pay(agent, "").via,
        };
        via == Via::Nexus
    }

    /// The model a new OpenCode session starts on: `model` while its route's rows list it, else OpenCode's default. A
    /// pick from the other route (an `opencode/…` model of its own providers, then Gateway pays) runs nowhere. Other
    /// agents, and rows still being read, keep `model`.
    pub(super) fn opencode_model(&self, agent: SessionAgent, model: Option<String>) -> Option<String> {
        if agent != SessionAgent::Opencode {
            return model;
        }
        let rows = self.agent_catalog(agent);
        match model {
            Some(id) if id != super::code_picker::AUTO && !rows.is_empty() && !rows.iter().any(|row| row.id == id) => {
                None
            }
            model => model,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(id: &str, usable: bool) -> ModelChoice {
        ModelChoice {
            id: id.into(),
            name: format!("{id} name"),
            maker: "maker".into(),
            hint: None,
            usable,
            off: false,
            output_usd: None,
        }
    }

    #[test]
    fn gateway_rows_are_the_usable_models_without_auto() {
        let rows = gateway_models(&[
            choice(AUTO, true),
            choice("zai/glm-5.3", true),
            choice("anthropic/claude-opus-4.6", false),
            choice("deepseek/deepseek-v4.1-flash", true),
        ]);
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["zai/glm-5.3", "deepseek/deepseek-v4.1-flash"]
        );
        assert_eq!(rows[0].name, "zai/glm-5.3 name");
        assert!(rows.iter().all(|row| row.efforts.is_empty()));
    }
}
