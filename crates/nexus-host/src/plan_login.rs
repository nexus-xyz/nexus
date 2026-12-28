//! The ChatGPT login of a cloud machine's session. A person connects their own plan to Nexus once, and Nexus keeps it for
//! them. A Claude login never comes this way: the person's own app gives it ([`crate::plan_from_app`]). The host asks here
//! only whether Claude may still start on it ([`FromNexus::allows_claude`]). The session names
//! the login it runs on, and the host asks Nexus for it at each start of the agent, with the
//! machine's own Nexus key:
//!
//! `POST /v1/cloud/machines/{machineId}/plan-login` with `{}`, or `{ "refused": version }` for a token that the plan's
//! maker refused, answered `{ "maker", "loginId", "token", "version" }`, with `account`, `accountId` and `plan` for
//! ChatGPT.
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
const ANSWER_WAIT: Duration = Duration::from_secs(10);

/// How long a start asks again while Nexus gives no answer: longer than a restart of Nexus takes.
const ASKS_FOR: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 30 });

/// The pause after the first try with no answer. Each later one is twice as long, up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(4);

/// What the session says when Nexus gave no answer.
pub const UNREACHABLE: &str = "Could not reach Nexus, so the agent did not start. Nothing changed about who pays. Send \
                               your message again.";

/// A login's token, for one start of one agent. Its `Debug` holds no token.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanLogin {
    maker: String,
    /// Names the login. A renewal that names another one is for another account. None from an older Nexus.
    #[serde(default)]
    pub login_id: Option<String>,
    pub token: String,
    /// Names the token without holding it: what `refused` sends back.
    pub version: String,
    /// Names the account that the login holds: connected again, it can hold another one. None from an older Nexus.
    #[serde(default)]
    pub account: Option<String>,
    /// ChatGPT's workspace, which Codex takes beside the token.
    #[serde(default)]
    pub account_id: Option<String>,
    /// ChatGPT's plan, when OpenAI told it.
    #[serde(default)]
    pub plan: Option<String>,
    /// The session the login is for. None from an older Nexus.
    #[serde(default)]
    session_id: Option<String>,
}

/// What Nexus says of a session on the Claude plan that the person's own device keeps: no token, it has none.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnDevice {
    maker: String,
    #[serde(default)]
    on_device: bool,
    #[serde(default)]
    session_id: Option<String>,
}

/// What a start says when Nexus names no Claude plan for this machine's session.
const NOT_ON_CLAUDE: &str = "This session does not run on your Claude plan any more, so Claude did not start. Nothing \
                             changed about who pays. Start a new session to use the plan.";

/// What a start says when the answer is for another session than the one this machine was made for.
const OTHER_SESSION: &str = "Nexus answered with another session's plan login, so the agent did not start.";

impl PlanLogin {
    /// Whether `other` is this login, with this or another token.
    pub fn is_same_login(&self, other: &PlanLogin) -> bool {
        let same_account = match (&self.account, &other.account) {
            (Some(mine), Some(theirs)) => mine == theirs,
            _ => true,
        };
        self.login_id == other.login_id && self.account_id == other.account_id && same_account
    }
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
    dir: PathBuf,
    credentials: PathBuf,
}

impl FromNexus {
    /// The source for the host whose folder is `dir`.
    pub fn in_dir(dir: &Path) -> FromNexus {
        FromNexus {
            dir: dir.to_path_buf(),
            credentials: dir.join(nexus_credentials::machine_key::CREDENTIALS_FILE),
        }
    }

    /// The login `agent` starts on. None: Nexus did not mark this machine as one on a stored login (`planLogin` in
    /// `cloud.json`), so nothing is asked, or the session's login is for another maker's agent. An error is why the agent must not start, and never holds a token.
    pub async fn fetch(&self, agent: SessionAgent, refused: Option<&str>) -> Result<Option<PlanLogin>, String> {
        let Some(maker) = maker_of(agent) else {
            return Ok(None);
        };
        let Some(file) = crate::plan_from_app::marked_file(&self.dir) else {
            return Ok(None);
        };
        let Some(answer) = self.ask(&file, refused).await? else {
            return Ok(None);
        };
        let login = read(answer, maker)?;
        if let Some(login) = &login {
            same_session(&file, login.session_id.as_deref())?;
        }
        Ok(login)
    }

    /// Whether Claude may start now on the login that the person's own app gave this machine: asked at each start. An error
    /// is why not. No answer is a no.
    pub async fn allows_claude(&self) -> Result<(), String> {
        let file = crate::plan_from_app::marked_file(&self.dir).ok_or(NOT_ON_CLAUDE)?;
        let answer = self.ask(&file, None).await?.ok_or(NOT_ON_CLAUDE)?;
        let said: OnDevice = serde_json::from_value(answer).map_err(|_| NOT_ON_CLAUDE)?;
        if said.maker != "claude" || !said.on_device {
            return Err(NOT_ON_CLAUDE.into());
        }
        same_session(&file, said.session_id.as_deref())
    }

    /// Nexus's answer about the login of this machine's session. None: it names none. With no answer it asks again, for
    /// [`ASKS_FOR`].
    async fn ask(&self, file: &CloudFile, refused: Option<&str>) -> Result<Option<Value>, String> {
        tokio::time::timeout(ASKS_FOR, self.ask_until_answered(file, refused))
            .await
            .unwrap_or_else(|_| Err(UNREACHABLE.into()))
    }

    async fn ask_until_answered(&self, file: &CloudFile, refused: Option<&str>) -> Result<Option<Value>, String> {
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
        let mut pause = FIRST_PAUSE;
        loop {
            // Inline, so scripts/api-requirement.mjs reads the operation (`POST /v1/cloud/machines/{}/plan-login`).
            let answer = client
                .post(
                    &format!("/v1/cloud/machines/{}/plan-login", file.machine_id),
                    ask.clone(),
                )
                .await;
            match answer {
                Ok(answer) => return Ok(Some(answer)),
                Err(nexus_client::Error::Core(core)) if no_login(core.status, core.code.as_deref()) => return Ok(None),
                Err(nexus_client::Error::Core(core)) if core.status < 500 && core.status != 429 => {
                    return Err(core.message);
                }
                Err(why) => eprintln!("nexus-host: Nexus gave no answer about this session's plan login: {why}"),
            }
            tokio::time::sleep(pause).await;
            pause = (pause * 2).min(LONGEST_PAUSE);
        }
    }
}

/// Refuses an answer for another session than the one the machine's mark names.
fn same_session(file: &CloudFile, answered: Option<&str>) -> Result<(), String> {
    match (file.plan_login_session.as_deref(), answered) {
        (Some(mine), Some(theirs)) if mine != theirs => Err(OTHER_SESSION.into()),
        _ => Ok(()),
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
