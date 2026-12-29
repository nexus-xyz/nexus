//! Optional, explicit Nexus work requests. No private chat transcript or target comes from the client.
use crate::{Board, Result};
use serde::{Deserialize, Serialize};

// A separate route keeps a stale service that ignores unknown fields from billing workspace credits.
const PLAN: &[&str] = &["thread-sessions", "plan"];

#[derive(Debug, Copy, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThreadAgent {
    Codex,
    Claude,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreadTarget {
    pub enabled: bool,
    pub model_controls: bool,
    pub agent: Option<ThreadAgent>,
    pub repo: Option<String>,
    /// A local development Gateway can display its simulated state explicitly.
    pub sample: bool,
}

/// The starter's last requested model and reasoning level. None uses the provider default.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct ThreadChoice {
    pub model: Option<String>,
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ThreadSession {
    pub choice: Option<ThreadChoice>,
    pub root: String,
    /// Only the starter can finish private sign-in and request more work.
    pub id: Option<String>,
    pub card: Option<String>,
    /// Message IDs verified by the service, including follow-ups.
    #[serde(default)]
    pub cards: Vec<String>,
    #[serde(default)]
    pub working: Vec<String>,
    #[serde(default)]
    pub pending: bool,
}

impl ThreadSession {
    pub fn owns_reply(&self, message: &str) -> bool {
        self.card.as_deref() == Some(message) || self.cards.iter().any(|id| id == message)
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ThreadAnswers {
    #[serde(flatten)]
    pub session: ThreadSession,
    pub status: AnswerStatus,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnswerStatus {
    Waiting,
    More,
    Ready,
    Disabled,
}

impl Board {
    pub async fn thread_target(&self) -> Result<ThreadTarget> {
        #[derive(Deserialize)]
        struct Capability {
            enabled: bool,
            #[serde(default, rename = "modelControls")]
            model_controls: bool,
            payer: Option<String>,
            agent: Option<ThreadAgent>,
            repo: Option<String>,
            #[serde(default)]
            sample: bool,
        }
        let target: Capability = self.get(self.url(PLAN, &[])).await?;
        if !target.enabled || target.payer.as_deref() != Some("plan") || target.agent.is_none() {
            return Ok(ThreadTarget::default());
        }
        Ok(ThreadTarget {
            enabled: true,
            model_controls: target.model_controls,
            agent: target.agent,
            repo: target.repo,
            sample: target.sample,
        })
    }

    pub async fn thread_session(&self, root: &str) -> Result<Option<ThreadSession>> {
        #[derive(Deserialize)]
        struct Status {
            session: Option<ThreadSession>,
        }
        let status: Status = self.get(self.url(PLAN, &[("root", Some(root))])).await?;
        Ok(status.session)
    }

    /// Deliver the agent's verified answers. This never starts a session or sends another prompt.
    pub async fn thread_answers(&self, root: &str) -> Result<ThreadAnswers> {
        self.send(&["thread-sessions", "answers"], &serde_json::json!({ "root": root }))
            .await
    }

    /// Resolve the saved author's own message and its thread on the service.
    /// `agent` confirms the provider shown before sending. The service owns the target.
    pub async fn request_turn(&self, message: &str, agent: ThreadAgent) -> Result<ThreadSession> {
        self.request_with_choice(message, agent, None, false).await
    }

    /// A configured continuation has already received the machine's acknowledgement.
    pub async fn request_with_choice(
        &self,
        message: &str,
        agent: ThreadAgent,
        choice: Option<&ThreadChoice>,
        configured: bool,
    ) -> Result<ThreadSession> {
        let mut data = serde_json::json!({ "message": message, "payer": "plan", "agent": agent });
        if let Some(choice) = choice {
            data["choice"] = serde_json::json!(choice);
            data["configured"] = serde_json::json!(configured);
        }
        self.send(PLAN, &data).await
    }
}
