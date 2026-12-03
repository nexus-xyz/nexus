//! Startup checks for the authenticated app MCP server.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader};

use super::opencode_mcp::app_server_name;
use crate::local_provider::{jsonc, read_native_config};
use crate::process::Spawn;

pub(crate) const HTTP_UNAVAILABLE: &str =
    "This OpenCode version cannot take Nexus's subsession and terminal tools. Update OpenCode to use them.";

pub(crate) fn advertises_http(result: &Value) -> bool {
    result.pointer("/agentCapabilities/mcpCapabilities/http") == Some(&Value::Bool(true))
}

/// Ask before choosing the real run's startup rules. This process never opens an ACP session.
pub(crate) async fn supports_http(spawn: &Spawn) -> bool {
    let mut probe = spawn.clone();
    probe.env.remove("OPENCODE_CONFIG_CONTENT");
    probe.env.insert("OPENCODE_DISABLE_PROJECT_CONFIG".into(), "1".into());
    probe.env.insert("OPENCODE_CONFIG_PROJECT_DISABLE".into(), "1".into());
    let Ok(mut child) = crate::process::spawn(&probe) else {
        return false;
    };
    let pid = child.id();
    let probe = async {
        let (Some(mut input), Some(output), Some(mut errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return false;
        };
        let request =
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": crate::acp::initialize_params()});
        let hello = async {
            if input.write_all(format!("{request}\n").as_bytes()).await.is_err() {
                return false;
            }
            let mut lines = crate::lines::Lines::new(BufReader::new(output), 256 * 1024, "OpenCode ACP probe");
            let mut line = Vec::new();
            while matches!(lines.next(&mut line).await, Ok(n) if n > 0) {
                if let Ok(reply) = serde_json::from_slice::<Value>(&line)
                    && reply["id"] == 1
                {
                    return advertises_http(&reply["result"]);
                }
                line.clear();
            }
            false
        };
        let drain = async {
            let _ = tokio::io::copy(&mut errors, &mut tokio::io::sink()).await;
            std::future::pending::<()>().await;
        };
        tokio::select! {
            supported = hello => supported,
            () = drain => false,
        }
    };
    let supported = tokio::time::timeout(Duration::from_secs(10), probe)
        .await
        .unwrap_or(false);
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
    if env
        .get("OPENCODE_CONFIG_CONTENT")
        .is_some_and(|config| names_app(config))
    {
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
