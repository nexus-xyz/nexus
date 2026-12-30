//! `searchProjectFiles` over the folders of `setup.projectFolders`, as the engine searches a real one.

use nexus_protocol::conformance::{FileGit, SetupWorkspace};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::project_files::{ProjectFileMatch, SearchProjectFilesArgs};
use nexus_protocol::workspace::SearchBy;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};
use crate::workspace::page;

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

/// `path` without the folder `folder` in front. The empty folder holds every path.
fn within<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    match folder {
        "" => Some(path),
        folder => path.strip_prefix(folder)?.strip_prefix('/'),
    }
}

/// Each repository's folder on a cloud machine: its name, with its owner in front when two share a name.
fn cloud_folders(sources: &[String]) -> Vec<String> {
    let name = |source: &str| source.rsplit('/').next().unwrap_or(source).to_ascii_lowercase();
    let folder = |source: &String| {
        let shared = sources.iter().filter(|other| name(other) == name(source)).count() > 1;
        match source.split_once('/') {
            Some((owner, repo)) if shared => format!("{owner}-{repo}"),
            Some((_, repo)) => repo.to_owned(),
            None => source.clone(),
        }
    };
    sources.iter().map(folder).collect()
}

/// The folders to search, each with its folder on a cloud machine: the whole folder with no `sources`, else each
/// repository's clone, the folder itself or the first one inside it whose `origin` is the repository.
fn parts(folder: &SetupWorkspace, sources: &[String]) -> Vec<(String, Option<String>)> {
    if sources.is_empty() {
        return vec![(String::new(), None)];
    }
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for (source, cloud) in sources.iter().zip(cloud_folders(sources)) {
        let clone = folder
            .origins
            .iter()
            .filter(|(local, _)| local.is_empty() || folder.repositories.contains(local))
            .filter(|(local, _)| !found.iter().any(|(taken, _)| taken == *local))
            .find(|(_, origin)| origin.eq_ignore_ascii_case(source));
        if let Some((local, _)) = clone {
            found.push((local.clone(), Some(cloud)));
        }
    }
    found
}

impl FakeServer {
    pub(crate) fn search_project_files(&self, args: &Value) -> Answer {
        let args: SearchProjectFilesArgs = parse(args)?;
        self.project(&args.project)
            .ok_or_else(|| refused("project", "There is no such project."))?;
        if args.by != SearchBy::Name {
            return Err(refused("by", "A project's files are searched by name."));
        }
        let empty = SetupWorkspace::default();
        let folder = self.project_folders.get(&args.project).unwrap_or(&empty);
        let query = args.query.to_lowercase();
        let in_repository =
            |path: &str| folder.repository || folder.repositories.iter().any(|name| within(path, name).is_some());
        let mut found: Vec<ProjectFileMatch> = Vec::new();
        for (local, cloud) in parts(folder, &args.repositories) {
            for (path, file) in &folder.files {
                let there = file.text.is_some() || file.base64.is_some();
                let Some(inside) = within(path, &local).filter(|_| there && !path.split('/').any(|n| n == ".git"))
                else {
                    continue;
                };
                let cloud_path = cloud.as_ref().map(|cloud| format!("{cloud}/{inside}"));
                let named = [Some(path), cloud_path.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|path| path.to_lowercase().contains(&query));
                if named {
                    found.push(ProjectFileMatch {
                        path: path.clone(),
                        cloud_path,
                        tracked: file.git == FileGit::Tracked && in_repository(path),
                        ignored: file.git == FileGit::Ignored,
                    });
                }
            }
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let (matches, next) = page(found, args.cursor.as_deref(), args.limit, self.limits.search_matches)?;
        let mut answer = json!({"matches": matches});
        if let Some(next) = next {
            answer["next"] = next.into();
        }
        Ok(answer)
    }
}
