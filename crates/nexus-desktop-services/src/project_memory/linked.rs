//! The syncs the app runs: one per Gateway project linked to a local project, for the signed-in account, while
//! `NEXUS_UI_PROJECT_MEMORY` is on. Each pass says what a session launched now in a linked local project gets
//! (`nexus_workbench::project_memory_launch`). A workbench on another machine never reads it, because the cache file
//! is on this computer.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{App, Global};
use nexus_agent_memory::project::ProjectCache;
use nexus_client::Client;
use nexus_workbench::project_memory_launch::{self as launch, ProjectMemoryLaunch};

use super::Status;
use super::engine::{self, Engine, Target};

/// A Gateway project and the local projects linked to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub gateway_project: String,
    pub name: String,
    pub local_projects: Vec<String>,
}

/// The links by Gateway project, from (Gateway project, local project) pairs. `name` is a Gateway project's name; a
/// project not in the list is named by its ID.
pub fn group<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>, name: impl Fn(&str) -> Option<String>) -> Vec<Link> {
    let mut by_project: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (project, local) in pairs {
        by_project.entry(project).or_default().push(local.to_owned());
    }
    by_project
        .into_iter()
        .map(|(project, local_projects)| Link {
            gateway_project: project.to_owned(),
            name: name(project).unwrap_or_else(|| project.to_owned()),
            local_projects,
        })
        .collect()
}

/// The folder that holds every account's project caches; None when the app has no data folder.
pub fn root() -> Option<PathBuf> {
    crate::paths::own_data_dir().map(|dir| dir.join("project-memory"))
}

struct Running {
    _engine: Engine,
    name: String,
    /// The local projects the sync's status reaches; shared with its status callback.
    locals: Rc<RefCell<BTreeSet<String>>>,
    /// What a session launched now gets.
    state: Rc<RefCell<Option<ProjectMemoryLaunch>>>,
}

#[derive(Default)]
struct Syncs {
    account: Option<String>,
    running: BTreeMap<String, Running>,
}

impl Global for Syncs {}

/// Sync exactly `links` for `account` (`projects_mode::scope`), with the client `current_client` gives
/// (`nexus_desktop_gateway::current_client`); None, or the flag off, stops every sync.
pub fn update(account: Option<String>, links: Vec<Link>, current_client: fn() -> Option<Client>, cx: &mut App) {
    let wanted = if crate::config::project_memory_enabled() {
        account.clone().map(|account| (account, links))
    } else {
        None
    };
    let mut syncs = std::mem::take(cx.default_global::<Syncs>());
    if syncs.account != wanted.as_ref().map(|(account, _)| account.clone()) {
        stop_all(&mut syncs);
        syncs.account = wanted.as_ref().map(|(account, _)| account.clone());
    }
    if let (Some((account, links)), Some(root)) = (wanted, root()) {
        let links: BTreeMap<_, _> = links
            .into_iter()
            .map(|link| (link.gateway_project.clone(), link))
            .collect();
        syncs.running.retain(|project, running| {
            let keep = links.get(project).is_some_and(|link| link.name == running.name);
            if !keep {
                unpublish(&running.locals.borrow());
            }
            keep
        });
        for (project, link) in links {
            match syncs.running.get(&project) {
                Some(running) => relink(running, &link.local_projects),
                None => {
                    let running = start(&root, &account, link, current_client, cx);
                    syncs.running.insert(project, running);
                }
            }
        }
    }
    cx.set_global(syncs);
}

/// The person signed out: every sync stops, and this account's caches are removed with their unsent changes.
pub fn sign_out(cx: &mut App) {
    let mut syncs = std::mem::take(cx.default_global::<Syncs>());
    stop_all(&mut syncs);
    if let (Some(account), Some(root)) = (syncs.account.take(), root())
        && let Err(error) = ProjectCache::remove_account(&root, &account)
    {
        log::warn!("project memory: the caches were not removed: {}", error.kind());
    }
    cx.set_global(syncs);
}

fn stop_all(syncs: &mut Syncs) {
    for running in std::mem::take(&mut syncs.running).into_values() {
        unpublish(&running.locals.borrow());
    }
}

fn unpublish(locals: &BTreeSet<String>) {
    for local in locals {
        launch::set_project(local, None);
    }
}

/// The link's local projects changed: the ones it left get nothing, the new ones get what the others have.
fn relink(running: &Running, locals: &[String]) {
    let now: BTreeSet<String> = locals.iter().cloned().collect();
    let mut before = running.locals.borrow_mut();
    unpublish(&before.difference(&now).cloned().collect());
    for local in now.difference(&before) {
        launch::set_project(local, running.state.borrow().clone());
    }
    *before = now;
}

fn start(root: &Path, account: &str, link: Link, current_client: fn() -> Option<Client>, cx: &mut App) -> Running {
    let cache = ProjectCache::path(root, account, &link.gateway_project);
    let locals = Rc::new(RefCell::new(
        link.local_projects.iter().cloned().collect::<BTreeSet<_>>(),
    ));
    let first = Some(ProjectMemoryLaunch::Pending {
        name: link.name.clone(),
    });
    let state = Rc::new(RefCell::new(first.clone()));
    for local in locals.borrow().iter() {
        launch::set_project(local, first.clone());
    }
    let target = Target {
        project_id: link.gateway_project.clone(),
        cache: cache.clone(),
    };
    let (heard, held) = (locals.clone(), state.clone());
    let name = link.name.clone();
    let engine = engine::start(
        target,
        current_client,
        move |status, instance, _| {
            let next = after(status, instance, &cache, &name, held.borrow().clone());
            *held.borrow_mut() = next.clone();
            for local in heard.borrow().iter() {
                launch::set_project(local, next.clone());
            }
        },
        cx,
    );
    Running {
        _engine: engine,
        name: link.name,
        locals,
        state,
    }
}

/// What a session launched after a pass gets. A pass that failed keeps what the last one gave, or says the first
/// sync has not finished.
fn after(
    status: Status,
    instance: Option<String>,
    cache: &Path,
    name: &str,
    before: Option<ProjectMemoryLaunch>,
) -> Option<ProjectMemoryLaunch> {
    match (status, instance) {
        (Status::Synced, Some(instance)) => Some(ProjectMemoryLaunch::Ready {
            cache: cache.to_owned(),
            name: name.to_owned(),
            instance,
        }),
        (Status::Off | Status::NoAccess | Status::NotOn, _) => None,
        (Status::Synced | Status::Retry, _) => {
            before.or_else(|| Some(ProjectMemoryLaunch::Pending { name: name.into() }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_gets_the_cache_only_after_a_synced_pass_and_nothing_once_memory_is_off() {
        let cache = Path::new("/c.db");
        let pending = Some(ProjectMemoryLaunch::Pending { name: "Atlas".into() });
        let ready = Some(ProjectMemoryLaunch::Ready {
            cache: cache.into(),
            name: "Atlas".into(),
            instance: "i1".into(),
        });
        assert_eq!(after(Status::Retry, None, cache, "Atlas", None), pending);
        assert_eq!(
            after(Status::Synced, Some("i1".into()), cache, "Atlas", pending.clone()),
            ready
        );
        // A failed pass after a synced one keeps the cache: its notes are still there.
        assert_eq!(after(Status::Retry, None, cache, "Atlas", ready.clone()), ready);
        assert_eq!(after(Status::Off, None, cache, "Atlas", ready.clone()), None);
        assert_eq!(after(Status::NoAccess, None, cache, "Atlas", ready), None);
    }
}
