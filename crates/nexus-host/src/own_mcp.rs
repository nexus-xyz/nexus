//! The person's own MCP servers in the app's own service ([`crate::local`]), for an app that keeps none of its own list:
//! it names the shared `settings.json` with `--settings`. The service then reads the list and the saved values at each
//! agent's start, so a change by any app counts from the next start on. It also changes them
//! (docs/protocol, `mcpServers`), by the same rules as Settings (`nexus_desktop_core::mcp_list`).
//!
//! The Nexus app keeps its list itself, and hands it to its service (`Handed`).
#![expect(
    clippy::result_large_err,
    reason = "an error is what the client is told, built once for its call and sent at once"
)]

use std::path::Path;

use nexus_desktop_core::mcp_list::{self, Change, SettingsEligibility};
use nexus_desktop_core::secrets::Vault;
use nexus_desktop_core::settings::{self, Settings};
use nexus_desktop_core::settings_file::SettingsFile;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::mcp_servers as wire;
use nexus_workbench::mcp_servers::{CustomName, Handed, McpServer, Values};

type Answer<T = wire::McpServers> = Result<T, ErrorObject>;

pub(crate) struct OwnServers {
    file: SettingsFile,
    vault: Vault,
}

/// The store that keeps the values, for the service on the settings at `path`. On Linux it is the file beside the
/// settings, as for every Nexus app there. This process never shows an unlock dialog.
pub(crate) fn vault(path: &Path) -> Vault {
    match Vault::native().unasked() {
        Vault::File(_) => Vault::File(path.with_file_name("vault.json")),
        other => other,
    }
}

fn refused(param: &str, reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", reason).with_param(param)
}

/// A fault that is not the call's: the same call can work later.
fn failed(reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("server_error", reason)
}

impl OwnServers {
    pub fn new(file: SettingsFile, vault: Vault) -> OwnServers {
        OwnServers { file, vault }
    }

    /// What an agent starts with now.
    pub fn handed(&self) -> Handed {
        let settings = self.file.load();
        let servers: Vec<McpServer> = settings
            .mcp_servers
            .iter()
            .filter(|server| mcp_list::settings_eligibility(server) == SettingsEligibility::Active)
            .cloned()
            .collect();
        let mut handed = mcp_list::for_service(&servers, &self.vault);
        handed.opencode_allow_mcp_reads = settings.opencode_allow_mcp_reads.unwrap_or(false);
        handed
    }

    pub fn opencode_allow_mcp_reads(&self) -> bool {
        self.file.load().opencode_allow_mcp_reads.unwrap_or(false)
    }

    pub fn list(&self) -> Answer {
        // The defaults of a file that does not read are not the person's list.
        let settings = settings::read_for_update(&self.file.path).map_err(failed)?;
        let values = match settings.mcp_servers.iter().any(mcp_list::shows_saved_fields) {
            true => mcp_list::read_values_strict(&self.vault).map_err(failed)?.1,
            false => Values::new(),
        };
        Ok(shown(&settings, &values))
    }

    /// Makes `change`, or refuses it and changes nothing.
    pub fn change(&self, change: wire::McpServerChange) -> Answer {
        let mut refusal = None;
        let changed = self.file.change_with_rollback(|settings| {
            let current = settings.mcp_servers.clone();
            let (updated, given) = self.resolved(change, &current).map_err(|error| {
                let reason = error.message.clone();
                refusal = Some(error);
                reason
            })?;
            let expected = current;
            mcp_list::save(settings, Change::Edit { expected, updated }, &given, &self.vault)
        });
        let (settings, values) = changed.map_err(|reason| refusal.unwrap_or_else(|| failed(reason)))?;
        Ok(shown(&settings, &values))
    }

    /// The list after `change`, and the values that came with it.
    fn resolved(&self, change: wire::McpServerChange, current: &[McpServer]) -> Answer<(Vec<McpServer>, Values)> {
        let mut servers = current.to_vec();
        let place = |name: &str| {
            let place = current.iter().position(|server| server.name == name);
            place.ok_or_else(|| refused("change.name", format!("There is no server named {name}.")))
        };
        let (at, server) = match change {
            wire::McpServerChange::Remove { name } => {
                servers.remove(place(&name)?);
                return Ok((servers, Values::new()));
            }
            wire::McpServerChange::Turn { name, on } => {
                let server = &mut servers[place(&name)?];
                if !mcp_list::valid_settings_identity(server) {
                    return Err(refused(
                        "change.name",
                        "Agents cannot use this server. Rename or remove it.",
                    ));
                }
                server.enabled = on;
                return Ok((servers, Values::new()));
            }
            wire::McpServerChange::Add { server } => (None, server),
            wire::McpServerChange::Replace { name, server } => (Some(place(&name)?), server),
        };
        let on = at.is_none_or(|at| current[at].enabled);
        let (server, given) = read(server, on)?;
        let others = current.iter().enumerate().filter(|(place, _)| Some(*place) != at);
        if others
            .map(|(_, other)| other)
            .any(|other| other.name.eq_ignore_ascii_case(&server.name))
        {
            let reason = format!("There is a server named {} already.", server.name);
            return Err(refused("change.server.name", reason));
        }
        if !mcp_list::owns_credentials(current, &server.name) {
            let (_, saved) = mcp_list::read_values_strict(&self.vault).map_err(failed)?;
            mcp_list::check_credential_claim(current, &saved, &server.name)
                .map_err(|reason| refused("change.server.name", reason))?;
        }
        match at {
            Some(at) => servers[at] = server,
            None => servers.push(server),
        }
        Ok((servers, given))
    }
}

/// The server as the settings keep it, checked, and its new values.
fn read(input: wire::McpServerInput, on: bool) -> Answer<(McpServer, Values)> {
    let name = input.name.trim().to_owned();
    CustomName::parse(&name).map_err(|reason| refused("change.server.name", reason))?;
    let (command, args, url) = match input.runs {
        wire::McpRun::Command { command, args } => (Some(command.trim().to_owned()), args, None),
        wire::McpRun::Url { url } => (None, Vec::new(), Some(url.trim().to_owned())),
    };
    let mut server = McpServer {
        name: name.clone(),
        enabled: on,
        command,
        args,
        url,
        secrets: Vec::new(),
        tool_timeout_sec: None,
        plugin: None,
    };
    mcp_list::check(std::slice::from_ref(&server)).map_err(|reason| refused("change.server.runs", reason))?;
    let mut typed = std::collections::BTreeMap::new();
    for secret in input.secrets {
        let name = secret.name.trim().to_owned();
        if let Some(value) = secret.value.filter(|value| !value.expose().is_empty()) {
            typed.insert(name.clone(), value.expose().to_owned());
        }
        server.secrets.push(name);
    }
    mcp_list::check(std::slice::from_ref(&server)).map_err(|reason| refused("change.server.secrets", reason))?;
    let given = match typed.is_empty() {
        true => Values::new(),
        false => Values::from([(name, typed)]),
    };
    Ok((server, given))
}

fn shown(settings: &Settings, values: &Values) -> wire::McpServers {
    let servers = settings.mcp_servers.iter().map(|server| {
        let saved = mcp_list::saved_names(values, server);
        wire::McpServer {
            name: server.name.clone(),
            on: server.enabled,
            runs: match &server.url {
                Some(url) => wire::McpRun::Url { url: url.clone() },
                None => wire::McpRun::Command {
                    command: server.command.clone().unwrap_or_default(),
                    args: server.args.clone(),
                },
            },
            secrets: server
                .secrets
                .iter()
                .map(|name| wire::McpSecret {
                    name: name.clone(),
                    saved: saved.contains(name),
                })
                .collect(),
            problem: match mcp_list::settings_eligibility(server) {
                SettingsEligibility::Active | SettingsEligibility::Off => None,
                SettingsEligibility::InvalidName => Some(wire::McpProblem::Name),
                SettingsEligibility::PluginOrigin => Some(wire::McpProblem::Plugin),
            },
        }
    });
    wire::McpServers {
        servers: servers.collect(),
    }
}
