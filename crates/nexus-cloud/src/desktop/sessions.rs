//! A cloud session started from a Gateway project: `POST /v1/sessions` with `projectId`. Gateway gives the session a
//! machine of its own with every repository of the project the person can read, runs the project's setup at boot, and
//! starts the session there with the first message. The app then reaches that machine through the relay, as any of its
//! cloud machines (`GET /v1/cloud/machines` lists it with `sessionId` `cs_…`).
//!
//! A start from a repository alone does not come here: it stays on `POST /v1/cloud/machines` ([`super::gateway`]).

use nexus_client::Method;
use serde_json::{Value, json};

use super::gateway::{GatewayCloud, GatewayMachine, error, valid_id};
use super::{CHANGED, Cloud, MachineView};
use crate::{Error, Result};

/// The person's own GitHub token for the machine, as the machine create sends it.
const GITHUB_TOKEN_HEADER: &str = "x-nexus-github-token";

/// A start from a project: what `POST /v1/sessions` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectStart {
    /// The Gateway project, `prj_…`.
    pub project: String,
    /// The agent's id (`claude`, `codex`).
    pub agent: String,
    pub model: Option<String>,
    /// The first message.
    pub prompt: String,
    pub title: String,
    /// The same on a retry, so Gateway answers the same session.
    pub key: String,
    /// `nexus` (Nexus credits) or `plan` (the person's own plan).
    pub payer: &'static str,
}

impl ProjectStart {
    /// The body. It never names a repository: a start names a project or a repository, not both.
    pub fn body(&self) -> Value {
        let title = self.title.trim();
        json!({
            "projectId": self.project,
            "agent": self.agent,
            "model": self.model.as_deref().map(str::trim).filter(|model| !model.is_empty()),
            "prompt": self.prompt,
            "title": (!title.is_empty()).then_some(title),
            "idempotencyKey": self.key,
            "payer": self.payer,
        })
    }
}

/// Gateway's session (`{id, repo, state, threadId, error, machine}`).
#[derive(Debug, Clone, PartialEq)]
pub struct CloudSession {
    /// `cs_…`.
    pub id: String,
    /// The project's first repository, `owner/name`.
    pub repo: Option<String>,
    /// `starting`, `running`, `failed` or `stopped`.
    pub state: String,
    /// The session on its machine, once the host started it.
    pub thread_id: Option<String>,
    pub error: Option<String>,
    pub machine: Option<GatewayMachine>,
}

impl CloudSession {
    pub fn from_json(value: &Value) -> Option<CloudSession> {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
        };
        Some(CloudSession {
            id: text("id").filter(|id| valid_id(id))?,
            repo: text("repo"),
            state: text("state").unwrap_or_else(|| "starting".into()),
            thread_id: text("threadId"),
            error: text("error"),
            machine: value.get("machine").and_then(GatewayMachine::from_json),
        })
    }

    /// Whether it ended before its host started it.
    pub fn ended(&self) -> bool {
        matches!(self.state.as_str(), "failed" | "stopped")
    }
}

impl GatewayCloud {
    /// Starts a session from project `start.project`. `github` is the person's own GitHub token; without one, Gateway
    /// uses the GitHub connection saved in Nexus, else refuses with 409 `github_connection_required`.
    pub async fn start_project(&self, start: &ProjectStart, github: Option<&str>) -> Result<CloudSession> {
        let mut headers = Vec::new();
        if let Some(github) = github.map(str::trim).filter(|github| !github.is_empty()) {
            headers.push((GITHUB_TOKEN_HEADER.to_string(), github.to_string()));
        }
        let answer = self
            .client()
            .call_with(Method::POST, "/v1/sessions", &headers, Some(start.body()))
            .await
            .map_err(error)?;
        CloudSession::from_json(&answer).ok_or_else(|| Error::Other("Nexus answered no session.".into()))
    }

    /// Session `id` as Gateway has it now.
    pub async fn session(&self, id: &str) -> Result<CloudSession> {
        if !valid_id(id) {
            return Err(Error::Other(format!("{id:?} is not a cloud session id.")));
        }
        let answer = self.client().get(&format!("/v1/sessions/{id}")).await.map_err(error)?;
        CloudSession::from_json(&answer).ok_or_else(|| Error::Other("Nexus answered no session.".into()))
    }

    /// Stops session `id`: its agent stops, and its machine sleeps.
    pub async fn stop_session(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Err(Error::Other(format!("{id:?} is not a cloud session id.")));
        }
        match self
            .client()
            .post(&format!("/v1/sessions/{id}/stop"), json!({}))
            .await
            .map_err(error)
        {
            Ok(_) | Err(Error::NotFound) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// What a project start answered: Gateway's session, and its machine as this app saved it (None until Gateway names
/// one: the next list brings it).
#[derive(Debug, Clone)]
pub struct ProjectStarted {
    pub session: CloudSession,
    pub machine: Option<MachineView>,
}

impl Cloud {
    /// Starts a session from a Gateway project (`POST /v1/sessions`), saves its machine and brings it up, as
    /// [`Cloud::create_for`] does for a repository. Asked again with the same key, Gateway answers the same session.
    /// A refusal keeps Gateway's code, so the app can say why.
    pub async fn start_project(&self, start: &ProjectStart) -> Result<ProjectStarted> {
        let inner = &self.inner;
        let owner = inner.owner().map_err(Error::Other)?;
        // A sync waits, so it never forgets the machine between Gateway's answer and the save.
        let _sync = inner.sync_lock.lock().await;
        let owned = inner.provider(owner).map_err(Error::Other)?;
        let github = inner.secrets(owner).ok().and_then(|secrets| secrets.github);
        let session = match owned.gateway()?.start_project(start, github.as_deref()).await {
            Ok(session) => session,
            Err(error) => {
                inner.refused(owner, &error);
                return Err(error);
            }
        };
        let repo = session.repo.as_deref().map(|repo| format!("https://github.com/{repo}"));
        let machine = match &session.machine {
            None => None,
            Some(made) => {
                let saved = inner
                    .while_owner(owner, || {
                        inner.set_unavailable(None);
                        let machine = inner.add(made, repo.as_deref())?;
                        let live = inner.live_of(&machine.id);
                        if !live.creating() && live.remote().is_none() {
                            inner.spawn_bring_up(owner, &machine.id, &live);
                        }
                        Ok::<_, String>(inner.view(machine))
                    })
                    .ok_or_else(|| CHANGED.to_string())
                    .and_then(|saved| saved)
                    .map_err(Error::Other)?;
                Some(saved)
            }
        };
        Ok(ProjectStarted { session, machine })
    }

    /// Project session `id` as Gateway has it now.
    pub async fn project_session(&self, id: &str) -> Result<CloudSession> {
        let owner = self.inner.owner().map_err(Error::Other)?;
        let owned = self.inner.provider(owner).map_err(Error::Other)?;
        owned.gateway()?.session(id).await
    }

    /// Stops project session `id` at Gateway.
    pub async fn stop_project_session(&self, id: &str) -> Result<()> {
        let owner = self.inner.owner().map_err(Error::Other)?;
        let owned = self.inner.provider(owner).map_err(Error::Other)?;
        owned.gateway()?.stop_session(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> ProjectStart {
        ProjectStart {
            project: "prj_abcdefabcdef".into(),
            agent: "claude".into(),
            model: Some(" ".into()),
            prompt: "Fix the login".into(),
            title: "Fix the login".into(),
            key: "req-1".into(),
            payer: "nexus",
        }
    }

    #[test]
    fn a_project_start_names_the_project_and_never_a_repository() {
        let body = start().body();
        assert_eq!(body["projectId"], "prj_abcdefabcdef");
        assert!(body.get("repo").is_none(), "a project or a repository, never both");
        assert_eq!(body["idempotencyKey"], "req-1");
        assert_eq!(body["payer"], "nexus");
        assert_eq!(body["model"], Value::Null, "a blank model lets the agent pick");
    }

    #[test]
    fn reads_a_session_with_its_machine() {
        let session = CloudSession::from_json(&json!({
            "id": "cs_1", "repo": "acme/api", "state": "starting", "threadId": null,
            "machine": { "id": "cm_1", "sessionId": "cs_1", "state": "creating" },
        }))
        .unwrap_or_else(|| panic!("not read"));
        assert_eq!(
            session.machine.as_ref().map(|machine| machine.id.as_str()),
            Some("cm_1")
        );
        assert_eq!(session.thread_id, None);
        assert!(!session.ended());
        assert_eq!(CloudSession::from_json(&json!({ "id": "../x" })), None);
        let failed = CloudSession::from_json(&json!({ "id": "cs_2", "state": "failed", "error": "boom" }));
        assert!(failed.is_some_and(|session| session.ended()));
    }
}
