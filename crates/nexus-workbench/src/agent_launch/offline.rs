//! Starts an agent on the person's own plan while Nexus cannot be reached.
//!
//! The agent runs as it does without a Nexus sign-in: no Gateway session, no usage report and no Nexus key anywhere in
//! its launch. The tools that need Nexus stay off for the run. The next launch asks Nexus again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nexus_client::{Client, agents};

use super::{StartError, SubscriptionAdmission, local_subscription, reach, supports_local_subscription};
use crate::driver::label;
use crate::event::Via;
use crate::mcp_servers::NexusOff;
use crate::plan_rule::{KNOWN_WAIT, PlanRule};
use crate::{Launch, LaunchRequest};

/// What a host needs to start the agent without Nexus.
pub struct OfflineStart<'a, F> {
    pub client: &'a Client,
    pub data: &'a Path,
    pub request: &'a LaunchRequest,
    pub program: PathBuf,
    pub env: HashMap<String, String>,
    /// Adds the tools that work without Nexus. It gets the launch with its run's id.
    pub configure: F,
}

/// Whether `request` can start with no answer from Nexus. The host adds its own condition: the agent runs on the
/// person's own computer.
pub fn can_start_offline(request: &LaunchRequest) -> bool {
    request.via == Via::Subscription
        && request.provider.is_none()
        && supports_local_subscription(request.agent)
        // A token account's sign-in is on a cloud machine only.
        && !request.account_dir.as_deref().is_some_and(crate::accounts::is_token_dir)
}

/// The launch after `error` stopped the one through Nexus. Only an unreachable Nexus starts the agent offline. Every
/// other error is the person's answer.
pub async fn after<F: FnOnce(&mut Launch)>(
    offline: Option<OfflineStart<'_, F>>,
    error: StartError,
) -> Result<Launch, String> {
    match (offline, error) {
        (Some(offline), StartError::Unreachable(_)) if can_start_offline(offline.request) => offline.run().await,
        (_, error) => Err(error.into()),
    }
}

impl<F: FnOnce(&mut Launch)> OfflineStart<'_, F> {
    async fn run(self) -> Result<Launch, String> {
        self.check_plan_rule().await?;
        let mut request = self.request.clone();
        // Nexus chooses Auto's model. Without it, the agent uses its own default.
        if agents::is_auto_name(request.model.as_deref()) {
            request.model = None;
            if let Some(agent) = request.agent.coding() {
                request.args = agents::without_model(agent, &request.args);
            }
        }
        let mut env = self.env;
        let probe = env.clone();
        if nexus_task::spawn_blocking(move || nexus_client::commit_trailer::enabled_in(&probe))
            .await
            .unwrap_or(false)
        {
            nexus_client::commit_trailer::add(&mut env, nexus_client::commit_trailer::Surface::Desktop);
        }
        let admission = SubscriptionAdmission::nexus_off();
        let mut launch = local_subscription(admission, &request, self.program, env, self.configure).await?;
        launch.session_mcp.nexus_off = Some(NexusOff::Unreachable);
        Ok(launch)
    }

    /// The organization decides whether its people use their own plans here. It is the one rule of the organization
    /// that Gateway applies to a session on the person's own plan. Nexus is always asked: only the tools key can be
    /// what failed. The remembered answer counts only while Nexus cannot be reached, and a refusal stops the start.
    async fn check_plan_rule(&self) -> Result<(), String> {
        let rule = PlanRule::of(self.data, self.request.scope.as_str(), self.client);
        let known = rule.remembered();
        let limit = if known.is_some() {
            KNOWN_WAIT
        } else {
            reach::OWN_PLAN_WAIT
        };
        let asked = self.client.get(nexus_client::team::ORG_SETTINGS);
        let allowed = match reach::call(self.request.agent, Some(limit), asked).await {
            Ok(Ok(settings)) => rule.remember_from(&settings),
            Ok(Err(refused)) => {
                return Err(format!(
                    "Nexus did not say whether your organization allows personal plans, so {} can't start: {refused}",
                    label(self.request.agent)
                ));
            }
            Err(_) => known,
        };
        match allowed {
            Some(true) => Ok(()),
            Some(false) => Err(super::plans_off(self.request.agent)),
            None => Err(
                "Nexus can't be reached, and this computer does not know yet whether your organization allows \
                 personal plans. Connect to Nexus once, then try again."
                    .into(),
            ),
        }
    }
}

#[cfg(all(test, unix))]
#[path = "offline_tests.rs"]
mod tests;
