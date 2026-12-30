//! A clone that Nexus just made of one of the organization's own repositories starts trusted, with no question.
//!
//! A repository counts when it belongs to a GitHub account that the organization connected with its GitHub App. Gateway
//! says so, and is asked as the clone ends. What a folder says about itself is no proof, so only a folder that Nexus
//! cloned a moment ago is looked at, and a folder that was there before keeps the question.
//!
//! The yes is kept as the person's own answer is. They change it in the same places.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::{Result, Workbench};

/// The end of a clone waits this long for Gateway at most. Without an answer the question stays.
const WAIT: Duration = Duration::from_secs(4);

impl Workbench {
    /// Trusts the project when each of `clones`, which Nexus just made for it, is one of the organization's
    /// repositories. Answers whether it did. An answer that the project has stays, and so does a "Don't trust" that the
    /// person gave another copy of the same repository.
    pub(crate) async fn trust_own_clones(&self, project: &str, clones: Vec<PathBuf>) -> Result<bool> {
        let Some(gateway) = self.inner.host.bots_gateway() else {
            return Ok(false);
        };
        let read = tokio::time::timeout(WAIT, gateway.get(nexus_client::projects::LINKED_REPOS)).await;
        let Ok(Ok(linked)) = read else {
            return Ok(false);
        };
        let owned = owned(&linked);
        let (workbench, project) = (self.clone(), project.to_owned());
        crate::api::blocking(move || {
            let path = workbench.inner.host.tool_path();
            let names: Option<BTreeSet<String>> = clones.iter().map(|clone| cloned_from(clone, &path)).collect();
            let Some(names) = names.filter(|names| !names.is_empty() && names.is_subset(&owned)) else {
                return Ok(false);
            };
            if workbench.distrusts_a_copy(&names)? {
                return Ok(false);
            }
            workbench.trust_own_project(&project)
        })
        .await
    }

    /// Whether the person answered "Don't trust" for another project of one of these repositories.
    fn distrusts_a_copy(&self, names: &BTreeSet<String>) -> Result<bool> {
        let store = self.store();
        for project in store.projects()? {
            if store.claude_trust(&project.id)? != Some(false) {
                continue;
            }
            let remotes = crate::git::remotes(Path::new(&project.path));
            if remotes
                .iter()
                .filter_map(|url| github_name(url))
                .any(|name| names.contains(&name))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The repository that git cloned to `clone`, by the address it took after the person's own settings.
fn cloned_from(clone: &Path, path: &str) -> Option<String> {
    let urls = crate::clone::origin_urls(clone, path);
    let mut names = urls.iter().map(|url| github_name(url));
    let first = names.next()??;
    names.all(|name| name.as_ref() == Some(&first)).then_some(first)
}

/// `owner/name` in lower case, for an address that proves that GitHub answers (HTTPS or SSH).
fn github_name(url: &str) -> Option<String> {
    let url = url.trim();
    let path = match url.split_once("://") {
        Some(("https", rest)) => {
            let (host, path) = rest.split_once('/')?;
            (host.rsplit_once('@').map_or(host, |(_, host)| host) == "github.com").then_some(path)?
        }
        Some(("ssh", rest)) => rest.strip_prefix("git@github.com/")?,
        Some(_) => return None,
        None => url.strip_prefix("git@github.com:")?,
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (plain(owner) && plain(name)).then(|| path.to_ascii_lowercase())
}

/// The names of the repositories in Gateway's list that belong to the account whose installation lists them. An
/// installation can also list a repository that has since moved to another owner.
fn owned(linked: &Value) -> BTreeSet<String> {
    let list = |key: &str| linked[key].as_array().into_iter().flatten();
    let account = |id: &str| {
        let installation = list("installations").find(|installation| installation["id"].as_str() == Some(id));
        installation?["account"].as_str()
    };
    let owned = list("repositories").filter_map(|repository| {
        // `<installation>:<GitHub's number>`.
        let (installation, _) = repository["id"].as_str()?.split_once(':')?;
        let name = repository["fullName"].as_str()?;
        let (owner, _) = name.split_once('/')?;
        owner
            .eq_ignore_ascii_case(account(installation)?)
            .then(|| name.to_ascii_lowercase())
    });
    owned.collect()
}

#[cfg(test)]
#[path = "own_clones_tests.rs"]
mod tests;
