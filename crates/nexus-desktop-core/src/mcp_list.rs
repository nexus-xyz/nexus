//! The person's own MCP servers for Code sessions, in `settings.json` (`mcpServers`): what a list may hold, and how a
//! change saves it with its secrets. Settings and the engine both save through [`save`].
//!
//! The values of a server's environment variables and headers are in one keychain entry ([`VAULT_ACCOUNT`]), by the
//! server's exact name. No answer to an app and no file has them.

use std::collections::BTreeSet;

use nexus_workbench::mcp_servers::{CustomName, Handed, McpServer, Values};
use nexus_workbench::orchestra;

use crate::secrets::Vault;
use crate::settings::Settings;

/// The keychain entry holding every server's values: `{"<server>": {"<variable or header>": "<value>"}}`.
pub const VAULT_ACCOUNT: &str = "mcp-servers";

pub fn values(vault: &Vault) -> Values {
    vault
        .get(VAULT_ACCOUNT)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Read credentials conservatively before a settings write.
pub fn read_values_strict(vault: &Vault) -> Result<(Option<String>, Values), String> {
    const UNREADABLE: &str = "Nexus could not read the saved MCP credentials. It stopped the save to preserve them.";
    let original = vault.try_get(VAULT_ACCOUNT).map_err(|_| UNREADABLE)?;
    let values = original
        .as_deref()
        .map(|text| serde_json::from_str(text).map_err(|_| UNREADABLE))
        .transpose()?
        .unwrap_or_default();
    Ok((original, values))
}

/// An orphaned credential row belongs to neither the existing Settings servers nor a new server.
pub fn owns_credentials(servers: &[McpServer], name: &str) -> bool {
    servers
        .iter()
        .any(|server| server.plugin.is_none() && server.name == name)
}

pub fn check_credential_claim(servers: &[McpServer], saved: &Values, name: &str) -> Result<(), String> {
    if saved
        .keys()
        .any(|key| key.eq_ignore_ascii_case(name) && !owns_credentials(servers, key))
    {
        return Err(
            "Saved credentials already use this name. Restore your settings or choose another server name.".into(),
        );
    }
    Ok(())
}

/// Settings' `servers` as the app hands them to the background service (nexus-host's `local`), in each sign-in and
/// after each save: the enabled ones, with their values from the keychain. The keychain is read only when an enabled
/// server has a secret, as at an agent's start.
pub fn for_service(servers: &[McpServer], vault: &Vault) -> Handed {
    nexus_workbench::mcp_servers::handed(servers, &saved_for(servers, vault))
}

/// The saved values `servers` need: Settings' entry, read only when an enabled Settings server has a secret, and the
/// plugins' own entry, read only when an enabled plugin has one.
pub fn saved_for(servers: &[McpServer], vault: &Vault) -> Values {
    let mut settings = None;
    let mut plugins = None;
    let mut saved = Values::new();
    for server in servers.iter().filter(|s| s.active_custom() && !s.secrets.is_empty()) {
        let source = match &server.plugin {
            Some(_) => plugins.get_or_insert_with(|| crate::plugins::session::values(vault)),
            None => settings.get_or_insert_with(|| values(vault)),
        };
        if let Some((name, own)) = server.declared_values(source) {
            saved.insert(name, own);
        }
    }
    saved
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsEligibility {
    Active,
    Off,
    InvalidName,
    PluginOrigin,
}

/// Only the plugin store can supply a plugin folder and select its vault.
pub fn settings_eligibility(server: &McpServer) -> SettingsEligibility {
    if server.plugin.is_some() {
        SettingsEligibility::PluginOrigin
    } else if server.active_custom() {
        SettingsEligibility::Active
    } else if !server.enabled && CustomName::parse(&server.name).is_ok() {
        SettingsEligibility::Off
    } else {
        SettingsEligibility::InvalidName
    }
}

pub fn valid_settings_identity(server: &McpServer) -> bool {
    matches!(
        settings_eligibility(server),
        SettingsEligibility::Active | SettingsEligibility::Off
    )
}

/// The editor can show saved fields for disabled servers without enabling them for sessions.
pub fn shows_saved_fields(server: &McpServer) -> bool {
    !server.secrets.is_empty() && valid_settings_identity(server)
}

pub fn saved_names(values: &Values, server: &McpServer) -> BTreeSet<String> {
    if !shows_saved_fields(server) {
        return BTreeSet::new();
    }
    let Some(saved) = values.get(&server.name) else {
        return BTreeSet::new();
    };
    server
        .secrets
        .iter()
        .filter(|name| saved.get(*name).is_some_and(|value| !value.is_empty()))
        .cloned()
        .collect()
}

/// Keep exact legacy rows during unrelated changes. Each persisted row can match only once.
pub fn apply(settings: &mut Settings, servers: Vec<McpServer>) -> Result<Vec<McpServer>, String> {
    let mut conflicts: Vec<_> = settings
        .mcp_servers
        .iter()
        .filter(|s| !valid_settings_identity(s))
        .collect();
    let mut valid = Vec::new();
    for server in &servers {
        if !valid_settings_identity(server)
            && let Some(index) = conflicts.iter().position(|old| *old == server)
        {
            conflicts.swap_remove(index);
        } else {
            valid.push(server.clone());
        }
    }
    check(&valid)?;
    for plugin in servers.iter().filter(|row| row.plugin.is_some()) {
        if let Some(server) = valid.iter().find(|row| row.name.eq_ignore_ascii_case(&plugin.name))
            && !settings.mcp_servers.contains(server)
        {
            return Err(format!(
                "Remove the invalid plugin entry before using the name {}.",
                server.name
            ));
        }
    }
    Ok(std::mem::replace(&mut settings.mcp_servers, servers))
}

pub enum Change {
    Edit {
        expected: Vec<McpServer>,
        updated: Vec<McpServer>,
    },
    Append(Vec<McpServer>),
}

impl Change {
    fn resolve(self, current: &[McpServer]) -> Result<Vec<McpServer>, String> {
        match self {
            Self::Edit { expected, updated } if current == expected => Ok(updated),
            Self::Edit { .. } => Err("MCP servers changed. Reopen Settings before editing them.".into()),
            Self::Append(added) => {
                let mut all = current.to_vec();
                all.extend(added);
                Ok(all)
            }
        }
    }
}

/// Vault ownership uses exact names. New server names must also avoid case variants of unowned entries.
fn preserve_unowned(
    previous: &[McpServer],
    current: &[McpServer],
    saved: &Values,
    mut kept: Values,
) -> Result<Values, String> {
    for server in current {
        if server.plugin.is_none() && !owns_credentials(previous, &server.name) {
            check_credential_claim(previous, saved, &server.name)?;
        }
    }
    for (name, values) in saved {
        if !owns_credentials(previous, name) {
            kept.insert(name.clone(), values.clone());
        }
    }
    Ok(kept)
}

pub fn save<'a>(
    settings: &mut Settings,
    change: Change,
    given: &Values,
    vault: &'a Vault,
) -> Result<(Values, impl FnOnce() -> Result<(), String> + use<'a>), String> {
    // The settings lock covers validation, vault access and the file write.
    let servers = change.resolve(&settings.mcp_servers)?;
    let mut previous = apply(settings, servers)?;
    for name in given.keys() {
        CustomName::parse(name)?;
        if settings
            .mcp_servers
            .iter()
            .any(|server| server.name == *name && server.plugin.is_some())
        {
            return Err("Remove the invalid plugin entry before saving credentials.".into());
        }
    }
    // Plugin entries never own Settings credentials, even under the same name.
    previous.retain(|old| old.plugin.is_none());
    let (original, saved) = read_values_strict(vault)?;
    // Only previously declared keys at the exact persisted name can supply an editor value.
    let existing = merge(&previous, &saved, &Values::new());
    let kept = merge(&settings.mcp_servers, &existing, given);
    let persisted = preserve_unowned(&previous, &settings.mcp_servers, &saved, kept.clone())?;
    let changed = persisted != saved;
    if changed {
        if persisted.is_empty() {
            vault.delete(VAULT_ACCOUNT)?;
        } else {
            vault.set(
                VAULT_ACCOUNT,
                &serde_json::to_string(&persisted).map_err(|_| "Could not encode MCP credentials.")?,
            )?;
        }
    }
    let rollback = move || {
        if !changed {
            return Ok(());
        }
        match original {
            Some(text) => vault.set(VAULT_ACCOUNT, &text),
            None => vault.delete(VAULT_ACCOUNT),
        }
        .map_err(|_| {
            "Could not restore MCP credentials. Check the credential store before starting a session.".to_string()
        })
    };
    Ok((kept, rollback))
}

fn valid_variable(name: &str) -> bool {
    name.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// A header name is an HTTP token.
fn valid_header(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// Why the list cannot be saved, in words for Settings.
pub fn check(servers: &[McpServer]) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for server in servers {
        let name = CustomName::parse(&server.name)?.as_str();
        if server.plugin.is_some() {
            return Err(format!("Settings cannot supply a plugin folder for {name}."));
        }
        if !names.insert(name.to_ascii_lowercase()) {
            return Err(format!("There are two servers named {name}."));
        }
        // The app token reaches the agent in this variable: no other server may name it, or expand it.
        let names_token = |text: &str| text.to_ascii_uppercase().contains(orchestra::TOKEN_VAR);
        if server.secrets.iter().any(|secret| names_token(secret))
            || server.args.iter().any(|arg| names_token(arg))
            || [&server.command, &server.url]
                .into_iter()
                .flatten()
                .any(|text| names_token(text))
        {
            return Err(format!(
                "{name} can't use {}: Nexus keeps it for its own tools.",
                orchestra::TOKEN_VAR
            ));
        }
        let command = server.command.as_deref().is_some_and(|c| !c.trim().is_empty());
        let url = server.url.as_deref().is_some_and(|u| !u.trim().is_empty());
        match (command, url) {
            (true, true) | (false, false) => return Err(format!("{name} needs a command or a URL, not both.")),
            (false, true)
                if !server
                    .url
                    .as_deref()
                    .is_some_and(|u| u.starts_with("https://") || u.starts_with("http://")) =>
            {
                return Err(format!("{name}'s URL must start with https:// or http://."));
            }
            _ => {}
        }
        let mut seen = BTreeSet::new();
        for secret in &server.secrets {
            let fits = if command {
                valid_variable(secret)
            } else {
                valid_header(secret)
            };
            if !fits {
                let what = if command { "an environment variable" } else { "a header" };
                return Err(format!("“{secret}” can't be {what} of {name}."));
            }
            if !seen.insert(secret.to_lowercase()) {
                return Err(format!("{name} names {secret} twice."));
            }
        }
    }
    Ok(())
}

/// The values to keep after a save: what was given, else what was saved, for the secrets the servers still name.
pub fn merge(servers: &[McpServer], saved: &Values, given: &Values) -> Values {
    let mut kept = Values::new();
    for server in servers {
        for secret in &server.secrets {
            let pick = |values: &Values| {
                values
                    .get(&server.name)
                    .and_then(|v| v.get(secret))
                    .filter(|v| !v.is_empty())
                    .cloned()
            };
            if let Some(value) = pick(given).or_else(|| pick(saved)) {
                kept.entry(server.name.clone())
                    .or_default()
                    .insert(secret.clone(), value);
            }
        }
    }
    kept
}
