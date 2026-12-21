//! Where a repository's pull requests live, and the command-line tool that reaches them: GitHub through
//! `gh`, GitLab (gitlab.com and self-managed) through `glab`, each with the person's own sign-in, never read here.
//!
//! The host comes from the repository's `origin` remote ([`HostOfRepo::of_repo`]): `gitlab.com`, or a host name with a
//! `gitlab` label (`gitlab.example.com`), is GitLab. A self-managed GitLab under another name is set per repository
//! with `git config nexus.host gitlab`. Everything else stays GitHub, as before. GitLab calls a pull request a merge
//! request and numbers it `!123`: [`Host`] carries those words for the app's messages, and the windows get the host
//! with each project (`Project::host`) and each pull request. T3 Code tells hosts apart the same way
//! (packages/source-control-gitlab/src/shared/definition.ts).
//!
//! Each host's own commands and answers live in its module: GitHub's in `git.rs` and the desktop's `pull_request.rs`,
//! GitLab's in [`crate::gitlab`]. Another host, such as Bitbucket, is one more variant here and one more module.

use std::path::Path;

pub use nexus_session_types::source_host::Host;

/// Reads a repository's host from its git config. A trait, because [`Host`] lives in `nexus-session-types`, which
/// reads no files.
pub trait HostOfRepo {
    /// The host of the repository at `path` (a worktree too): its `nexus.host` setting, else its first remote's
    /// (`origin` first), else GitHub. Reads the config file without running git.
    fn of_repo(path: &Path) -> Host;
}

impl HostOfRepo for Host {
    fn of_repo(path: &Path) -> Host {
        let config = crate::git::config_text(path).unwrap_or_default();
        if let Some(set) = crate::git::config_value(&config, "nexus", "host") {
            match set.to_ascii_lowercase().as_str() {
                "gitlab" => return Host::GitLab,
                "github" => return Host::GitHub,
                _ => {}
            }
        }
        crate::git::remotes(path)
            .first()
            .and_then(|url| Host::of_url(url))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_host_of_a_repository_and_its_setting() {
        let root = std::env::temp_dir().join(format!("nexus-host-{}", uuid::Uuid::new_v4().simple()));
        let git = root.join(".git");
        std::fs::create_dir_all(&git).expect("git folder");
        let write = |text: &str| std::fs::write(git.join("config"), text).expect("config");
        write(
            "[remote \"upstream\"]\n\turl = https://github.com/a/b.git\n[remote \"origin\"]\n\turl = git@gitlab.com:a/b.git\n",
        );
        assert_eq!(Host::of_repo(&root), Host::GitLab);
        write("[remote \"origin\"]\n\turl = https://git.corp.example/a/b.git\n");
        assert_eq!(Host::of_repo(&root), Host::GitHub);
        write("[remote \"origin\"]\n\turl = https://git.corp.example/a/b.git\n[nexus]\n\thost = GitLab\n");
        assert_eq!(Host::of_repo(&root), Host::GitLab);
        assert_eq!(Host::of_repo(&root.join("absent")), Host::GitHub);
        let _ = std::fs::remove_dir_all(&root);
    }
}
