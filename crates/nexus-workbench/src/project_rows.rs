//! Projects as the core protocol says them.

use nexus_protocol::rows;

use crate::event::Project;
use crate::{Result, Workbench};

/// A project as the core protocol says it. A project here is a folder, which no organization owns.
pub fn project_row(project: Project) -> rows::Project {
    let mut repositories: Vec<String> = Vec::new();
    for repository in project.remotes.iter().filter_map(|remote| repository(remote)) {
        if !repositories.contains(&repository) {
            repositories.push(repository);
        }
    }
    rows::Project {
        id: project.id,
        name: project.name,
        org: None,
        git: Some(project.branch.is_some()),
        repositories,
        pinned: project.pinned,
        archived: project.archived,
        cloud: None,
    }
}

/// `github.com/acme/web` of a remote, in any of git's forms. None: a folder, or no repository's address.
fn repository(remote: &str) -> Option<String> {
    let path = crate::pull_link::repo_of_remote(remote)?;
    let host = match remote.trim().split_once("://") {
        Some((_, rest)) => rest.split('/').next()?,
        None => remote.trim().split_once(':')?.0,
    };
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = host.split_once(':').map_or(host, |(host, _)| host);
    (!host.is_empty()).then(|| format!("{}/{path}", host.to_lowercase()))
}

impl Workbench {
    /// The projects that apps list, archived ones too, as the core protocol says them.
    pub fn listed_projects(&self) -> Result<Vec<rows::Project>> {
        let none = self.no_project_ids()?;
        let projects = self.projects()?.into_iter();
        Ok(projects
            .filter(|project| !none.contains(&project.id))
            .map(project_row)
            .collect())
    }

    /// Fills in the project of `scope`'s organization that each folder is the person's own copy of.
    pub fn show_cloud_projects(&self, scope: &str, projects: &mut [rows::Project]) -> Result<()> {
        let mut picked = self.store().cloud_projects(scope)?;
        for project in projects {
            project.cloud = picked.remove(&project.id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::repository;

    #[test]
    fn a_repository_has_one_name_in_each_form_of_its_address() {
        for remote in [
            "https://github.com/Acme/web.git",
            "https://me:secret@GitHub.com/acme/web",
            "ssh://git@github.com:22/acme/web.git",
            "git@github.com:acme/web.git",
        ] {
            assert_eq!(repository(remote).as_deref(), Some("github.com/acme/web"), "{remote}");
        }
        assert_eq!(
            repository("https://gitlab.example/group/sub/app").as_deref(),
            Some("gitlab.example/group/sub/app")
        );
        for folder in ["/srv/git/web.git", "file:///srv/git/web.git", "../web"] {
            assert_eq!(repository(folder), None, "{folder}");
        }
    }
}
