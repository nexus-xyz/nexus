//! The core protocol's `searchProjectFiles`: a project's files by name before any session runs in it, so that the app
//! can name them in a new session's first message.
//!
//! A path is relative to the project's folder, as a session on this computer has it. With the organization's
//! project's repositories, only the folder's clones of them count, and each file also gets the path that a cloud
//! session finds it at: its repository's folder, named as a cloud machine names it, then the path in the repository.
//! A cloud machine clones every repository of the project into the project's folder, even a single one, and the
//! session starts there (`cloud_setup`).

use std::path::Path;

use nexus_protocol::project_files::{ProjectFileMatch, SearchProjectFilesAnswer, SearchProjectFilesArgs};
use nexus_protocol::workspace::SearchBy;

use super::clone_staging::PREFIX;
use super::cloud_clone::{is_clone_of, repositories};
use super::path::join;
use super::{Found, Problem, files, page, page_size};
use crate::Workbench;

/// A folder of the project to search, from its folder ("" is the project's folder itself), and where a cloud machine
/// has it. None: no cloud machine has it, as the project has no repositories to say.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Part {
    local: String,
    cloud: Option<String>,
}

/// The folders of `root` to search for `sources`, GitHub's `owner/name` of each repository. With none, the whole
/// folder. Else each repository's clone: the folder itself, or the first folder right inside it, by name, whose
/// `origin` is the repository. A repository with no clone here is left out.
fn parts(root: &Path, sources: &[String]) -> Found<Vec<Part>> {
    if sources.is_empty() {
        return Ok(vec![Part {
            local: String::new(),
            cloud: None,
        }]);
    }
    let named = repositories(sources).map_err(|reason| Problem::argument("repositories", reason))?;
    let mut inside: Vec<String> = std::fs::read_dir(root)
        .map_err(|error| Problem::failed(format!("Could not read the project's folder: {error}")))?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        // A clone that is not whole yet is in a hidden folder.
        .filter(|name| !name.starts_with(PREFIX))
        .collect();
    inside.sort();
    let mut found: Vec<Part> = Vec::new();
    for repository in named {
        let local = if is_clone_of(root, &repository.source) {
            Some(String::new())
        } else {
            let free = |name: &&String| !found.iter().any(|part| part.local == **name);
            let clone = inside
                .iter()
                .filter(free)
                .find(|name| is_clone_of(&root.join(name), &repository.source));
            clone.cloned()
        };
        if let Some(local) = local.filter(|local| !found.iter().any(|part| part.local == *local)) {
            found.push(Part {
                local,
                cloud: Some(repository.folder),
            });
        }
    }
    Ok(found)
}

/// `path` of a file in `part`, as a cloud session has it.
fn cloud_path(part: &Part, path: &str) -> Option<String> {
    let cloud = part.cloud.as_deref()?;
    let inside = match part.local.as_str() {
        "" => path,
        local => path.strip_prefix(local)?.strip_prefix('/')?,
    };
    Some(join(cloud, inside))
}

/// Files of the project's folder `root` whose path, here or on a cloud machine, holds the query in any letter case.
pub(super) fn search(root: &Path, args: &SearchProjectFilesArgs, size: usize) -> Found<SearchProjectFilesAnswer> {
    if args.by != SearchBy::Name {
        return Err(Problem::argument("by", "A project's files are searched by name."));
    }
    let query = args.query.to_lowercase();
    let mut found: Vec<ProjectFileMatch> = Vec::new();
    for part in parts(root, &args.repositories)? {
        for file in files::files_in(root, &part.local)? {
            let cloud_path = cloud_path(&part, &file.path);
            let named = [Some(&file.path), cloud_path.as_ref()]
                .into_iter()
                .flatten()
                .any(|path| path.to_lowercase().contains(&query));
            // What is gone from the disk and not yet from git is no file.
            if named && root.join(&file.path).symlink_metadata().is_ok() {
                found.push(ProjectFileMatch {
                    path: file.path,
                    cloud_path,
                    tracked: file.tracked,
                    ignored: file.ignored,
                });
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    let (matches, next) = page(found, args.cursor.as_deref(), size, |file| &file.path);
    Ok(SearchProjectFilesAnswer { matches, next })
}

impl Workbench {
    /// `searchProjectFiles`. `most`: the most matches in a page.
    pub async fn search_project_files(
        &self,
        args: SearchProjectFilesArgs,
        most: u32,
    ) -> Found<SearchProjectFilesAnswer> {
        let size = page_size(args.limit, most);
        self.off_thread(move |workbench| {
            let project = workbench.store().project(&args.project);
            let project = project.map_err(Problem::failed)?;
            let project = project.ok_or_else(|| Problem::argument("project", "This computer has no such project."))?;
            let root = Path::new(&project.path);
            if !root.is_dir() {
                return Err(Problem::new("file_not_found", "This project's folder is gone."));
            }
            search(root, &args, size)
        })
        .await
    }
}

#[cfg(test)]
#[path = "project_files_tests.rs"]
mod tests;
