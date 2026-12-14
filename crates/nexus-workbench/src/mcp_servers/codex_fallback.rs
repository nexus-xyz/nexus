//! A skipped Settings override can expose a native server with the same name.

use std::path::Path;

use crate::process::Spawn;

const UNCHECKED: &str = "Codex did not start. Nexus could not check native MCP settings after a launcher failure.";

pub(crate) async fn check(spawn: &Spawn, skipped: &[String]) -> Result<(), String> {
    if skipped.is_empty() {
        return Ok(());
    }
    let skipped = skipped.to_vec();
    let profile = nexus_local_agents::profile_dir(nexus_agents::Agent::Codex, &|key| {
        let get = |name: &str| {
            spawn
                .env
                .iter()
                .find(|(k, _)| crate::local_provider::same_env_name(k, name))
                .map(|(_, v)| v.clone())
        };
        match key {
            "HOME" => get(key).or_else(|| get("USERPROFILE")),
            _ => get(key),
        }
    })
    .ok_or(UNCHECKED)?;
    let cwd = spawn.cwd.clone();
    for arg in overrides(&spawn.args) {
        let Some((key, _)) = arg.split_once('=') else { continue };
        if key.trim().trim_start_matches(['\"', '\'']).starts_with("mcp_servers") {
            check_table(&skipped, arg)?;
        }
    }
    tokio::task::spawn_blocking(move || {
        let cwd = cwd.canonicalize().map_err(|_| UNCHECKED)?;
        check_file(&skipped, &cwd.join(profile).join("config.toml"))?;
        for dir in cwd.ancestors() {
            check_file(&skipped, &dir.join(".codex/config.toml"))?;
        }
        Ok(())
    })
    .await
    .map_err(|_| UNCHECKED)?
}

fn overrides(args: &[String]) -> impl Iterator<Item = &str> {
    let mut args = args.iter().map(String::as_str);
    std::iter::from_fn(move || {
        while let Some(arg) = args.next() {
            if arg == "-c" || arg == "--config" {
                return args.next();
            }
            if let Some(value) = arg.strip_prefix("--config=").or_else(|| arg.strip_prefix("-c")) {
                return Some(value.trim_start_matches('='));
            }
        }
        None
    })
}

fn check_file(skipped: &[String], path: &Path) -> Result<(), String> {
    if let Some(text) = crate::local_provider::read_native_config(path).map_err(|_| UNCHECKED)? {
        check_table(skipped, &text)?;
    }
    Ok(())
}

fn check_table(skipped: &[String], text: &str) -> Result<(), String> {
    let config = text.parse::<toml::Table>().map_err(|_| UNCHECKED)?;
    if let Some(servers) = config.get("mcp_servers") {
        let servers = servers.as_table().ok_or(UNCHECKED)?;
        if let Some(name) = skipped.iter().find(|name| servers.contains_key(*name)) {
            return Err(format!(
                "Codex did not start. The MCP launcher is unavailable and a native server also uses the name {name}."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_check_for_native_conflicts_when_a_server_was_skipped() {
        let root = std::env::temp_dir().join(format!("codex-profile-{}", uuid::Uuid::new_v4()));
        let project = root.join("project");
        std::fs::create_dir_all(project.join(".codex")).unwrap();
        let mut spawn = Spawn {
            program: "fake".into(),
            args: vec![],
            cwd: project.clone(),
            env: [("CODEX_HOME".into(), root.to_string_lossy().into_owned())].into(),
        };
        let skipped = ["db".into()];
        check(&spawn, &skipped).await.expect("no native config");
        for args in [
            vec!["--config", "mcp_servers.db.command='fake'"],
            vec!["-c", "mcp_servers.db.env_vars=[]"],
            vec!["--config=mcp_servers.db.url='https://example.test'"],
            vec!["-cmcp_servers={db={command='fake'}}"],
        ] {
            spawn.args = args.into_iter().map(String::from).collect();
            assert!(check(&spawn, &skipped).await.is_err());
            check(&spawn, &[]).await.expect("no skipped server");
        }
        spawn.args = vec!["-c".into(), "mcp_servers.other.command='fake'".into()];
        check(&spawn, &skipped).await.expect("unrelated override");
        let file = project.join(".codex/config.toml");
        std::fs::write(&file, "[mcp_servers.db]\nurl='https://example.test'").unwrap();
        assert!(check(&spawn, &skipped).await.is_err());
        std::fs::write(&file, "[broken").unwrap();
        assert_eq!(check(&spawn, &skipped).await.unwrap_err(), UNCHECKED);
        std::fs::remove_dir_all(root).unwrap();
    }
}
