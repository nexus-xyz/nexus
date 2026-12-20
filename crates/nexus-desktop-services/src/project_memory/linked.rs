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
    target: Target,
    name: String,
    /// The local projects the sync's status reaches; shared with its status callback.
    locals: Rc<RefCell<BTreeSet<String>>>,
    /// What a session launched now gets.
    state: Rc<RefCell<Option<ProjectMemoryLaunch>>>,
}

#[derive(Default)]
struct Syncs {
    /// The account and the sign-in ([`engine::credential`]) the running syncs belong to.
    signed_in: Option<(String, String)>,
    running: BTreeMap<String, Running>,
}

impl Global for Syncs {}

/// Sync exactly `links` for `account` (`projects_mode::scope`), with the client `current_client` gives
/// (`nexus_desktop_gateway::current_client`); None, the flag off, or no client stops every sync. Another sign-in,
/// even to the same account, restarts them, so no edit goes out under a sign-in it was not made in.
pub fn update(account: Option<String>, links: Vec<Link>, current_client: fn() -> Option<Client>, cx: &mut App) {
    let credential = current_client().map(|client| engine::credential(&client));
    let wanted = match (crate::config::project_memory_enabled(), account, credential) {
        (true, Some(account), Some(credential)) => Some((account, credential, links)),
        _ => None,
    };
    let mut syncs = std::mem::take(cx.default_global::<Syncs>());
    let signed_in = wanted
        .as_ref()
        .map(|(account, credential, _)| (account.clone(), credential.clone()));
    if syncs.signed_in != signed_in {
        stop_all(&mut syncs);
        syncs.signed_in = signed_in;
    }
    if let (Some((account, credential, links)), Some(root)) = (wanted, root()) {
        let links: BTreeMap<_, _> = links
            .into_iter()
            .map(|link| (link.gateway_project.clone(), link))
            .collect();
        for (project, running) in std::mem::take(&mut syncs.running) {
            match links.get(&project) {
                Some(link) if link.name == running.name => {
                    syncs.running.insert(project, running);
                }
                Some(_) => unpublish(&running.locals.borrow()),
                None => {
                    // Its notes stay until its own state route confirms it is gone; a missing link proves nothing.
                    unpublish(&running.locals.borrow());
                    let target = running.target.clone();
                    drop(running);
                    engine::confirm_removal(target, current_client);
                }
            }
        }
        for (project, link) in links {
            match syncs.running.get(&project) {
                Some(running) => relink(running, &link.local_projects),
                None => {
                    let running = start(&root, &account, &credential, link, current_client, cx);
                    syncs.running.insert(project, running);
                }
            }
        }
    }
    cx.set_global(syncs);
}

/// The person signed out: every sync stops, and every cache on this computer is removed with its unsent changes and
/// any copy set aside at a layout upgrade.
/// The app has one sign-in, so a cache any earlier account or organization left behind goes too.
pub fn sign_out(cx: &mut App) {
    let mut syncs = std::mem::take(cx.default_global::<Syncs>());
    stop_all(&mut syncs);
    syncs.signed_in = None;
    if let Some(root) = root()
        && let Err(error) = remove_all(&root)
    {
        log::warn!("project memory: the caches were not removed: {}", error.kind());
    }
    cx.set_global(syncs);
}

/// Remove every account's caches under `root`.
fn remove_all(root: &Path) -> std::io::Result<()> {
    let accounts = match std::fs::read_dir(root.join("projects")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for account in accounts {
        let dir = account?.path();
        if !dir.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|extension| extension == "db") {
                ProjectCache::remove(&path)?;
            }
        }
        // A copy set aside at a layout upgrade holds this account's notes too, so it leaves with them (D120).
        for entry in std::fs::read_dir(&dir)? {
            let path = entry?.path();
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().contains(".pre-v1-"))
            {
                std::fs::remove_file(&path)?;
            }
        }
        let _ = std::fs::remove_dir(&dir);
    }
    Ok(())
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

fn start(
    root: &Path,
    account: &str,
    credential: &str,
    link: Link,
    current_client: fn() -> Option<Client>,
    cx: &mut App,
) -> Running {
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
        credential: credential.to_owned(),
    };
    let (heard, held) = (locals.clone(), state.clone());
    let name = link.name.clone();
    let engine = engine::start(
        target.clone(),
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
        target,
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

    /// Judge item 4: a sign-out removes the caches every earlier account or organization left, not only the last.
    #[test]
    fn a_sign_out_removes_every_accounts_caches() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let caches = [
            ProjectCache::path(tmp.path(), "gw|person|org-a", "prj_1"),
            ProjectCache::path(tmp.path(), "gw|person|org-b", "prj_2"),
        ];
        for path in &caches {
            ProjectCache::open(path).expect("open");
        }
        let mut aside = caches[0].as_os_str().to_owned();
        aside.push(".pre-v1-1700000000");
        std::fs::write(&aside, b"old layout").expect("set aside");
        remove_all(tmp.path()).expect("remove");
        assert!(caches.iter().all(|path| !path.exists()));
        assert!(!Path::new(&aside).exists());
        assert!(!ProjectCache::account_dir(tmp.path(), "gw|person|org-a").exists());
    }
}
