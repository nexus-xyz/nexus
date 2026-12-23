use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use nexus_agents::Agent;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite};

use super::{subscription_env, vibe_acp_program};
use crate::agents::acp_probe::{self, Peer, setting};
use crate::models::{Effort, Model};

#[path = "vibe_probe_dir.rs"]
mod probe_dir;
use probe_dir::ProbeDir;

const NO_CATALOG: &str = "Vibe did not list its models.";
const SIGN_IN: &str = "Vibe did not list its models. It asks for a Mistral sign-in.";

pub(super) async fn discover(
    program: &Path,
    path: &str,
    env: Option<&HashMap<String, String>>,
) -> io::Result<Option<Vec<Model>>> {
    let mut env = env.cloned().unwrap_or_else(|| std::env::vars().collect());
    crate::remove_env_var(&mut env, "PATH");
    env.insert("PATH".into(), path.into());
    let program = vibe_acp_program(program, &env, &std::env::current_dir()?).map_err(io::Error::other)?;
    subscription_env(&mut env);
    for name in [
        "VIBE_ENABLE_MCP",
        "VIBE_ENABLE_CONNECTORS",
        "VIBE_SESSION_LOGGING__ENABLED",
    ] {
        env.retain(|key, _| !key.eq_ignore_ascii_case(name));
        env.insert(name.into(), "false".into());
    }
    let dir = ProbeDir::new()?;
    let root = dir.path().canonicalize()?;
    let cwd = root.join("work");
    let scratch = root.join("tmp");
    std::fs::create_dir(&cwd)?;
    std::fs::create_dir(&scratch)?;
    #[cfg(unix)]
    let tree = ProbeTree::mark(&mut env);
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut command = crate::command(&program);
    command.env_clear().envs(env).current_dir(&cwd);
    // Vibe puts ephemeral session storage in the process's temporary directory.
    command.env("TMPDIR", &scratch);
    #[cfg(windows)]
    command.env("TEMP", &scratch).env("TMP", &scratch);
    let (mut child, mut peer) = acp_probe::spawn(Agent::Vibe, command, deadline).await?;
    let opened = tokio::time::timeout_at(deadline.into(), open_catalog(&mut peer, &cwd)).await;
    if let Ok(Ok(snapshot)) = &opened
        && let Some(session) = snapshot["sessionId"].as_str().filter(|id| !id.is_empty())
    {
        let close_by = deadline.min(Instant::now() + Duration::from_secs(1));
        let _ = tokio::time::timeout_at(close_by.into(), peer.ask("session/close", json!({"sessionId":session}))).await;
    }
    let ended = child.kill().await;
    #[cfg(unix)]
    drop(tree);
    ended?;
    let opened =
        opened.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Vibe did not list its models in time."))??;
    let models = read_models(&opened);
    if models.is_empty() {
        return Err(io::Error::other(NO_CATALOG));
    }
    Ok(Some(models))
}

// A child can leave the probe's process group. Keep an inherited mark until cleanup.
#[cfg(unix)]
struct ProbeTree(String);

#[cfg(unix)]
impl ProbeTree {
    const ENV: &str = "NEXUS_VIBE_CATALOG_PROBE";

    fn mark(env: &mut HashMap<String, String>) -> Self {
        let mark = uuid::Uuid::new_v4().to_string();
        env.insert(Self::ENV.into(), mark.clone());
        Self(mark)
    }
}

#[cfg(unix)]
impl Drop for ProbeTree {
    fn drop(&mut self) {
        use nix::sys::signal::{Signal, kill};
        use nix::unistd::Pid;

        for pid in nexus_process_tree::with_env(Self::ENV, |value| value == self.0) {
            if nexus_process_tree::has_env(pid, Self::ENV, &self.0)
                && let Ok(pid) = i32::try_from(pid)
            {
                let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
            }
        }
    }
}

async fn open_catalog(
    peer: &mut Peer<impl AsyncWrite + Unpin, impl AsyncBufRead + Unpin>,
    cwd: &Path,
) -> io::Result<Value> {
    let unavailable = || io::Error::other(NO_CATALOG);
    let capabilities = json!({"_meta":{"auth-status-cli-oidc":true}});
    peer.initialize(capabilities).await?.ok_or_else(unavailable)?;
    // Vibe can load an API key from its own storage even after we remove it from the environment.
    let auth = peer
        .ask("_auth/status", json!({}))
        .await?
        .result()
        .ok_or_else(unavailable)?;
    match (auth["authState"].as_str(), auth["authenticated"].as_bool()) {
        (Some("cli_oidc" | "auth_not_required"), Some(true)) => {}
        (Some("signed_out"), _) => return Err(io::Error::other(SIGN_IN)),
        _ => {
            return Err(io::Error::other(
                "Vibe did not list its models. Use a Mistral plan sign-in to read them.",
            ));
        }
    }
    let opened = peer.open(cwd).await?;
    if opened
        .error()
        .is_some_and(|error| error["code"] == -32000 && error["message"] == "Sign in to Mistral to continue.")
    {
        return Err(io::Error::other(SIGN_IN));
    }
    opened.result().ok_or_else(unavailable)
}

fn read_models(reply: &Value) -> Vec<Model> {
    let Some(setting_model) = setting(reply, "model") else {
        return Vec::new();
    };
    let current = setting_model["currentValue"].as_str();
    let mut seen = HashSet::new();
    let mut models: Vec<_> = setting_model["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|choice| {
            let id = choice["value"].as_str()?;
            if id.is_empty() || !seen.insert(id) {
                return None;
            }
            let efforts = model_efforts(reply, Some(choice), current == Some(id));
            Some(Model {
                id: id.into(),
                name: choice["name"].as_str().unwrap_or(id).into(),
                efforts,
                synthetic_default: false,
                resolved_id: None,
                fast: false,
            })
        })
        .collect();
    // The picker's Default row names the first model when every row has a selectable model id.
    let Some(default) = models.iter().position(|model| Some(model.id.as_str()) == current) else {
        return Vec::new();
    };
    models[..=default].rotate_right(1);
    models
}

fn model_efforts(reply: &Value, choice: Option<&Value>, current: bool) -> Vec<Effort> {
    let mut efforts: Vec<_> = match choice.and_then(|choice| choice.pointer("/_meta/thinking_levels")) {
        Some(levels) => levels
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(effort)
            .collect(),
        None if current => setting(reply, "thinking")
            .and_then(|thinking| thinking["options"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|level| level["value"].as_str())
            .filter_map(effort)
            .collect(),
        None => Vec::new(),
    };
    efforts.sort_unstable();
    efforts.dedup();
    efforts
}

/// The available levels reported for the active model in a Vibe ACP snapshot.
pub fn vibe_current_thinking(reply: &Value) -> Option<(&str, Vec<Effort>)> {
    let model = setting(reply, "model")?;
    let current = model["currentValue"].as_str().filter(|id| !id.is_empty())?;
    let choice = model["options"]
        .as_array()
        .and_then(|options| options.iter().find(|option| option["value"] == current));
    Some((current, model_efforts(reply, choice, true)))
}

fn effort(value: &str) -> Option<Effort> {
    if value == "off" {
        Some(Effort::Disabled)
    } else {
        Effort::parse(value)
    }
}

#[cfg(test)]
#[path = "vibe_models_tests.rs"]
mod tests;
