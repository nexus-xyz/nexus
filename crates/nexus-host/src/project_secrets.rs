//! A project's secrets on a cloud machine (nexus-workbench `project_env`). The host asks Nexus for them just in time,
//! with the machine's own Nexus key, each time a process that needs them starts:
//!
//! `POST /v1/cloud/machines/{machineId}/secrets` with `{ "phase": "setup" | "run" }`, answered
//! `{ "projectId", "phase", "env": { NAME: value } }`.
//!
//! `setup` is for the project's setup script: the organization's and the project's secrets. `run` is for
//! `.agents/resume` and the agents: the person's own too. Nexus decides the project from its own records, never from
//! this machine. The values live only in memory and in the environment of the process that gets them: never in a
//! file, a log or a message. A machine with no project, Nexus with projects off, and an older Nexus all answer 404:
//! no secrets, and the process starts as before. On a person's own server (no `cloud.json`) nothing is asked.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::future::BoxFuture;
use nexus_client::Client;
use nexus_workbench::project_env::{self, Phase, Secrets};
use serde_json::{Value, json};

use crate::cloud::CloudFile;
use crate::files::Credentials;
use crate::secrets::HistorySecrets;

/// How long a setup's start waits for Nexus. A machine that boots after a sleep starts its host before the network is up
/// or its new sign-in arrived: Gateway brings that within 40 seconds or puts the machine back to sleep.
const WAIT: Duration = Duration::from_secs(60);

/// How long an agent's start waits for the same: a person may sit in front of it, so no longer than a wake needs.
const AGENT_WAIT: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 45 });

/// Between two tries.
const PAUSE: Duration = Duration::from_secs(1);

/// Why the secrets could not be had, in Nexus's words, and whether a later try may have them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refused {
    why: String,
    later: bool,
}

/// Asks Nexus for the machine's project secrets, from the host's folder (`cloud.json`, `credentials`).
#[derive(Clone)]
pub struct FromNexus {
    pub cloud: PathBuf,
    pub credentials: PathBuf,
    /// Where the host keeps the values that it takes out of what it sends. None: it takes none out.
    pub(crate) known: Option<HistorySecrets>,
}

impl FromNexus {
    /// The source for the host whose folder is `dir`.
    pub(crate) fn in_dir(dir: &Path, known: Option<HistorySecrets>) -> FromNexus {
        FromNexus {
            cloud: dir.join("cloud.json"),
            credentials: dir.join(nexus_credentials::machine_key::CREDENTIALS_FILE),
            known,
        }
    }

    /// The secrets for an agent's start, asked again for [`AGENT_WAIT`] while Nexus may still give them. Ok and empty
    /// when this is no cloud machine or the machine has no project. An error is why they could not be had, in Nexus's
    /// words: it never holds a value.
    pub async fn for_agent(&self) -> Result<Secrets, String> {
        until_answered(AGENT_WAIT, || self.ask(Phase::Run)).await
    }

    /// The secrets for `phase`, asked once. The key is read each time: a wake replaces it.
    async fn ask(&self, phase: Phase) -> Result<Secrets, Refused> {
        let Some(file) = CloudFile::load(&self.cloud) else {
            return Ok(Secrets::default());
        };
        let credentials = Credentials::load(&self.credentials).ok_or_else(|| Refused {
            why: "the machine has no Nexus key".into(),
            later: false,
        })?;
        let gateway = file
            .gateway_url
            .clone()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or_else(|| credentials.gateway.clone());
        let client = Client::new(crate::gateway::client_options(
            &gateway,
            Some(credentials.token.clone()),
        ));
        // Inline, so scripts/api-requirement.mjs reads the operation (`POST /v1/cloud/machines/{}/secrets`).
        let answer = client
            .post(
                &format!("/v1/cloud/machines/{}/secrets", file.machine_id),
                json!({ "phase": phase.as_str() }),
            )
            .await;
        match answer {
            Ok(answer) => {
                let secrets = secrets_in(&answer);
                if let Some(known) = &self.known {
                    known.remember_given(secrets.pairs().iter().map(|(_, value)| value.as_str()));
                }
                Ok(secrets)
            }
            Err(error) => refusal(error),
        }
    }
}

impl project_env::Source for FromNexus {
    fn env(&self, phase: Phase) -> BoxFuture<'static, Result<Secrets, String>> {
        let source = self.clone();
        Box::pin(async move { until_answered(WAIT, || source.ask(phase)).await })
    }
}

/// Asks with `ask` until it answers, or refuses for good, for at most `wait`. The last reason is the one that is told.
async fn until_answered<F>(wait: Duration, ask: impl Fn() -> F) -> Result<Secrets, String>
where
    F: Future<Output = Result<Secrets, Refused>>,
{
    let end = tokio::time::Instant::now() + wait;
    let mut last: Option<String> = None;
    loop {
        let why = match tokio::time::timeout_at(end, ask()).await {
            Ok(Ok(secrets)) => return Ok(secrets),
            Ok(Err(refused)) if !refused.later => return Err(refused.why),
            Ok(Err(refused)) => refused.why,
            Err(_) => return Err(last.unwrap_or_else(|| "Nexus did not answer".into())),
        };
        if last.is_none() {
            eprintln!(
                "nexus-host: the project's secrets are asked again for {} s: {why}",
                wait.as_secs()
            );
        }
        if tokio::time::Instant::now() + PAUSE >= end {
            return Err(why);
        }
        last = Some(why);
        tokio::time::sleep(PAUSE).await;
    }
}

/// The answer's `env`, as a process may take it ([`Secrets::new`]): a name that is not a usable variable, or a value
/// that is not text, is left out.
pub fn secrets_in(answer: &Value) -> Secrets {
    let pairs = answer
        .get("env")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string())));
    Secrets::new(pairs)
}

/// No secrets on a 404 (no project, projects off, an older Nexus) and on a setup check's machine asking for a run's
/// (`secrets_phase_refused`: it runs no agent). Anything else is why they could not be had. A later try may have them
/// when Nexus was not reached, is not ready (5xx), or did not take the key (401): a wake brings a new one.
fn refusal(error: nexus_client::Error) -> Result<Secrets, Refused> {
    match error {
        nexus_client::Error::Core(core) if core.status == 404 => Ok(Secrets::default()),
        nexus_client::Error::Core(core) if core.code.as_deref() == Some("secrets_phase_refused") => {
            Ok(Secrets::default())
        }
        nexus_client::Error::Core(core) => Err(Refused {
            later: core.status == 401 || core.status >= 500,
            why: core.message,
        }),
        other => Err(Refused {
            why: other.to_string(),
            later: true,
        }),
    }
}

/// Adds the run's secrets to an agent's environment: only names it does not have yet, so the host's own variables
/// and the person's `agent.env` win. Answers how many were added.
pub fn add_to(env: &mut std::collections::HashMap<String, String>, secrets: &Secrets) -> usize {
    let added = secrets.absent_from(|name| env.contains_key(name));
    let count = added.len();
    env.extend(added);
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_gives_only_usable_text_values() {
        let answer = json!({
            "projectId": "prj_1",
            "phase": "run",
            "env": { "NPM_TOKEN": "a", "PATH": "/evil", "NUMBER": 3, "LD_PRELOAD": "x.so" },
        });
        let secrets = secrets_in(&answer);
        assert_eq!(secrets.pairs(), [("NPM_TOKEN".to_string(), "a".to_string())]);
        assert!(secrets_in(&json!({})).is_empty());
    }

    #[test]
    fn a_404_or_a_checks_run_is_no_secrets_and_the_rest_fail() {
        let core = |status: u16, code: Option<&str>| {
            nexus_client::Error::Core(Box::new(nexus_client::CoreError {
                status,
                message: "said".into(),
                code: code.map(str::to_string),
                interval: None,
                details: None,
            }))
        };
        assert_eq!(
            refusal(core(404, Some("machine_has_no_project"))),
            Ok(Secrets::default())
        );
        assert_eq!(refusal(core(404, None)), Ok(Secrets::default()));
        assert_eq!(
            refusal(core(403, Some("secrets_phase_refused"))),
            Ok(Secrets::default())
        );
        let refused = |later: bool| {
            Err(Refused {
                why: "said".into(),
                later,
            })
        };
        assert_eq!(refusal(core(403, Some("not_machine_token"))), refused(false));
        assert_eq!(refusal(core(401, Some("invalid_credential"))), refused(true));
        assert_eq!(refusal(core(503, None)), refused(true));
    }

    /// `answers` one after the other, the last one again and again, and how many were asked.
    async fn asked(answers: Vec<Result<Secrets, Refused>>) -> (Result<Secrets, String>, usize) {
        let count = std::cell::Cell::new(0);
        let answer = until_answered(WAIT, || {
            let next = answers[count.get().min(answers.len() - 1)].clone();
            count.set(count.get() + 1);
            async move { next }
        })
        .await;
        (answer, count.get())
    }

    #[tokio::test(start_paused = true)]
    async fn a_setup_asks_again_until_nexus_answers_or_refuses_for_good() {
        let refused = |why: &str, later: bool| Err(Refused { why: why.into(), later });
        let secrets = Secrets::new([("NPM_TOKEN".to_string(), "npm".to_string())]);
        // The machine woke: Nexus is not reached, then the old key is refused, then the new one is there.
        let woke = vec![
            refused("no route", true),
            refused("signed out", true),
            Ok(secrets.clone()),
        ];
        assert_eq!(asked(woke).await, (Ok(secrets), 3));
        // No project, and a refusal that stays: asked once.
        assert_eq!(asked(vec![Ok(Secrets::default())]).await, (Ok(Secrets::default()), 1));
        assert_eq!(
            asked(vec![refused("not yours", false)]).await,
            (Err("not yours".into()), 1)
        );
        // It ends, with the last reason.
        let began = tokio::time::Instant::now();
        let (answer, times) = asked(vec![refused("no route", true), refused("signed out", true)]).await;
        assert_eq!(answer, Err("signed out".into()));
        assert!(
            times > 10 && began.elapsed() <= WAIT,
            "{times} in {:?}",
            began.elapsed()
        );
        // An answer that never comes ends too.
        let began = tokio::time::Instant::now();
        let never = until_answered(WAIT, std::future::pending).await;
        assert_eq!(never, Err("Nexus did not answer".into()));
        assert_eq!(began.elapsed(), WAIT);
    }

    #[test]
    fn an_agent_keeps_its_own_variables() {
        let mut env = std::collections::HashMap::from([("GH_TOKEN".to_string(), "mine".to_string())]);
        let secrets = Secrets::new([
            ("GH_TOKEN".to_string(), "project".to_string()),
            ("NPM_TOKEN".to_string(), "npm".to_string()),
        ]);
        assert_eq!(add_to(&mut env, &secrets), 1);
        assert_eq!(env["GH_TOKEN"], "mine");
        assert_eq!(env["NPM_TOKEN"], "npm");
    }

    #[tokio::test]
    async fn a_host_that_is_no_cloud_machine_asks_nothing() {
        let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let source = FromNexus::in_dir(dir.path(), None);
        assert_eq!(source.for_agent().await, Ok(Secrets::default()));
        // A cloud machine without its Nexus key cannot ask, and says so.
        std::fs::write(dir.path().join("cloud.json"), r#"{"machineId":"cm_1"}"#).unwrap_or_else(|e| panic!("{e}"));
        let why = source.for_agent().await.err().unwrap_or_default();
        assert!(why.contains("no Nexus key"), "{why}");
    }
}
