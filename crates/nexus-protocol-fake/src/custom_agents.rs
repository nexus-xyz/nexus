//! The `customAgents` operations. A scenario makes a session's agent propose one (`emit` with a `request` of the kind
//! `customAgent`), and every proposal of the fake is of the same program. A session on an approved agent is a session as
//! any other, that only an app of the feature sees.

use nexus_protocol::conformance::SetupWorkspace;
use nexus_protocol::custom_agents::{
    ApproveCustomAgentArgs, CustomAgent, DeclineCustomAgentArgs, ReviewCustomAgentArgs, RevokeCustomAgentArgs,
    StartCustomAgentArgs,
};
use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, Effect, parse};
use crate::engine::Session;
use crate::workspace::Workspace;

const PROGRAM: &str = "/opt/hermes/bin/hermes";

/// The approved agents, and the last review.
#[derive(Debug, Clone, Default)]
pub(crate) struct CustomAgents {
    approved: Vec<CustomAgent>,
    /// Its id, and the request it is of.
    reviewed: Option<(String, String)>,
    /// How many reviews and approvals there were.
    made: u32,
}

fn not_found() -> ErrorObject {
    ErrorObject::new("custom_agent_not_found", "No approved agent has this id.").with_param("agent")
}

impl FakeServer {
    /// Only an app that shows the person the review may ask for any of it.
    pub(crate) fn shows_reviews(&self, call: &str) -> Result<(), ErrorObject> {
        match self.offers("customAgents") {
            true => Ok(()),
            false => {
                let message = format!("{call} is only for an app that shows reviews.");
                Err(ErrorObject::new("unknown_call", message))
            }
        }
    }

    fn proposed(&self, request: &str) -> Result<(), ErrorObject> {
        let open = self.sessions.values().any(|session| session.asks.proposes(request));
        open.then_some(()).ok_or_else(|| {
            ErrorObject::new("prompt_not_open", "The request is not open any more.").with_param("request")
        })
    }

    fn proposal_ends(&mut self, request: &str) {
        for session in self.sessions.values_mut() {
            session.asks.proposal_ends(request);
        }
    }

    pub(crate) fn list_custom_agents(&self) -> Answer {
        self.shows_reviews("listCustomAgents")?;
        Ok(json!({"agents": self.custom.approved}))
    }

    pub(crate) fn review_custom_agent(&mut self, args: &Value) -> Answer {
        self.shows_reviews("reviewCustomAgent")?;
        let ReviewCustomAgentArgs { request } = parse(args)?;
        self.proposed(&request)?;
        self.custom.made += 1;
        let review = format!("cr_{}", self.custom.made);
        self.custom.reviewed = Some((review.clone(), request));
        let profile = json!({
            "version": 1, "name": "Hermes", "protocol": "acp", "command": PROGRAM, "args": ["acp", "--profile", "work"],
        });
        Ok(json!({
            "review": review,
            "proposed": {
                "name": "Hermes", "command": PROGRAM, "program": PROGRAM, "args": ["acp", "--profile", "work"],
                "folder": "project", "environment": [], "tools": [], "profile": profile.to_string(),
            },
            "warning": "The agent can use its own tools, network, credentials and memory.",
        }))
    }

    pub(crate) fn approve_custom_agent(&mut self, args: &Value) -> Answer {
        self.shows_reviews("approveCustomAgent")?;
        let ApproveCustomAgentArgs { review, .. } = parse(args)?;
        let Some((_, request)) = self.custom.reviewed.take_if(|(id, _)| *id == review) else {
            return Err(ErrorObject::new("review_changed", "Review the proposal again.").with_param("review"));
        };
        self.proposed(&request)?;
        if self.custom.approved.iter().any(|agent| agent.name == "Hermes") {
            let error = ErrorObject::new("custom_agent_exists", "An approved agent has this name.");
            return Err(error.with_param("review"));
        }
        self.proposal_ends(&request);
        self.custom.made += 1;
        let id = format!("local-{}", self.custom.made);
        self.custom.approved.push(CustomAgent {
            id: id.clone(),
            name: "Hermes".into(),
            command: "hermes acp --profile work".into(),
            problem: None,
        });
        Ok(json!({"agent": id}))
    }

    pub(crate) fn decline_custom_agent(&mut self, args: &Value) -> Answer {
        self.shows_reviews("declineCustomAgent")?;
        let DeclineCustomAgentArgs { request, .. } = parse(args)?;
        self.proposed(&request)?;
        self.proposal_ends(&request);
        Ok(json!({}))
    }

    pub(crate) fn revoke_custom_agent(&mut self, args: &Value) -> Answer {
        self.shows_reviews("revokeCustomAgent")?;
        let RevokeCustomAgentArgs { agent, .. } = parse(args)?;
        let before = self.custom.approved.len();
        self.custom.approved.retain(|approved| approved.id != agent);
        match self.custom.approved.len() < before {
            true => Ok(json!({})),
            false => Err(not_found()),
        }
    }

    pub(crate) fn start_custom_agent(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        self.shows_reviews("startCustomAgent")?;
        let StartCustomAgentArgs {
            agent, project, text, ..
        } = parse(args)?;
        if text.trim().is_empty() {
            return Err(ErrorObject::new("invalid_request", "Write a message first.").with_param("text"));
        }
        let approved = self.custom.approved.iter().find(|approved| approved.id == agent);
        let name = approved.ok_or_else(not_found)?.name.clone();
        self.custom.made += 1;
        let (id, turn) = (
            format!("custom-{}", self.custom.made),
            format!("tu_{}", self.turn_counter),
        );
        self.turn_counter += 1;
        let now = self.now();
        let row = json!({
            "id": id, "kind": "code", "title": text, "state": "running", "where": {"kind": "local"}, "org": null,
            "project": project, "agent": "acp", "customAgent": {"id": agent, "name": name}, "model": null,
            "parent": null, "archived": false, "createdAt": now, "updatedAt": now,
        });
        let workspace = Workspace::new(&SetupWorkspace::default(), &now);
        let mut session = Session::new(row.as_object().cloned().unwrap_or_default(), workspace);
        session
            .turns
            .insert(turn.clone(), json!({"id": turn, "state": "queued"}));
        self.sessions.insert(id.clone(), session);
        for (event, turn) in [
            (json!({"kind": "user", "text": text}), None),
            (json!({"kind": "turnStart", "turnId": turn}), Some(turn)),
        ] {
            after.push(Effect::Store {
                session: id.clone(),
                event,
                turn,
            });
        }
        Ok(json!({"session": id}))
    }
}
