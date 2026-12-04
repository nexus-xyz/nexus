//! Local children: a session that a cloud session (or another of the person's sessions) starts on this computer.
//! Gateway keeps it as a session of its own (`cs_…`, `location: "local"`) and queues its inputs for this computer. It
//! never connects to the computer. This computer reads its queue ([`LocalChildren::queue`]), takes each session as its
//! runner, runs each input in order and confirms it ([`LocalChildren::delivered`]).
//!
//! A start runs as a session of its project in a new worktree, with Auto permissions. The project is the one whose
//! GitHub remote is the session's repository. Its thread id comes from the session id, so a start sent twice makes one
//! thread. A session that is not this computer's, not local, or whose repository has no project here is refused: its
//! start is confirmed with an error, and Gateway marks it failed.
//!
//! [`Workbench::local_children_once`] is one pass. The host runs it on Gateway's `session` event and on a slow poll.

use futures::future::BoxFuture;
use nexus_client::computers;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::cloud::{CloudRefusal, CloudState};
use crate::event::{PermissionMode, SessionAgent, Via};
use crate::project_lookup::github_repo;
use crate::{NewThread, NewWorktree, Workbench};

#[cfg(test)]
#[path = "local_child_tests.rs"]
mod tests;

/// One queued session and its inputs, as `GET /v1/computers/{id}/sessions` lists them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Queued {
    pub session: LocalSession,
    #[serde(default)]
    pub inputs: Vec<Input>,
}

/// A local session as Gateway answers it. Only the fields this computer reads.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSession {
    pub id: String,
    pub state: CloudState,
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub computer: Option<ComputerRef>,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub payer: Option<String>,
    #[serde(default)]
    pub thread_id: Option<String>,
}

/// The computer that runs a local session.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ComputerRef {
    pub id: String,
}

/// One input to deliver, in `seq` order.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Input {
    pub seq: i64,
    pub kind: InputKind,
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputKind {
    Start,
    Message,
    Stop,
}

/// What `POST /v1/sessions/{id}/delivered` takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivered {
    pub fencing_token: i64,
    pub seq: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Gateway's routes for local children, as this computer uses them. The host gives one
/// ([`crate::Host::local_children`]); the tests give a fake.
pub trait LocalChildren: Send + Sync + 'static {
    /// `GET /v1/computers/{id}/sessions`.
    fn queue(&self, computer: String) -> BoxFuture<'static, Result<Vec<Queued>, CloudRefusal>>;
    /// `POST /v1/sessions/{id}/runner`: the fencing token.
    fn take(&self, session: String, computer: String) -> BoxFuture<'static, Result<i64, CloudRefusal>>;
    /// `POST /v1/sessions/{id}/delivered`.
    fn delivered(&self, session: String, delivered: Delivered) -> BoxFuture<'static, Result<(), CloudRefusal>>;
}

/// [`LocalChildren`] over Gateway's HTTP client.
pub struct GatewayLocalChildren {
    client: nexus_client::Client,
}

impl GatewayLocalChildren {
    pub fn new(client: nexus_client::Client) -> GatewayLocalChildren {
        GatewayLocalChildren { client }
    }
}

fn unknown(error: serde_json::Error) -> CloudRefusal {
    CloudRefusal {
        status: 0,
        code: None,
        message: format!("Gateway answered in an unknown form: {error}"),
    }
}

impl LocalChildren for GatewayLocalChildren {
    fn queue(&self, computer: String) -> BoxFuture<'static, Result<Vec<Queued>, CloudRefusal>> {
        let client = self.client.clone();
        Box::pin(async move {
            let answer = client.get(&computers::sessions(&computer)).await?;
            serde_json::from_value(answer["sessions"].clone()).map_err(unknown)
        })
    }

    fn take(&self, session: String, computer: String) -> BoxFuture<'static, Result<i64, CloudRefusal>> {
        let client = self.client.clone();
        Box::pin(async move {
            let answer = client
                .post(&computers::session_runner(&session), json!({ "runnerId": computer }))
                .await?;
            answer["fencingToken"].as_i64().ok_or_else(|| CloudRefusal {
                status: 0,
                code: None,
                message: "Gateway took the session but named no fencing token.".into(),
            })
        })
    }

    fn delivered(&self, session: String, delivered: Delivered) -> BoxFuture<'static, Result<(), CloudRefusal>> {
        let client = self.client.clone();
        Box::pin(async move {
            let body = serde_json::to_value(&delivered).map_err(unknown)?;
            client.post(&computers::session_delivered(&session), body).await?;
            Ok(())
        })
    }
}

/// Why a local child does not start here, in the words its parent reads.
pub(crate) const NOT_MINE: &str = "This session is not one this computer runs.";
pub(crate) const NO_PROJECT: &str = "This computer has no project for the session's repository.";
pub(crate) const NO_PROMPT: &str = "The start has no prompt.";

/// The thread a local child runs as: the same for each start of one session.
pub fn thread_request_id(session: &str) -> String {
    uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        format!("nexus-local-child:{session}").as_bytes(),
    )
    .to_string()
}

/// The agent a start runs: the session's, else Claude Code.
fn agent_of(session: &LocalSession) -> SessionAgent {
    session
        .agent
        .as_deref()
        .and_then(SessionAgent::parse)
        .unwrap_or(SessionAgent::Claude)
}

/// Who pays: the person's plan for `plan`, else Nexus.
fn via_of(session: &LocalSession) -> Via {
    match session.payer.as_deref() {
        Some("plan") => Via::Subscription,
        _ => Via::Nexus,
    }
}

impl Workbench {
    /// One pass over this computer's local children (see the module). Each session is taken once per pass, and its
    /// inputs run in order. An input that fails to confirm stays queued in Gateway, so the next pass sends it again.
    pub async fn local_children_once(&self) {
        let Some(gateway) = self.inner.host.local_children() else {
            return;
        };
        let computer = match self.computer_id() {
            Ok(computer) => computer,
            Err(error) => return log(format_args!("this computer has no id: {error}")),
        };
        let queue = match gateway.queue(computer.clone()).await {
            Ok(queue) => queue,
            Err(refusal) => return log(format_args!("the queue could not be read: {}", refusal.message)),
        };
        for queued in queue {
            if let Err(refusal) = self.local_child(gateway.as_ref(), &computer, queued).await {
                log(format_args!("a local child could not be run: {}", refusal.message));
            }
        }
    }

    async fn local_child(
        &self,
        gateway: &dyn LocalChildren,
        computer: &str,
        queued: Queued,
    ) -> Result<(), CloudRefusal> {
        let session = queued.session;
        let token = gateway.take(session.id.clone(), computer.to_string()).await?;
        let mut inputs = queued.inputs;
        inputs.sort_by_key(|input| input.seq);
        for input in inputs {
            let delivered = match input.kind {
                InputKind::Start => match self.start_local_child(&session, computer, input.text.as_deref()).await {
                    Ok(thread) => Delivered {
                        fencing_token: token,
                        seq: input.seq,
                        thread_id: Some(thread),
                        error: None,
                    },
                    Err(error) => Delivered {
                        fencing_token: token,
                        seq: input.seq,
                        thread_id: None,
                        error: Some(error),
                    },
                },
                // Messages and stops reach a local child in a later change. They stay queued until then.
                InputKind::Message | InputKind::Stop => break,
            };
            gateway.delivered(session.id.clone(), delivered).await?;
        }
        Ok(())
    }

    /// Starts `session` on this computer: a new worktree of its repository's project, Auto permissions. Answers the
    /// thread id, or why it did not start.
    async fn start_local_child(
        &self,
        session: &LocalSession,
        computer: &str,
        prompt: Option<&str>,
    ) -> Result<String, String> {
        let mine = session.location.as_deref() == Some("local")
            && session.computer.as_ref().is_some_and(|own| own.id == computer)
            && !session.state.ended();
        if !mine {
            return Err(NOT_MINE.into());
        }
        let prompt = prompt.map(str::trim).filter(|text| !text.is_empty()).ok_or(NO_PROMPT)?;
        let repo = session.repo.as_deref().map(str::to_lowercase);
        let project = self
            .projects()?
            .into_iter()
            .filter(|project| !project.archived)
            .find(|project| {
                repo.is_some()
                    && project
                        .remotes
                        .iter()
                        .any(|remote| github_repo(remote).as_deref() == repo.as_deref())
            })
            .ok_or(NO_PROJECT)?;
        let new = NewThread {
            project_id: project.id,
            agent: agent_of(session),
            model: session.model.clone().filter(|model| !model.trim().is_empty()),
            permission_mode: PermissionMode::Auto,
            effort: None,
            via: via_of(session),
            provider: None,
            text: prompt.to_string(),
            images: Vec::new(),
            worktree: Some(NewWorktree::default()),
            parent: None,
            orchestration: false,
            name: None,
        };
        let summary = self.create_thread_once(new, &thread_request_id(&session.id)).await?;
        if let Err(error) = self.store().set_local_child(&session.id, &summary.id) {
            log(format_args!("a local child's thread was not recorded: {error}"));
        }
        Ok(summary.id)
    }

    /// This computer's id, as its presence and its queue name it.
    pub fn computer_id(&self) -> crate::Result<String> {
        self.store().computer_id()
    }

    /// The Gateway session (`cs_…`) that `thread_id` runs as, when it is a local child.
    pub fn local_child_session(&self, thread_id: &str) -> Option<String> {
        self.store().local_child_session(thread_id).ok().flatten()
    }
}

fn log(what: impl std::fmt::Display) {
    eprintln!("nexus-workbench: local children: {what}");
}

/// Gateway's `Session` with only an id, for a fake. The tests build their queue with it.
#[cfg(test)]
pub(crate) fn session_json(id: &str, computer: &str, repo: &str) -> serde_json::Value {
    json!({"id": id, "state": "starting", "location": "local", "computer": {"id": computer, "name": "here"},
           "repo": repo, "agent": "claude", "title": "Child", "payer": "nexus", "machine": null})
}
