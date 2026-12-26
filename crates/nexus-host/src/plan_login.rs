//! The ChatGPT login of a cloud machine's session. A person connects their own plan to Nexus once, and Nexus keeps it for
//! them. A Claude login never comes this way: the person's own app gives it ([`crate::plan_from_app`]). The session names
//! the login it runs on, and the host asks Nexus for it at each start of the agent, with the
//! machine's own Nexus key:
//!
//! `POST /v1/cloud/machines/{machineId}/plan-login` with `{}`, or `{ "refused": version }` for a token that the plan's
//! maker refused, answered `{ "maker", "token", "version" }`, with `accountId` and `plan` for ChatGPT.
//!
//! Nexus finds the session, its person and the login in its own records, never in what this machine says. The token
//! goes to that maker's own agent and to nothing else: no setup script, no other agent, no file, no log. A session
//! with no login, and an older Nexus, answer 404: the agent signs in as it did before. Any other refusal stops the
//! start in Nexus's words, and so does no answer ([`UNREACHABLE`]): a login may be named, and the agent would start on
//! another account. The host never takes another login and never changes who pays.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use nexus_client::{Client, ClientOptions};
use nexus_workbench::event::SessionAgent;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::cloud::CloudFile;
use crate::files::Credentials;

/// How long one try waits for Nexus. Each start on the person's own plan waits for this answer.
const ANSWER_WAIT: Duration = Duration::from_secs(15);

/// How often a start asks before it stops.
const TRIES: usize = 2;

/// What the session says when Nexus gave no answer.
pub const UNREACHABLE: &str = "Could not reach Nexus, so the agent did not start. Nothing changed about who pays. Send \
                               your message again.";

/// A login's token, for one start of one agent. Its `Debug` holds no token.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanLogin {
    maker: String,
    pub token: String,
    /// Names the token without holding it: what `refused` sends back.
    pub version: String,
    /// ChatGPT's workspace, which Codex takes beside the token.
    #[serde(default)]
    pub account_id: Option<String>,
    /// ChatGPT's plan, when OpenAI told it.
    #[serde(default)]
    pub plan: Option<String>,
}

impl std::fmt::Debug for PlanLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PlanLogin({}, [redacted])", self.maker)
    }
}

/// The maker whose plan `agent` runs on, as Nexus names it. None: the agent takes no login from Nexus.
fn maker_of(agent: SessionAgent) -> Option<&'static str> {
    match agent {
        SessionAgent::Codex => Some("chatgpt"),
        _ => None,
    }
}

/// Asks Nexus for the login, from the host's folder (`cloud.json`, `credentials`).
#[derive(Debug, Clone)]
pub struct FromNexus {
    cloud: PathBuf,
    credentials: PathBuf,
}

impl FromNexus {
    /// The source for the host whose folder is `dir`.
    pub fn in_dir(dir: &Path) -> FromNexus {
        FromNexus {
            cloud: dir.join("cloud.json"),
            credentials: dir.join(nexus_credentials::machine_key::CREDENTIALS_FILE),
        }
    }

    /// The login `agent` starts on. None: Nexus did not mark this machine as one on a stored login (`planLogin` in
    /// `cloud.json`), so nothing is asked, or the session's login is for another maker's agent. An error is why the agent must not start, and never holds a token.
    pub async fn fetch(&self, agent: SessionAgent, refused: Option<&str>) -> Result<Option<PlanLogin>, String> {
        let Some(maker) = maker_of(agent) else {
            return Ok(None);
        };
        let Some(file) = CloudFile::load(&self.cloud).filter(|file| file.plan_login) else {
            return Ok(None);
        };
        let credentials = Credentials::load(&self.credentials).ok_or("the machine has no Nexus key")?;
        let gateway = file
            .gateway_url
            .clone()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or_else(|| credentials.gateway.clone());
        let client = Client::new(ClientOptions {
            timeout: ANSWER_WAIT,
            ..crate::gateway::client_options(&gateway, Some(credentials.token.clone()))
        });
        let ask = refused.map_or_else(|| json!({}), |version| json!({ "refused": version }));
        for _ in 0..TRIES {
            // Inline, so scripts/api-requirement.mjs reads the operation (`POST /v1/cloud/machines/{}/plan-login`).
            let answer = client
                .post(
                    &format!("/v1/cloud/machines/{}/plan-login", file.machine_id),
                    ask.clone(),
                )
                .await;
            match answer {
                Ok(answer) => return read(answer, maker),
                Err(nexus_client::Error::Core(core)) if no_login(core.status, core.code.as_deref()) => return Ok(None),
                Err(nexus_client::Error::Core(core)) if core.status < 500 => return Err(core.message),
                Err(why) => eprintln!("nexus-host: Nexus gave no answer about this session's plan login: {why}"),
            }
        }
        Err(UNREACHABLE.into())
    }
}

/// Whether a refusal says that no login is named here. Nexus gives a login only to a machine with its own key, so a
/// machine that runs on another key (`not_machine_token`) goes on as it did before.
fn no_login(status: u16, code: Option<&str>) -> bool {
    status == 404 || (status == 403 && code == Some("not_machine_token"))
}

/// The answer, when it is for `maker`. The error of an answer this host cannot read says nothing of what it held.
fn read(answer: Value, maker: &str) -> Result<Option<PlanLogin>, String> {
    let login: PlanLogin =
        serde_json::from_value(answer).map_err(|_| "Nexus answered with a plan login this host can't read")?;
    if login.token.is_empty() {
        return Err("Nexus answered with an empty plan login".into());
    }
    if login.maker == "chatgpt" && login.account_id.as_deref().is_none_or(str::is_empty) {
        return Err("Nexus answered with a ChatGPT login that names no account".into());
    }
    Ok((login.maker == maker).then_some(login))
}

/// Which token each session's agent started on, by its version: never the token. In memory only: an agent and its turn
/// end with the host, and the next start asks again.
#[derive(Debug, Default)]
pub struct Given(Mutex<HashMap<String, (SessionAgent, String)>>);

impl Given {
    fn all(&self) -> std::sync::MutexGuard<'_, HashMap<String, (SessionAgent, String)>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Records how the session's agent starts now: on the token that `version` names, or on none.
    pub fn started(&self, thread: &str, agent: SessionAgent, version: Option<String>) {
        match version {
            Some(version) => {
                self.all().insert(thread.into(), (agent, version));
            }
            None => {
                self.all().remove(thread);
            }
        }
    }

    /// Whether this run of the host had a login for `agent` before.
    pub fn has(&self, agent: SessionAgent) -> bool {
        self.all().values().any(|(given, _)| *given == agent)
    }

    /// The agent and token version of a session whose turn ended with `error`, when the error says that the maker
    /// refused the token. Claude Code only: Codex asks for a new token itself ([`crate::codex_login`]).
    pub fn refused(&self, thread: &str, error: &str) -> Option<(SessionAgent, String)> {
        let given = reads_refused(error).then(|| self.all().get(thread).cloned()).flatten();
        given.filter(|(agent, _)| *agent == SessionAgent::Claude)
    }
}

/// Claude Code's words for a token Anthropic refused.
fn reads_refused(error: &str) -> bool {
    nexus_workbench::rotate::reads_signed_out(error)
        || error.contains("authentication_error")
        || error.contains("API Error: 401")
}

/// What the session says once its login was refused.
pub fn ended(agent: SessionAgent) -> String {
    format!(
        "The plan login of this {} session was refused. Connect it again in Nexus's settings, then send your message \
         again. Nexus did not use another login and did not change who pays.",
        nexus_workbench::driver::label(agent)
    )
}

#[cfg(test)]
#[path = "plan_login_tests.rs"]
mod tests;
