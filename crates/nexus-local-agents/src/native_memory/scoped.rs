use std::io;
use std::path::Path;

use nexus_agent_memory::{NativeEntry, Repository, Source, Store};
use nexus_agents::Agent;

use super::{claude, codex, codex_project, unsupported};

/// The notes and native files selected for an exchange.
#[derive(Clone, Copy)]
pub enum ExchangeScope<'a> {
    Shared,
    Checkout(&'a Path),
}

fn repository(scope: ExchangeScope<'_>) -> io::Result<Option<Repository>> {
    match scope {
        ExchangeScope::Shared => Ok(None),
        ExchangeScope::Checkout(path) => Repository::discover(path)
            .map(Some)
            .ok_or_else(|| io::Error::other("Choose a folder in a Git repository.")),
    }
}

pub fn import_scoped(
    store: &Store,
    agent: Agent,
    profiles: &[impl AsRef<Path>],
    scope: ExchangeScope<'_>,
) -> io::Result<usize> {
    if !store.enabled()? {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Shared memory is off. Turn it on to import notes.",
        ));
    }
    let repository = repository(scope)?;
    if let (Agent::Codex, ExchangeScope::Checkout(path), Some(repository)) = (agent, scope, &repository) {
        let notes = codex_project::read_worktrees(path, repository)?;
        return store.import(Some(repository), agent.as_str(), notes);
    }

    let mut notes = Vec::new();
    for profile in profiles {
        let profile = profile.as_ref();
        let entries: Vec<NativeEntry> = match (agent, scope) {
            (Agent::Claude, ExchangeScope::Shared) => claude::read_global(profile)?,
            (Agent::Claude, ExchangeScope::Checkout(path)) => {
                claude::read_worktrees(profile, path, repository.as_ref().expect("checkout repository"))?
            }
            (Agent::Codex, ExchangeScope::Shared) => codex::read(profile, Path::new(""))?,
            _ => return unsupported(),
        };
        let key = profile.canonicalize().unwrap_or_else(|_| profile.to_path_buf());
        notes.extend(
            entries
                .into_iter()
                .map(|note| (key.to_string_lossy().into_owned(), note)),
        );
    }
    store.import(repository.as_ref(), agent.as_str(), notes)
}

pub fn export_scoped(store: &Store, agent: Agent, profile: &Path, scope: ExchangeScope<'_>) -> io::Result<usize> {
    let mut entries = match repository(scope)? {
        Some(repository) => store.entries_in_scope(&repository.scope())?,
        None => store.entries(None)?,
    };
    entries
        .retain(|entry| !matches!(&entry.source, Source::Native { agent: imported, .. } if imported == agent.as_str()));
    let primary;
    let scope = match scope {
        ExchangeScope::Checkout(path) => {
            primary = Repository::primary_checkout(path)
                .ok_or_else(|| io::Error::other("Choose a clone with a main checkout."))?;
            ExchangeScope::Checkout(&primary)
        }
        ExchangeScope::Shared => ExchangeScope::Shared,
    };
    match (agent, scope) {
        (Agent::Claude, ExchangeScope::Shared) => claude::write_global(profile, &entries)?,
        (Agent::Claude, ExchangeScope::Checkout(path)) => claude::write_checkout(profile, path, &entries)?,
        (Agent::Codex, ExchangeScope::Shared) => codex::write(profile, Path::new(""), &entries)?,
        (Agent::Codex, ExchangeScope::Checkout(path)) => codex_project::write_checkout(path, &entries)?,
        _ => return unsupported(),
    }
    Ok(entries.len())
}
