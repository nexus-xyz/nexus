//! A cloud session started from a Gateway project: `POST /v1/sessions` with `projectId`. Gateway gives the session a
//! machine of its own with every repository of the project the person can read, runs the project's setup at boot, and
//! starts the session there with the first message. The app then reaches that machine through the relay, as any of its
//! cloud machines (`GET /v1/cloud/machines` lists it with `sessionId` `cs_…`).
//!
//! A start from a repository alone does not come here: it stays on `POST /v1/cloud/machines` ([`super::gateway`]).

use nexus_client::sessions;
use nexus_credentials::person_github::TOKEN_HEADER as GITHUB_TOKEN_HEADER;
use nexus_workbench::event::Effort;
use serde_json::{Value, json};

use super::gateway::{GatewayCloud, GatewayMachine, error, start_error};
use super::{CHANGED, Cloud, MachineView};
use crate::{Error, Result};

/// A start from a project: what `POST /v1/sessions` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectStart {
    /// The Gateway project, `prj_…`.
    pub project: String,
    /// The agent's id (`claude`, `codex`).
    pub agent: String,
    pub model: Option<String>,
    pub permission_mode: String,
    pub effort: Option<Effort>,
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
            "permissionMode": self.permission_mode,
            "effort": self.effort,
            "prompt": self.prompt,
            "title": (!title.is_empty()).then_some(title),
            "idempotencyKey": self.key,
            "payer": self.payer,
        })
    }
}

/// Gateway's session ([`nexus_client::sessions::Session`]) and its state.
pub use nexus_client::sessions::{Session as CloudSession, State};

impl GatewayCloud {
    /// Starts a session from project `start.project`. `github` is the person's own GitHub token; without one, Gateway
    /// uses the GitHub connection saved in Nexus, else refuses with 409 `github_connection_required`.
    pub async fn start_project(&self, start: &ProjectStart, github: Option<&str>) -> Result<CloudSession> {
        let mut headers = Vec::new();
        if let Some(github) = github.map(str::trim).filter(|github| !github.is_empty()) {
            headers.push((GITHUB_TOKEN_HEADER.to_string(), github.to_string()));
        }
        sessions::start(self.client(), start.body(), &start.key, &headers)
            .await
            .map_err(start_error)
    }

    /// Session `id` as Gateway has it now.
    pub async fn session(&self, id: &str) -> Result<CloudSession> {
        sessions::get(self.client(), id).await.map_err(error)
    }

    /// Stops session `id`: its agent stops, and its machine sleeps.
    pub async fn stop_session(&self, id: &str) -> Result<()> {
        match sessions::stop(self.client(), id).await.map_err(error) {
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
        let made = session.machine.as_ref().and_then(GatewayMachine::from_json);
        let machine = match &made {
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
            permission_mode: "plan".into(),
            effort: None,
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
        assert_eq!(body["permissionMode"], "plan");
        assert_eq!(body["effort"], Value::Null);
        assert_eq!(body["model"], Value::Null, "a blank model lets the agent pick");
    }
}
