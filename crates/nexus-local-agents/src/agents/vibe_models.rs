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
    let dir = ProbeDir::new(&mut env)?;
    let root = dir.path().canonicalize()?;
    let cwd = root.join("work");
    let scratch = root.join("tmp");
    std::fs::create_dir(&cwd)?;
    std::fs::create_dir(&scratch)?;
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut command = crate::command(&program);
    command.env_clear().envs(env).current_dir(&cwd);
    // Vibe puts ephemeral session storage in the process's temporary directory.
    command.env("TMPDIR", &scratch);
    #[cfg(windows)]
    command.env("TEMP", &scratch).env("TMP", &scratch);
    let command = crate::output::async_probe(Agent::Vibe, command, false, deadline).await?;
    let (mut child, mut peer) = acp_probe::spawn(command, deadline)?;
    let opened = tokio::time::timeout_at(deadline.into(), open_catalog(&mut peer, &cwd)).await;
    if let Ok(Ok(snapshot)) = &opened
        && let Some(session) = snapshot["sessionId"].as_str().filter(|id| !id.is_empty())
    {
        let close_by = deadline.min(Instant::now() + Duration::from_secs(1));
        let _ = tokio::time::timeout_at(close_by.into(), peer.ask("session/close", json!({"sessionId":session}))).await;
    }
    if let Err(error) = child.kill().await {
        log::warn!("Could not end the Vibe catalog probe: {error}");
    }
    dir.finish().await;
    let opened =
        opened.map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Vibe did not list its models in time."))??;
    let models = read_models(&opened);
    if models.is_empty() {
        return Err(io::Error::other(NO_CATALOG));
    }
    Ok(Some(models))
}

async fn open_catalog(
    peer: &mut Peer<impl AsyncWrite + Unpin, impl AsyncBufRead + Unpin>,
    cwd: &Path,
) -> io::Result<Value> {
    let unavailable = || io::Error::other(NO_CATALOG);
    peer.initialize(json!({})).await?.ok_or_else(unavailable)?;
    let opened = peer.open(cwd).await?;
    if opened.error().is_some_and(|error| error["code"] == -32000) {
        return Err(io::Error::other(SIGN_IN));
    }
    opened.result().ok_or_else(unavailable)
}

fn read_models(reply: &Value) -> Vec<Model> {
    let Some(setting_model) = setting(reply, "model") else {
        return Vec::new();
    };
    let Some(current) = setting_model["currentValue"].as_str().filter(|model| !model.is_empty()) else {
        return Vec::new();
    };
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
            let efforts = model_efforts(reply, choice, current == id);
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
    // The picker's Default row names the first model unless the catalog has a Default entry.
    if let Some(default) = models.iter().position(|model| model.id == current) {
        models[..=default].rotate_right(1);
    } else if !models.is_empty() {
        models.insert(
            0,
            Model {
                id: "default".into(),
                name: "Default".into(),
                efforts: Vec::new(),
                synthetic_default: true,
                resolved_id: Some(current.into()),
                fast: false,
            },
        );
    }
    models
}

fn model_efforts(reply: &Value, choice: &Value, current: bool) -> Vec<Effort> {
    let mut efforts: Vec<_> = match choice.pointer("/_meta/thinking_levels").and_then(Value::as_array) {
        Some(levels) => levels
            .iter()
            .filter_map(Value::as_str)
            .filter_map(vibe_effort)
            .collect(),
        None if current => setting(reply, "thinking")
            .and_then(|thinking| thinking["options"].as_array())
            .into_iter()
            .flatten()
            .flat_map(|option| {
                option["options"]
                    .as_array()
                    .map_or_else(|| std::slice::from_ref(option), Vec::as_slice)
            })
            .filter_map(|level| level["value"].as_str())
            .filter_map(vibe_effort)
            .collect(),
        None => Vec::new(),
    };
    efforts.sort_unstable();
    efforts.dedup();
    efforts
}

pub fn vibe_effort(value: &str) -> Option<Effort> {
    if value == "off" {
        Some(Effort::Disabled)
    } else {
        Effort::parse(value)
    }
}

#[cfg(test)]
#[path = "vibe_models_tests.rs"]
mod tests;
