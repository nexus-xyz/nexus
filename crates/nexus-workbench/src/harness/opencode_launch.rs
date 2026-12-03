//! Startup checks for the authenticated app MCP server.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::OnceCell;

use super::opencode::CONFIG_VAR;
use super::opencode_mcp::app_server_name;
use crate::acp::AppHttpProbe;
use crate::local_provider::{jsonc, read_native_config};
use crate::process::Spawn;

pub(crate) const HTTP_UNAVAILABLE: &str =
    "This OpenCode version cannot take Nexus's subsession and terminal tools. Update OpenCode to use them.";

pub(crate) const HTTP_UNCHECKED: &str = "Nexus could not check OpenCode this time. This session uses OpenCode's shell. Nexus will try again at the next start.";

pub(crate) fn http_probe(result: &Value) -> AppHttpProbe {
    AppHttpProbe {
        supported: result.pointer("/agentCapabilities/mcpCapabilities/http") == Some(&Value::Bool(true)),
        version: result
            .pointer("/agentInfo/version")
            .and_then(Value::as_str)
            .map(String::from),
        stale: Arc::default(),
    }
}

#[derive(Eq, Hash, PartialEq)]
struct Binary {
    path: PathBuf,
    modified: Option<SystemTime>,
    size: u64,
}

impl Binary {
    fn read(path: PathBuf) -> Option<Self> {
        let path = path.canonicalize().ok()?;
        let info = path.metadata().ok()?;
        info.is_file().then(|| Self {
            path,
            modified: info.modified().ok(),
            size: info.len(),
        })
    }
}

type Entry = Arc<OnceCell<AppHttpProbe>>;

#[derive(Default)]
struct HttpCache(Mutex<HashMap<Binary, Entry>>);

impl HttpCache {
    async fn check(&self, spawn: &Spawn, deadline: Duration) -> Option<AppHttpProbe> {
        let path = spawn.cwd.join(&spawn.program);
        let binary = tokio::task::spawn_blocking(move || Binary::read(path))
            .await
            .ok()
            .flatten();
        if let Some(binary) = binary {
            let entry = {
                let mut cache = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let entry = cache.entry(binary).or_default();
                if entry.get().is_some_and(|probe| probe.stale.load(Ordering::Relaxed)) {
                    *entry = Arc::default();
                }
                entry.clone()
            };
            entry
                .get_or_try_init(|| async { probe_http(spawn, deadline).await.ok_or(()) })
                .await
                .ok()
                .cloned()
        } else {
            probe_http(spawn, deadline).await
        }
    }
}

/// A confirmed reply is shared by runs of this build. Failures leave the entry open for the next start.
pub(crate) async fn check_http(spawn: &Spawn) -> Option<AppHttpProbe> {
    static CACHE: LazyLock<HttpCache> = LazyLock::new(HttpCache::default);
    CACHE.check(spawn, Duration::from_secs(10)).await
}

fn probe_spawn(spawn: &Spawn) -> Spawn {
    let mut probe = spawn.clone();
    probe.env.retain(|key, _| {
        !key.eq_ignore_ascii_case(CONFIG_VAR)
            && !key.to_ascii_uppercase().starts_with("NEXUS_")
            && !crate::credential_env::stripped(key)
    });
    probe.env.insert("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into());
    probe.env.insert("OPENCODE_CONFIG_PROJECT_DISABLE".into(), "1".into());
    probe.env.insert("OPENCODE_DISABLE_AUTOUPDATE".into(), "1".into());
    probe.env.insert("OPENCODE_DISABLE_MODELS_FETCH".into(), "1".into());
    probe
}

/// This process never opens an ACP session. Only successful initialize replies are conclusive.
async fn probe_http(spawn: &Spawn, deadline: Duration) -> Option<AppHttpProbe> {
    let mut child = crate::process::spawn(&probe_spawn(spawn)).ok()?;
    let pid = child.id();
    let probe = async {
        let (Some(mut input), Some(output), Some(mut errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return None;
        };
        let request =
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": crate::acp::initialize_params()});
        let hello = async {
            if input.write_all(format!("{request}\n").as_bytes()).await.is_err() {
                return None;
            }
            let mut lines = crate::lines::Lines::new(BufReader::new(output), 256 * 1024, "OpenCode ACP probe");
            let mut line = Vec::new();
            while matches!(lines.next(&mut line).await, Ok(n) if n > 0) {
                if let Ok(reply) = serde_json::from_slice::<Value>(&line)
                    && reply["id"] == 1
                {
                    return reply.get("result").filter(|result| result.is_object()).map(http_probe);
                }
                line.clear();
            }
            None
        };
        let drain = async {
            let _ = tokio::io::copy(&mut errors, &mut tokio::io::sink()).await;
            std::future::pending::<()>().await;
        };
        tokio::select! {
            supported = hello => supported,
            () = drain => None,
        }
    };
    let supported = tokio::time::timeout(deadline, probe).await.ok().flatten();
    crate::process::kill(pid);
    let _ = child.wait().await;
    supported
}

fn check_config(contents: &str, source: &str) -> Result<(), String> {
    let config = jsonc(contents).ok_or_else(|| {
        format!("Nexus could not read OpenCode's app tool settings because {source} is not valid JSON.")
    })?;
    let mcp = &config["mcp"];
    for name in [mcp, &mcp["servers"]]
        .into_iter()
        .filter_map(Value::as_object)
        .flat_map(|servers| servers.keys())
    {
        if name.contains("{env:") || name.contains("{file:") {
            return Err(format!(
                "Nexus skipped its app tools because {source} uses a variable or file reference as an MCP server name."
            ));
        }
        if app_server_name(name) {
            return Err(format!(
                "Rename {name} in {source} to use Nexus's subsession and terminal tools in OpenCode."
            ));
        }
    }
    Ok(())
}

/// Check server keys in the config files the process can load. File contents stay on the host.
pub(crate) fn check_app_config(spawn: &Spawn, roots: &crate::opencode_config::Roots) -> Result<(), String> {
    let env = &spawn.env;
    if let Some(config) = env.get(CONFIG_VAR).filter(|config| !config.trim().is_empty()) {
        check_config(config, CONFIG_VAR)?;
    }
    for path in crate::opencode_config::files(env, &spawn.cwd, roots).paths {
        let source = || path.display().to_string();
        let contents = read_native_config(&path)
            .map_err(|_| format!("Nexus skipped its app tools because it could not read {}.", source()))?;
        if let Some(contents) = contents {
            check_config(&contents, &source())?;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "opencode_launch_tests.rs"]
mod tests;
