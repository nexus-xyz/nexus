//! The person's own agents (docs/protocol, "Agents of the person's own"), over [`crate::custom_agents::service`].
//!
//! Only the engine on the person's own computer has them, and only for an app there that says it can show a person the
//! whole review. An app that Gateway relays has none, whoever uses it. Nor has an agent: what it holds opens no
//! connection.

use std::sync::Arc;

use nexus_protocol::args::Empty;
use nexus_protocol::custom_agents::{
    ApproveCustomAgentAnswer, ApproveCustomAgentArgs, DeclineCustomAgentArgs, ListCustomAgentsAnswer,
    ReviewCustomAgentArgs, RevokeCustomAgentArgs, StartCustomAgentAnswer, StartCustomAgentArgs,
};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::Feature;
use nexus_protocol::ops::{self, Operation};

use super::calls::{Answer, Client, args, failed, ok, read};
use crate::custom_agents::service::{AppShows, Refused, ServiceAgents};
use crate::server::{Peer, Server};

pub(super) const READS: &[&str] = &[ops::ListCustomAgents::INFO.name, ops::ReviewCustomAgent::INFO.name];

pub(super) const COMMANDS: &[&str] = &[
    ops::ApproveCustomAgent::INFO.name,
    ops::DeclineCustomAgent::INFO.name,
    ops::RevokeCustomAgent::INFO.name,
    ops::StartCustomAgent::INFO.name,
];

fn here(server: &Server, peer: Peer) -> Option<&Arc<ServiceAgents>> {
    let local = server.local.as_ref().filter(|_| peer == Peer::Local);
    local.and_then(|host| host.custom_agents())
}

/// Whether `server` offers these agents to an app at `peer`.
pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    here(server, peer).is_some()
}

/// An app connected with `offers`. Proposals can come while it is here, when it shows reviews.
pub(super) fn joins(server: &Server, peer: Peer, offers: &[Feature]) -> Option<AppShows> {
    let agents = here(server, peer).filter(|_| offers.contains(&Feature::CustomAgents))?;
    Some(agents.app_joins(server.api.workbench()))
}

pub(super) fn refused(refusal: Refused, param: &str) -> ErrorObject {
    match refusal {
        Refused::Unavailable(why) => ErrorObject::new("custom_agents_unavailable", why),
        Refused::NotOpen => {
            ErrorObject::new("prompt_not_open", "The request is not open any more.").with_param("request")
        }
        Refused::NotFound => {
            ErrorObject::new("custom_agent_not_found", "No approved agent has this id.").with_param("agent")
        }
        Refused::Changed => {
            let message = "The proposal changed after this review, or was reviewed again. Review it again.";
            ErrorObject::new("review_changed", message).with_param("review")
        }
        Refused::Exists(why) => ErrorObject::new("custom_agent_exists", why).with_param(param),
        Refused::Failed(why) => failed(why),
    }
}

impl Client {
    /// The agents, for an app that may ask for them.
    pub(super) fn custom_agents(&self, call: &str) -> Answer<&Arc<ServiceAgents>> {
        let agents = here(&self.server, self.peer).filter(|_| self.offers.contains(&Feature::CustomAgents));
        agents.ok_or_else(|| {
            let message = format!("This Nexus host offers {call} only to an app on its computer that shows reviews.");
            ErrorObject::new("unknown_call", message)
        })
    }

    /// What marks a message of this app as typed by the person ([`ServiceAgents::typed`]). None: an agent proposes
    /// nothing in the turn that the message starts.
    pub(super) fn typed_here(&self) -> Option<String> {
        self.custom_agents("").ok()?.typed()
    }

    pub(super) async fn read_custom_agents(&self, call: Call) -> Answer {
        let agents = self.custom_agents(&call.call)?;
        if call.call == ops::ListCustomAgents::INFO.name {
            let Empty {} = args::<ops::ListCustomAgents>(call.args)?;
            let agents = agents.list(self.workbench()).await;
            let agents = agents.map_err(|refusal| refused(refusal, "agent"))?;
            return ok::<ops::ListCustomAgents>(&ListCustomAgentsAnswer { agents });
        }
        let ReviewCustomAgentArgs { request } = args::<ops::ReviewCustomAgent>(call.args)?;
        let review = agents.review(self.workbench(), &request).await;
        ok::<ops::ReviewCustomAgent>(&review.map_err(|refusal| refused(refusal, "request"))?)
    }

    pub(super) async fn change_custom_agents(&self, call: Call) -> Answer {
        let agents = self.custom_agents(&call.call)?;
        let workbench = self.workbench();
        match call.call.as_str() {
            name if name == ops::ApproveCustomAgent::INFO.name => {
                let ApproveCustomAgentArgs { review, .. } = args::<ops::ApproveCustomAgent>(call.args)?;
                let approved = agents.approve(workbench, &review).await;
                let agent = approved.map_err(|refusal| refused(refusal, "review"))?;
                ok::<ops::ApproveCustomAgent>(&ApproveCustomAgentAnswer { agent })
            }
            name if name == ops::DeclineCustomAgent::INFO.name => {
                let DeclineCustomAgentArgs { request, .. } = args::<ops::DeclineCustomAgent>(call.args)?;
                let declined = agents.decline(workbench, &request).await;
                declined.map_err(|refusal| refused(refusal, "request"))?;
                ok::<ops::DeclineCustomAgent>(&Empty {})
            }
            name if name == ops::RevokeCustomAgent::INFO.name => {
                let RevokeCustomAgentArgs { agent, .. } = args::<ops::RevokeCustomAgent>(call.args)?;
                let revoked = agents.revoke(workbench, &agent).await;
                revoked.map_err(|refusal| refused(refusal, "agent"))?;
                ok::<ops::RevokeCustomAgent>(&Empty {})
            }
            _ => {
                let StartCustomAgentArgs {
                    agent, project, text, ..
                } = args::<ops::StartCustomAgent>(call.args)?;
                if text.trim().is_empty() {
                    return Err(ErrorObject::new("invalid_request", "Write a message first.").with_param("text"));
                }
                let id = project.clone();
                read(workbench, move |workbench| {
                    let refused = |why| ErrorObject::new("invalid_request", why).with_param("project");
                    workbench.project(&id).map(drop).map_err(refused)
                })
                .await?;
                let started = agents.start(workbench, &agent, project, text).await;
                let session = started.map_err(|refusal| refused(refusal, "agent"))?;
                ok::<ops::StartCustomAgent>(&StartCustomAgentAnswer { session })
            }
        }
    }
}
