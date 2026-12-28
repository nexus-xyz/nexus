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
/// settings, as for every Nexus app there. On Windows with the agent sandbox on it is a sealed file beside them
/// ([`nexus_desktop_core::engine_vault`]), and an engine that cannot use it does not start. One whose file is there and does
/// not open does start: what needs the file answers `store_unreadable`. This process never shows an unlock dialog.
pub(crate) fn vault(path: &Path) -> Result<Vault, String> {
    match Vault::native().unasked() {
        Vault::File(_) => Ok(Vault::File(path.with_file_name("vault.json"))),
        #[cfg(windows)]
        Vault::Os => sealed(path),
        other => Ok(other),
    }
}

/// Whether the values are in a file beside the settings, whose folder the agent sandbox closes.
pub(crate) fn beside_settings() -> bool {
    cfg!(target_os = "linux")
        || cfg!(windows)
            && nexus_desktop_core::agent_sandbox::enabled()
            && matches!(Vault::native(), Vault::Os | Vault::File(_))
}

/// With the sandbox off again, what is in the file stays in use: the person loses no value.
#[cfg(windows)]
fn sealed(path: &Path) -> Result<Vault, String> {
    let named = std::env::var("NEXUS_DESKTOP_KEYCHAIN_SERVICE").ok();
    sealed_as(path, named.as_deref(), nexus_desktop_core::agent_sandbox::enabled())
}

#[cfg(windows)]
fn sealed_as(path: &Path, named: Option<&str>, sandbox: bool) -> Result<Vault, String> {
    use nexus_desktop_core::agent_sandbox::Plan;
    use nexus_desktop_core::engine_vault::{CredentialManager, EngineVault, FILE, own_name};
    use nexus_desktop_core::sealed_vault::in_use;

    let file = path.with_file_name(FILE);
    if !sandbox && !in_use(&file) {
        return Ok(Vault::Os);
    }
    let name = own_name(named)?;
    if let Some(folder) = file.parent().filter(|_| sandbox) {
        nexus_client::config::create_private_dir(folder)
            .map_err(|error| format!("Nexus could not make {}: {error}", folder.display()))?;
        crate::agent_sandbox::close_folders(&Plan {
            closed: vec![folder.to_path_buf()],
            ..Plan::default()
        })
        .map_err(|error| error.to_string())?;
    }
    let seal = Box::new(nexus_desktop_core::sealed_vault::Dpapi);
    let vault = Vault::Engine(std::sync::Arc::new(EngineVault::open(
        file,
        seal,
        Box::new(CredentialManager { name }),
    )?));
    if sandbox {
        crate::agent_sandbox::clear_before_agents(vault.clone());
    }
    Ok(vault)
}

fn refused(param: &str, reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", reason).with_param(param)
}

/// A fault that is not the call's: the same call can work later.
fn failed(reason: impl Into<String>) -> ErrorObject {
    ErrorObject::new("server_error", reason)
}

impl OwnServers {
    /// A fault of the store, or [`failed`] when it is another one.
    fn store_failed(&self, reason: String) -> ErrorObject {
        match self.vault.is_broken() {
            true => ErrorObject::new("store_unreadable", nexus_desktop_core::secrets::BROKEN),
            false => failed(reason),
        }
    }

    /// The person's yes to a new file, when the store's never opens again. A store that opens stays as it is.
    pub fn start_fresh(&self) -> Answer<()> {
        self.vault.start_fresh().map_err(failed)
    }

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
            true => {
                mcp_list::read_values_strict(&self.vault)
                    .map_err(|reason| self.store_failed(reason))?
                    .1
            }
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
        let (settings, values) = changed.map_err(|reason| refusal.unwrap_or_else(|| self.store_failed(reason)))?;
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
            let (_, saved) = mcp_list::read_values_strict(&self.vault).map_err(|reason| self.store_failed(reason))?;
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

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use nexus_desktop_core::agent_sandbox::windows_command_line;

    /// The real Credential Manager, on GitHub's Windows machine only: one entry that this test makes and deletes.
    #[test]
    fn a_restricted_agent_reads_no_saved_value() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("Skipped: it changes the real Credential Manager.");
            return;
        }
        let name = format!("nexus.test.{}", uuid::Uuid::new_v4().simple());
        let temp = tempfile::tempdir().expect("a folder");
        let settings = temp.path().join("config").join("settings.json");
        let store = CredentialManagerEntry(name.clone());
        store.save("a value");

        let off = sealed_as(&settings, Some(&name), false).expect("the sandbox is off");
        assert!(matches!(off, Vault::Os) && store.is_there(), "nothing moves");

        let vault = sealed_as(&settings, Some(&name), true).expect("the sealed store");
        assert!(!store.is_there(), "the entry left Credential Manager");
        vault.set("mcp-servers", "values").expect("save");
        let file = settings.with_file_name(nexus_desktop_core::engine_vault::FILE);
        assert!(file.is_file());
        let line = windows_command_line(&[
            std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into()),
            "/d".into(),
            "/c".into(),
            "type".into(),
            file.to_string_lossy().into_owned(),
        ]);
        let code = nexus_process_tree::restricted::run_restricted(line.as_ref()).expect("started");
        assert_ne!(code, 0, "a restricted process read the file");

        // The engine still reads it, also after the person turns the sandbox off.
        for sandbox in [true, false] {
            let again = sealed_as(&settings, Some(&name), sandbox).expect("open again");
            assert_eq!(again.try_get(ACCOUNT), Ok(Some("a value".into())));
            assert_eq!(again.try_get("mcp-servers"), Ok(Some("values".into())));
        }
        assert!(sealed_as(&settings, Some("xyz.nexus.desktop"), true).is_err());
    }

    /// An entry can be in Credential Manager again after it moved. On GitHub's Windows machine only too.
    #[test]
    fn an_entry_that_is_back_never_takes_the_place_of_a_newer_value() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("Skipped: it changes the real Credential Manager.");
            return;
        }
        let name = format!("nexus.test.{}", uuid::Uuid::new_v4().simple());
        let temp = tempfile::tempdir().expect("a folder");
        let settings = temp.path().join("config").join("settings.json");
        let store = CredentialManagerEntry(name.clone());
        let open = || sealed_as(&settings, Some(&name), true).expect("the sealed store");
        store.save("first");
        open().set(ACCOUNT, "second").expect("save");

        store.save("first");
        let vault = open();
        assert_eq!(vault.try_get(ACCOUNT), Ok(Some("second".into())));
        assert!(!store.is_there());

        store.save("first");
        crate::agent_sandbox::clear_moved_secrets().expect("before an agent starts");
        assert!(!store.is_there());

        vault.delete(ACCOUNT).expect("delete");
        store.save("first");
        assert_eq!(open().try_get(ACCOUNT), Ok(None), "it stays deleted");
        assert!(!store.is_there());

        store.save("third");
        assert_eq!(open().try_get(ACCOUNT), Ok(Some("third".into())), "saved since");
    }

    /// The real DPAPI, on GitHub's Windows machine only too.
    #[test]
    fn a_file_that_never_opens_makes_place_for_a_new_one() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("Skipped: it reads the real Credential Manager.");
            return;
        }
        let name = format!("nexus.test.{}", uuid::Uuid::new_v4().simple());
        let temp = tempfile::tempdir().expect("a folder");
        let settings = temp.path().join("config").join("settings.json");
        let file = settings.with_file_name(nexus_desktop_core::engine_vault::FILE);
        std::fs::create_dir_all(settings.parent().expect("a folder")).expect("make it");
        std::fs::write(&file, "damaged").expect("write");
        let vault = sealed_as(&settings, Some(&name), true).expect("the engine starts");
        assert!(vault.is_broken() && vault.set(ACCOUNT, "value").is_err());
        vault.start_fresh().expect("start fresh");
        vault.set(ACCOUNT, "value").expect("save");
        let again = sealed_as(&settings, Some(&name), true).expect("open again");
        assert_eq!(again.try_get(ACCOUNT), Ok(Some("value".into())));

        // The one that was set aside counts as the sealed file.
        std::fs::remove_file(&file).expect("remove");
        let off = sealed_as(&settings, Some(&name), false).expect("the sandbox is off");
        assert!(matches!(off, Vault::Engine(_)));
    }

    /// Two other programs have names that the engine's own is a part of. On GitHub's Windows machine only too.
    #[test]
    fn only_the_entries_under_the_engines_name_move() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("Skipped: it changes the real Credential Manager.");
            return;
        }
        let name = format!("nexus.test.{}", uuid::Uuid::new_v4().simple());
        let ours = CredentialManagerEntry(name.clone());
        let theirs = [format!("their.{name}"), format!("{name}.other")].map(CredentialManagerEntry);
        for entry in theirs.iter().chain([&ours]) {
            entry.save("a value");
        }
        let temp = tempfile::tempdir().expect("a folder");
        let settings = temp.path().join("config").join("settings.json");
        let vault = sealed_as(&settings, Some(&name), true).expect("the sealed store");
        assert_eq!(vault.try_get(ACCOUNT), Ok(Some("a value".into())));
        assert!(!ours.is_there());
        assert!(theirs.iter().all(CredentialManagerEntry::is_there));
    }

    const ACCOUNT: &str = "saved-before";

    /// An entry under the engine's name. It goes with the test.
    struct CredentialManagerEntry(String);

    impl CredentialManagerEntry {
        fn save(&self, secret: &str) {
            use nexus_desktop_core::own_keychain::{OsStore, Store as _};
            OsStore.write(&self.0, ACCOUNT, secret).expect("save an entry");
        }

        fn is_there(&self) -> bool {
            use nexus_desktop_core::own_keychain::{OsStore, Store as _};
            OsStore.read(&self.0, ACCOUNT).expect("read").is_some()
        }
    }

    impl Drop for CredentialManagerEntry {
        fn drop(&mut self) {
            use nexus_desktop_core::own_keychain::{OsStore, Store as _};
            let _ = OsStore.delete(&self.0, ACCOUNT);
        }
    }
}
