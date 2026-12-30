//! Who runs a schedule: the agent, the mode, the effort and the payer, by the rules of a new session.

use nexus_protocol::start::StartIntent;

use super::create::{NotStarted, payer};
use super::gather::Ask;
use super::{DEFAULT, refused};
use crate::api::Api;
use crate::event::{Effort, PermissionMode, SessionAgent, Via};

/// What the caller asks for. Of an absent model or effort, each run takes the agent's own at that time.
#[derive(Debug, Clone, Default)]
pub(crate) struct Asked {
    pub agent: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Option<String>,
    pub provider: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Runner {
    pub agent: SessionAgent,
    pub model: Option<String>,
    pub effort: Option<Effort>,
    pub mode: PermissionMode,
    pub via: Via,
}

impl Api {
    /// What runs a schedule on `project`, or why it may not.
    pub(crate) async fn scheduled_runner(
        &self,
        project: &str,
        asked: Asked,
    ) -> std::result::Result<Runner, NotStarted> {
        // Without this, the refusal would wait for a look at every agent.
        if let Some(unknown) = asked
            .agent
            .as_deref()
            .filter(|agent| SessionAgent::parse(agent).is_none())
        {
            return Err(refused("agent", format!("{unknown} cannot run this session here.")).into());
        }
        let own = |asked: Option<String>| asked.filter(|asked| !asked.trim().is_empty() && asked != DEFAULT);
        let (model, effort) = (own(asked.model), own(asked.effort));
        let intent = StartIntent {
            project: Some(project.to_owned()),
            text: String::new(),
            place: None,
            agent: asked.agent,
            // Without these, the start would name today's.
            model: Some(model.clone().unwrap_or_else(|| DEFAULT.into())),
            effort: Some(effort.clone().unwrap_or_else(|| DEFAULT.into())),
            mode: asked.mode,
            provider: asked.provider,
            plan_account: None,
            worktree: None,
            base: None,
            branch: None,
            branch_prefix: None,
            review: None,
            attachments: Vec::new(),
            incognito: None,
        };
        let account = self.workbench().start_authority();
        let start = self
            .resolved(&intent, &account, Ask::to_start(&intent), false)
            .await?
            .start;
        let agent = start.agent.value.as_deref().and_then(SessionAgent::parse);
        let agent = agent.ok_or_else(|| "The start names no agent.".to_owned())?;
        let (via, saved) = payer(start.provider.value.as_deref(), agent);
        if saved.is_some() {
            return Err(refused("provider", "A schedule cannot use a provider saved on this computer.").into());
        }
        let mode = start.mode.value.as_deref().and_then(PermissionMode::parse);
        Ok(Runner {
            agent,
            model,
            effort: effort.as_deref().and_then(Effort::parse),
            mode: mode.unwrap_or(PermissionMode::Default),
            via,
        })
    }
}
