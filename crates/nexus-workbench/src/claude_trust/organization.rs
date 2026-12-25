//! The organization's own repositories: they are trusted with no question, for as long as the person is signed in to
//! that organization.
//!
//! A repository counts when both of these are true. Each is Gateway's own answer, read here:
//!
//! - It is in an open project of the organization. A person's own projects are left out, as the organization does not
//!   answer for them.
//! - It belongs to a GitHub account that the organization itself connected with its GitHub App. A project can name a
//!   repository of somebody else, and that one gets the question like any other.
//!
//! The two are matched on GitHub's number for the repository, never on its name: a name can move to another owner. A
//! link between a folder and a project (`project_links`) is no proof, as an agent can make one.

use std::collections::HashMap;
use std::time::Duration;

use nexus_client::error::Error;
use serde_json::Value;

use crate::Workbench;

/// A session's start waits this long at most.
const WAIT: Duration = Duration::from_secs(4);
const FRESH_MS: i64 = 10 * 60 * 1000;

/// [`refresh`], when the list would decide: nobody answered for the project's repository.
pub(crate) async fn refresh_for(workbench: &Workbench, project: &str) {
    let answer = workbench.store().claude_trust_answer(project);
    if matches!(answer, Ok(None)) {
        refresh(workbench).await;
    }
}

/// Reads the list again when it is old. A failed read keeps the last one; a refusal says that the person is no longer
/// in the organization, and empties it.
async fn refresh(workbench: &Workbench) {
    let scope = workbench.config().scope;
    let gateway = workbench.inner.host.bots_gateway();
    // The scope names Gateway's address and the organization. A client for another address is another account's.
    let Some(gateway) = gateway.filter(|gateway| {
        let address = scope.rsplit_once('|').map(|(address, _)| address.trim_end_matches('/'));
        address == Some(gateway.options().base_url.trim_end_matches('/'))
    }) else {
        return;
    };
    let read_at = workbench.store().organization_repositories_read(&scope);
    if matches!(read_at, Ok(Some(at)) if crate::now_ms() - at < FRESH_MS) {
        return;
    }
    let read = async {
        tokio::try_join!(
            gateway.get(nexus_client::projects::LIST),
            gateway.get(nexus_client::projects::LINKED_REPOS)
        )
    };
    let names = match tokio::time::timeout(WAIT, read).await {
        Ok(Ok((projects, linked))) => names(&projects, &linked),
        Ok(Err(Error::Core(error))) if matches!(error.status, 401 | 403 | 404) => Some(Vec::new()),
        _ => None,
    };
    // The person may have changed organization while Gateway answered.
    if let Some(names) = names
        && workbench.config().scope == scope
        && let Err(error) = workbench.store().set_organization_repositories(&scope, &names)
    {
        eprintln!("nexus-workbench: the organization's repositories were not saved: {error}");
    }
}

/// The organization's repositories, as a remote names them, from Gateway's list of `projects` and its list of the
/// repositories that the organization `linked`. None: one of the two is no such list.
fn names(projects: &Value, linked: &Value) -> Option<Vec<String>> {
    let projects = projects.get("data")?.as_array()?;
    let owned = owned(linked)?;
    let open = projects.iter().filter(|project| {
        project["ownerKind"].as_str() != Some("person") && project.get("archivedAt").is_none_or(Value::is_null)
    });
    let repositories = open.flat_map(|project| project["repos"].as_array().into_iter().flatten());
    let numbers = repositories.filter_map(|repository| repository["repoKey"].as_str()?.strip_prefix("github:"));
    // The project's own name for it is from the day it was added. The linked one follows a rename.
    let names = numbers.filter_map(|number| owned.get(number));
    Some(names.map(|name| format!("github.com/{name}").to_lowercase()).collect())
}

/// The full names of the linked repositories that belong to the account whose installation lists them, by GitHub's
/// number. An installation can also list a repository that has since moved to another owner.
fn owned(linked: &Value) -> Option<HashMap<&str, &str>> {
    let accounts: HashMap<&str, &str> = linked
        .get("installations")?
        .as_array()?
        .iter()
        .filter_map(|installation| Some((installation["id"].as_str()?, installation["account"].as_str()?)))
        .collect();
    let repositories = linked.get("repositories")?.as_array()?.iter();
    let owned = repositories.filter_map(|repository| {
        // `<installation>:<GitHub's number>`.
        let (installation, number) = repository["id"].as_str()?.split_once(':')?;
        let name = repository["fullName"].as_str()?;
        let (owner, _) = name.split_once('/')?;
        let account = accounts.get(installation)?;
        owner.eq_ignore_ascii_case(account).then_some((number, name))
    });
    Some(owned.collect())
}

#[cfg(test)]
#[path = "organization_tests.rs"]
mod tests;
