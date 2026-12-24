//! The repositories of the projects of the organization that the person is signed in to. They are trusted with no
//! question, for as long as the person is signed in to that organization.
//!
//! The list is Gateway's own answer, read here. A link between a folder and a project (`project_links`) is no proof:
//! an agent can make one. A person's own projects are left out, as the organization does not answer for them.

use std::time::Duration;

use nexus_client::error::Error;
use serde_json::Value;

use crate::Workbench;

/// A session's start waits this long at most.
const WAIT: Duration = Duration::from_secs(4);
const FRESH_MS: i64 = 10 * 60 * 1000;

/// [`refresh`], when the list would decide: nobody answered for the project's repository.
pub(super) async fn refresh_for(workbench: &Workbench, project: &str) {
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
    let read = tokio::time::timeout(WAIT, gateway.get(nexus_client::projects::LIST)).await;
    let names = match read {
        Ok(Ok(list)) => names(&list),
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

/// The repositories in Gateway's list of projects, as a remote names them. None: it is no such list.
fn names(list: &Value) -> Option<Vec<String>> {
    let projects = list.get("data")?.as_array()?;
    let open = projects.iter().filter(|project| {
        project["ownerKind"].as_str() != Some("person") && project.get("archivedAt").is_none_or(Value::is_null)
    });
    let repositories = open.flat_map(|project| project["repos"].as_array().into_iter().flatten());
    let names = repositories.filter_map(|repository| repository["fullName"].as_str());
    Some(names.map(|name| format!("github.com/{name}").to_lowercase()).collect())
}

#[cfg(test)]
#[path = "organization_tests.rs"]
mod tests;
