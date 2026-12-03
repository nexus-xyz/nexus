//! Startup checks for the authenticated app MCP server.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::OnceCell;

use super::opencode::CONFIG_VAR;
use super::opencode_mcp::app_server_name;
use crate::local_provider::{jsonc, read_native_config};
use crate::process::Spawn;

pub(crate) const HTTP_UNAVAILABLE: &str =
    "This OpenCode version cannot take Nexus's subsession and terminal tools. Update OpenCode to use them.";

pub(crate) fn advertises_http(result: &Value) -> bool {
    result.pointer("/agentCapabilities/mcpCapabilities/http") == Some(&Value::Bool(true))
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

type Capability = Arc<AtomicBool>;
type Entry = Arc<OnceCell<Capability>>;

#[derive(Default)]
struct HttpCache(Mutex<HashMap<Binary, Entry>>);

impl HttpCache {
    async fn supported(&self, spawn: &Spawn, deadline: Duration) -> Option<Capability> {
        let path = spawn.cwd.join(&spawn.program);
        let binary = tokio::task::spawn_blocking(move || Binary::read(path))
            .await
            .ok()
            .flatten();
        let check = || async {
            probe_http(spawn, deadline)
                .await
                .map(|supported| Arc::new(AtomicBool::new(supported)))
        };
        let answer = if let Some(binary) = binary {
            let entry = {
                let mut cache = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                cache.entry(binary).or_default().clone()
            };
            entry
                .get_or_try_init(|| async { check().await.ok_or(()) })
                .await
                .ok()
                .cloned()
        } else {
            check().await
        };
        answer.filter(|supported| supported.load(Ordering::Relaxed))
    }
}

/// A confirmed reply is shared by runs of this build. Failures leave the entry open for the next start.
pub(crate) async fn supports_http(spawn: &Spawn) -> Option<Capability> {
    static CACHE: LazyLock<HttpCache> = LazyLock::new(HttpCache::default);
    CACHE.supported(spawn, Duration::from_secs(10)).await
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
async fn probe_http(spawn: &Spawn, deadline: Duration) -> Option<bool> {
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
                    return reply
                        .get("result")
                        .filter(|result| result.is_object())
                        .map(advertises_http);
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

fn names_app(contents: &str) -> bool {
    jsonc(contents).is_none_or(|config| {
        let mcp = &config["mcp"];
        [mcp, &mcp["servers"]]
            .into_iter()
            .filter_map(Value::as_object)
            .any(|servers| {
                servers
                    .keys()
                    .any(|name| app_server_name(name) || name.contains("{env:") || name.contains("{file:"))
            })
    })
}

/// Check server keys in the config files the process can load. File contents stay on the host.
pub(crate) fn config_names_app(spawn: &Spawn) -> bool {
    let env = &spawn.env;
    if env.get(CONFIG_VAR).is_some_and(|config| names_app(config)) {
        return true;
    }
    let home = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(PathBuf::from);
    let user = env
        .get("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|path| path.join(".config")));
    let mut dirs = Vec::new();
    if let Some(user) = user {
        dirs.push(user.join("opencode"));
    }
    if let Some(home) = home {
        dirs.push(home.join(".opencode"));
    }
    if let Some(dir) = env.get("OPENCODE_CONFIG_DIR") {
        dirs.push(spawn.cwd.join(dir));
    }
    #[cfg(target_os = "linux")]
    dirs.push(PathBuf::from("/etc/opencode"));
    #[cfg(target_os = "macos")]
    dirs.push(PathBuf::from("/Library/Application Support/opencode"));
    #[cfg(windows)]
    if let Some(dir) = env.get("ProgramData") {
        dirs.push(PathBuf::from(dir).join("opencode"));
    }
    let project_disabled = env
        .get("OPENCODE_CONFIG_PROJECT_DISABLE")
        .or_else(|| env.get(crate::claude_trust::OPENCODE_PROJECT_CONFIG_OFF))
        .is_some_and(|value| matches!(value.to_ascii_lowercase().as_str(), "1" | "true"));
    if !project_disabled {
        for dir in spawn.cwd.ancestors() {
            dirs.push(dir.to_path_buf());
            dirs.push(dir.join(".opencode"));
        }
    }
    let files = dirs
        .into_iter()
        .flat_map(|dir| ["opencode.json", "opencode.jsonc"].map(move |file| dir.join(file)))
        .chain(env.get("OPENCODE_CONFIG").map(|file| spawn.cwd.join(file)));
    files.into_iter().any(|path| match read_native_config(&path) {
        Ok(contents) => contents.is_some_and(|contents| names_app(&contents)),
        Err(_) => true,
    })
}

#[cfg(all(test, unix))]
#[path = "opencode_launch_tests.rs"]
mod tests;
