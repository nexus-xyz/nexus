use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use nexus_agent_memory::tools::SHARING_ENV;
use serde_json::json;

use super::{BUILTIN, McpServer, NEXUS_OFF_VAR, SERVE_ARG, TOKEN_VAR, URL_VAR};

/// Recognize the Nexus MCP command regardless of the name assigned to the server.
pub fn is_nexus_command(command: &str, first_arg: Option<&str>) -> bool {
    let program = command
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let program = program
        .strip_suffix(".exe")
        .or_else(|| program.strip_suffix(".cmd"))
        .unwrap_or(&program);
    match first_arg {
        Some("mcp") => program == "nexus",
        Some(SERVE_ARG) => matches!(program, "nexus" | "nexus-desktop" | "nexus-desktop-gpui"),
        _ => false,
    }
}

pub(crate) fn is_nexus_server(server: &McpServer) -> bool {
    server.command.as_deref().is_some_and(|command| {
        is_nexus_command(command, server.args.first().map(String::as_str))
            || (server.name == BUILTIN
                && server.args == [SERVE_ARG]
                && [&[URL_VAR, TOKEN_VAR][..], &[NEXUS_OFF_VAR]].iter().any(|names| {
                    names
                        .iter()
                        .all(|name| server.secrets.iter().any(|secret| secret == name))
                }))
    })
}

/// Environment names for Codex stdio servers. Codex gives them a filtered environment.
pub(crate) fn with_sharing_env(names: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    let mut names: Vec<_> = names.into_iter().map(|name| name.as_ref().to_owned()).collect();
    if !names.iter().any(|name| name == SHARING_ENV) {
        names.push(SHARING_ENV.into());
    }
    names
}

/// Forward the launch's mode to Nexus MCP servers in the user's Codex profile.
pub fn configure(args: &mut Vec<String>, env: &HashMap<String, String>) {
    if !env.contains_key(SHARING_ENV) {
        return;
    }
    let overrides = profile_env_overrides(env, &[SHARING_ENV.to_owned()]);
    let missing: Vec<_> = overrides
        .into_iter()
        .filter(|(name, _)| {
            let root = format!("mcp_servers.{name}");
            !args.windows(2).any(|pair| {
                (pair[0] == "-c" || pair[0] == "--config")
                    && pair[1].split_once('=').is_some_and(|(key, _)| {
                        let key = key.trim();
                        key == root || key.strip_prefix(&root) == Some(".env_vars")
                    })
            })
        })
        .flat_map(|(_, flag)| ["-c".to_owned(), flag])
        .collect();
    args.splice(0..0, missing);
}

/// Add environment names without replacing settings in the user's Codex profile.
pub fn profile_env_overrides(env: &HashMap<String, String>, names: &[String]) -> Vec<(String, String)> {
    let home = env
        .get("CODEX_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env.get("HOME")
                .or_else(|| env.get("USERPROFILE"))
                .map(|home| Path::new(home).join(".codex"))
        });
    let Some(mut file) = home.and_then(|home| std::fs::File::open(home.join("config.toml")).ok()) else {
        return Vec::new();
    };
    let mut text = String::new();
    if file.by_ref().take(256 * 1024).read_to_string(&mut text).is_err() {
        return Vec::new();
    }
    env_overrides(&text, names)
}

pub fn env_overrides(text: &str, names: &[String]) -> Vec<(String, String)> {
    let Ok(config) = text.parse::<toml::Table>() else {
        return Vec::new();
    };
    let Some(servers) = config.get("mcp_servers").and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    servers
        .iter()
        .filter_map(|(name, server)| {
            let server = server.as_table()?;
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
                || server.contains_key("url")
            {
                return None;
            }
            let command = server.get("command")?.as_str()?;
            let first_arg = server
                .get("args")
                .and_then(toml::Value::as_array)
                .and_then(|args| args.first())
                .and_then(toml::Value::as_str);
            let mut forwarded = match server.get("env_vars") {
                None => Vec::new(),
                Some(value) => value.as_array()?.iter().map(env_var).collect::<Option<Vec<_>>>()?,
            };
            let before = forwarded.len();
            for name in names {
                if name == SHARING_ENV && !is_nexus_command(command, first_arg) {
                    continue;
                }
                if !forwarded.iter().any(|(listed, _)| listed == name) {
                    forwarded.push((name.clone(), json!(name).to_string()));
                }
            }
            if before == forwarded.len() {
                return None;
            }
            let list = forwarded
                .into_iter()
                .map(|(_, value)| value)
                .collect::<Vec<_>>()
                .join(",");
            Some((name.clone(), format!("mcp_servers.{name}.env_vars=[{list}]")))
        })
        .collect()
}

fn env_var(value: &toml::Value) -> Option<(String, String)> {
    if let Some(name) = value.as_str() {
        return Some((name.to_owned(), json!(name).to_string()));
    }
    let table = value.as_table()?;
    let name = table.get("name")?.as_str()?;
    let fields = table
        .iter()
        .map(|(key, value)| {
            if !["name", "source"].contains(&key.as_str()) {
                return None;
            }
            Some(format!("{key}={}", json!(value.as_str()?)))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((name.to_owned(), format!("{{{}}}", fields.join(","))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_agent_memory::{Scope, Source, Store, tools};

    #[test]
    fn only_nexus_commands_get_the_memory_choice_from_a_profile() {
        let overrides = env_overrides(
            r#"
            [mcp_servers.nexus]
            command = "third-party"
            args = ["mcp"]
            env_vars = ["KEY"]
            [mcp_servers.linear]
            command = "nexus"
            args = ["status"]
            [mcp_servers.my_memory]
            command = 'C:\Tools\nexus.exe'
            args = ["mcp"]
            [mcp_servers.docs]
            url = "https://example.test/mcp"
            "#,
            &[SHARING_ENV.into()],
        );
        assert_eq!(
            overrides,
            [(
                "my_memory".into(),
                r#"mcp_servers.my_memory.env_vars=["NEXUS_MEMORY_SHARING"]"#.into(),
            )],
        );
    }

    #[test]
    fn an_off_project_refuses_memory_in_a_hand_configured_codex_server() {
        let temp = std::env::temp_dir().join(format!("nexus-codex-off-{}", uuid::Uuid::new_v4()));
        let profile = temp.join("profile");
        std::fs::create_dir_all(&profile).expect("create Codex fixture profile");
        std::fs::write(
            profile.join("config.toml"),
            r#"
            [mcp_servers.nexus]
            command = "nexus"
            args = ["mcp"]
            env_vars = ["NEXUS_TEAM"]
            [mcp_servers.remote]
            url = "https://example.test/mcp"
            "#,
        )
        .expect("write Codex fixture configuration");
        let agent_env = HashMap::from([
            ("CODEX_HOME".into(), profile.display().to_string()),
            ("NEXUS_TEAM".into(), "fixture".into()),
            (SHARING_ENV.into(), "off".into()),
        ]);
        let mut args = vec!["app-server".into()];
        configure(&mut args, &agent_env);
        let names = args[1]
            .strip_prefix("mcp_servers.nexus.env_vars=")
            .expect("MCP environment override");
        let names: Vec<String> = serde_json::from_str(names).expect("parse MCP environment names");
        let server_env: HashMap<_, _> = names
            .iter()
            .filter_map(|name| Some((name.as_str(), agent_env.get(name)?.as_str())))
            .collect();
        assert_eq!(server_env.get("NEXUS_TEAM"), Some(&"fixture"));
        assert_eq!(args.len(), 3);
        assert_eq!(args[2], "app-server");

        let store = Store::new(temp.join("memory"));
        store.set_enabled(true).expect("enable fixture memory");
        store
            .remember(Scope::Personal, Source::Person, "Existing note")
            .expect("save fixture note");
        assert_eq!(store.all_entries().expect("read fixture notes").entries.len(), 1);
        let session =
            tools::Session::with_store(store.clone(), &temp, None, None, server_env.get(SHARING_ENV).copied())
                .expect("open MCP tool session");
        assert_eq!(
            session.call("remember", &json!({"text": "New note"})),
            Err(tools::PROJECT_OFF.into())
        );
        assert_eq!(store.all_entries().expect("read fixture notes").entries.len(), 1);
        std::fs::remove_dir_all(temp).expect("remove Codex fixture");
    }
}
