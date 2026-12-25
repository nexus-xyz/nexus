//! Which repository a folder is a copy of, so that one answer serves every copy, every worktree, and a project that is
//! removed and added again.
//!
//! A repository has two names here. One is what its first remote says (`github.com/owner/name`). The other is its folder
//! on this computer: the main checkout for a worktree, the folder itself outside a repository.
//!
//! Both are claims of the folder, and somebody can hand over a folder with a made-up `.git`. So a name decides only
//! what a repository may *say*: its text loads. Nothing runs because of a name: what runs is allowed by its exact content
//! ([`super::things`]). And its sessions start no others until the folder itself has a yes, or was the same as its
//! remote's main branch, file by file (`Workbench::confirmed_trust`).

use std::path::{Path, PathBuf};

use crate::git::git_dirs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repository {
    /// Its folder on this computer.
    pub folder: String,
    /// `host/owner/name` in lower case.
    pub remote: Option<String>,
}

impl Repository {
    pub(crate) fn of(folder: &Path) -> Self {
        let resolved = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let folder = resolved(folder);
        let top = folder.ancestors().find(|dir| crate::git::is_repo(dir));
        // A repository at the home folder is the person's dotfiles, not this project's.
        let home = std::env::home_dir().map(|home| resolved(&home));
        let top = top.filter(|top| **top == *folder || home.as_deref() != Some(*top));
        let main = top.and_then(main_checkout);
        let remote = main.as_ref().and_then(|_| {
            let remotes = crate::git::remotes(top?);
            remotes.first().and_then(|remote| remote_name(remote))
        });
        Self {
            folder: main.unwrap_or(folder).display().to_string(),
            remote,
        }
    }

    /// The name that what is allowed is kept under.
    pub(crate) fn name(&self) -> &str {
        self.remote.as_deref().unwrap_or(&self.folder)
    }
}

/// The main checkout of the repository or worktree at `top`: `top` itself in the main checkout. None for a `.git` file
/// that names a repository which does not know this worktree: a folder could name any repository of this computer.
pub(crate) fn main_checkout(top: &Path) -> Option<PathBuf> {
    let (own, shared) = git_dirs(top)?;
    if top.join(".git").is_dir() {
        return Some(top.to_path_buf());
    }
    let back = std::fs::read_to_string(own.join("gitdir")).ok();
    let own = own.canonicalize().ok()?;
    let shared = shared.canonicalize().ok()?;
    if own == shared {
        // A submodule, or a repository that keeps its `.git` elsewhere: it has no list of worktrees to ask.
        return Some(top.to_path_buf());
    }
    let back = own.join(back?.trim()).canonicalize().ok()?;
    if !own.starts_with(&shared) || back != top.join(".git").canonicalize().ok()? {
        return None;
    }
    match shared.file_name().is_some_and(|name| name == ".git") {
        true => shared.parent().map(Path::to_path_buf),
        false => Some(shared),
    }
}

/// The repository that a remote's address names. None for a folder, and for an address with anything unusual in it.
pub(crate) fn remote_name(remote: &str) -> Option<String> {
    parts(remote).map(|(host, path)| format!("{host}/{path}").to_lowercase())
}

/// The address to ask the remote itself at. None when it does not prove who answers (`http`, `git`).
pub(crate) fn address(remote: &str) -> Option<String> {
    let (host, path) = parts(remote)?;
    match remote.trim().split_once("://") {
        Some((scheme, _)) if scheme.eq_ignore_ascii_case("https") => Some(format!("https://{host}/{path}")),
        Some((scheme, _)) if scheme.eq_ignore_ascii_case("ssh") => Some(format!("ssh://git@{host}/{path}")),
        Some(_) => None,
        None => Some(format!("git@{host}:{path}")),
    }
}

/// The host and the path of a remote's address.
fn parts(remote: &str) -> Option<(&str, &str)> {
    let remote = remote.trim();
    let (host, path) = match remote.split_once("://") {
        Some((scheme, rest)) => {
            if !["https", "http", "ssh", "git"].contains(&scheme.to_ascii_lowercase().as_str()) {
                return None;
            }
            rest.split_once('/')?
        }
        // git's short form, `git@host:owner/name`. A Windows path has one letter before its colon.
        None => remote.split_once(':').filter(|(host, _)| host.len() > 1)?,
    };
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let plain = |text: &str| {
        !text.is_empty()
            && !text.starts_with(['-', '.'])
            && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c))
    };
    let host = host.strip_suffix(":443").unwrap_or(host);
    (plain(host) && path.contains('/') && path.split('/').all(plain)).then_some((host, path))
}

#[cfg(test)]
#[path = "repository_tests.rs"]
mod tests;
