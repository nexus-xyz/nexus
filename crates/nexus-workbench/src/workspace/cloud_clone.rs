//! The core protocol's `cloneCloudProject`: every repository of an organization's project, side by side in one folder,
//! one after the other, as the Desktop app sets a project up on a computer. The folder becomes the person's own copy of
//! the project (`project_links`), and its setup runs once ([`crate::folder_setup`]).
//!
//! Nothing that was there is deleted, moved or written over. Each repository is cloned in a hidden folder of this clone
//! (`clone_staging`) and gets its name only when it is complete. So a repository's folder is always whole, and a clone that
//! failed or was cut off continues with the ones that are missing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::projects::{CloneState, ProjectClone, RepositoryClone, RepositoryCloneState};

use super::Found;
use super::clone_staging::{PREFIX, Staging, sweep};
use super::clones::{Kept, parent};
use crate::api::{Api, blocking};
use crate::clone::{self, Progress};
use crate::folder_setup::FolderRun;
use crate::project_links::CloudChange;

/// What a file browser leaves in a folder that it showed.
const BROWSER_FILES: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// The most names tried for the project's folder.
const TRIES: usize = 100;

/// A project of the organization as Gateway says it, for its copy on this computer.
#[derive(Debug, Clone)]
pub struct CloudCopy {
    /// The project's id at Gateway.
    pub cloud: String,
    pub name: String,
    /// GitHub's `owner/name` of each repository, in the project's order.
    pub repositories: Vec<String>,
    /// The sessions' scope of its organization.
    pub scope: String,
    /// What links a folder to it.
    pub link: CloudChange,
}

/// Where a clone puts its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Place {
    /// `into` as the call named it.
    into: String,
    folder: PathBuf,
}

/// One repository to clone: `owner/name`, and its folder's name in the project's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Repository {
    pub(super) source: String,
    pub(super) folder: String,
}

/// Each repository's folder: its name. Two owners' repositories with the same name have the owner in front. A cloud
/// machine names a project's repositories' folders the same way.
pub(super) fn repositories(sources: &[String]) -> Result<Vec<Repository>, String> {
    let mut named = Vec::new();
    for source in sources {
        let Ok(clone::Source::GitHub { owner, repo }) = clone::parse(source) else {
            return Err(format!("{source} is no GitHub repository."));
        };
        named.push((source.clone(), owner, repo));
    }
    let shared = |repo: &str| {
        named
            .iter()
            .filter(|(_, _, other)| other.eq_ignore_ascii_case(repo))
            .count()
            > 1
    };
    let folder = |owner: &str, repo: &str| match shared(repo) {
        true => format!("{owner}-{repo}"),
        false => repo.to_owned(),
    };
    Ok(named
        .iter()
        .map(|(source, owner, repo)| Repository {
            source: source.clone(),
            folder: folder(owner, repo),
        })
        .collect())
}

/// The name of a project's folder: the project's own, without what a file system refuses.
fn folder_name(name: &str) -> String {
    let refused = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let safe: String = name.chars().map(|c| if refused(c) { '-' } else { c }).collect();
    // Windows drops a name's last dots and spaces, and `..` is no name.
    let safe = safe.trim().trim_end_matches(['.', ' ']);
    if safe.is_empty() { "project".into() } else { safe.into() }
}

/// Whether `folder` is a whole clone of GitHub's `source`. Its own config says so: git itself would also find a
/// repository around the folder.
pub(super) fn is_clone_of(folder: &Path, source: &str) -> bool {
    let config = std::fs::read_to_string(folder.join(".git/config")).unwrap_or_default();
    let mut lines = config.lines().map(str::trim);
    let origin = lines
        .by_ref()
        .skip_while(|line| *line != r#"[remote "origin"]"#)
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("url")?.trim_start().strip_prefix('='));
    let origin = origin.and_then(|url| clone::parse(url).ok());
    origin.and_then(|origin| clone::github_key(&origin)) == Some(source.to_ascii_lowercase())
}

/// Whether the project can go in `folder`: it is not there, it holds only this project's repositories, or it is this
/// project's copy already (`ours`), which may hold more.
fn fits(folder: &Path, repositories: &[Repository], ours: bool) -> bool {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => return error.kind() == std::io::ErrorKind::NotFound && folder.symlink_metadata().is_err(),
    };
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if let Some(repository) = repositories.iter().find(|repository| repository.folder == name) {
            if !is_clone_of(&entry.path(), &repository.source) {
                return false;
            }
        } else if !ours && !name.starts_with(PREFIX) && !BROWSER_FILES.contains(&&*name) {
            return false;
        }
    }
    true
}

/// The folder of project `name` in `parent`: its name, or the first free `<name>-N`.
fn free_folder(parent: &Path, name: &str, free: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let name = folder_name(name);
    let named = |n: usize| match n {
        1 => parent.join(&name),
        n => parent.join(format!("{name}-{n}")),
    };
    (1..=TRIES).map(named).find(|folder| free(folder))
}

/// Clones one repository, `owner/name`, into a folder that is not there.
type Cloner<'a> = dyn Fn(&str, &Path, &dyn Fn(Progress)) -> Result<(), String> + 'a;

/// What [`clone_all`] says as it goes: a repository's place in the list, and how it is.
enum Step {
    Runs(Progress),
    Ended(Result<(), String>),
}

/// Clones each of `repositories` that `folder` does not have, and answers whether it has them all. One that fails does
/// not stop the others. `id` is the clone's own.
fn clone_all(
    folder: &Path,
    repositories: &[Repository],
    id: &str,
    cloner: &Cloner<'_>,
    hear: &dyn Fn(usize, Step),
) -> Result<bool, String> {
    let failed = |what: &Path, error: std::io::Error| format!("Could not create {}: {error}", what.display());
    std::fs::create_dir_all(folder).map_err(|error| failed(folder, error))?;
    sweep(folder);
    let mut staging: Option<Staging> = None;
    let mut all = true;
    for (at, repository) in repositories.iter().enumerate() {
        let place = folder.join(&repository.folder);
        let cloned = if is_clone_of(&place, &repository.source) {
            Ok(())
        } else {
            let hidden = match &mut staging {
                Some(staging) => staging,
                none => none.insert(Staging::make(folder, id).map_err(|error| failed(folder, error))?),
            };
            let made = hidden.folder.join(&repository.folder);
            cloner(&repository.source, &made, &|progress| hear(at, Step::Runs(progress)))
                .and_then(|()| takes_its_place(&made, &place))
        };
        all &= cloned.is_ok();
        hear(at, Step::Ended(cloned));
    }
    Ok(all)
}

/// Moves the whole clone at `made` to `place`, unless something came there meanwhile. Then the clone goes away.
fn takes_its_place(made: &Path, place: &Path) -> Result<(), String> {
    let moved = if place.symlink_metadata().is_ok() {
        Err(format!("There is something at {} already.", place.display()))
    } else {
        std::fs::rename(made, place).map_err(|error| format!("Could not create {}: {error}", place.display()))
    };
    if moved.is_err() {
        let _ = std::fs::remove_dir_all(made);
    }
    moved
}

/// What the person hears of a setup that did not end well. Its output stays out: a script can print a secret.
fn setup_error(run: Result<Option<FolderRun>, String>) -> Option<ErrorObject> {
    let message = match run {
        Ok(Some(run)) if run.failed() => match run.exit_code {
            Some(code) => format!("The setup of the project's folder ended with exit code {code}."),
            None => "The setup of the project's folder did not end.".into(),
        },
        Ok(_) => return None,
        Err(error) => error,
    };
    Some(ErrorObject::new("setup_failed", message))
}

impl Api {
    /// `cloneCloudProject`: starts the clone, and answers where it stands. The same project into the same folder, while
    /// it is cloned, is the clone that runs.
    pub async fn clone_cloud_project(&self, copy: CloudCopy, into: Option<String>) -> Found<ProjectClone> {
        let into = parent(into)?;
        let repositories = repositories(&copy.repositories).map_err(super::Problem::failed)?;
        let api = self.clone();
        let (started, runs) = blocking(move || api.starts(copy, into, repositories))
            .await
            .map_err(super::Problem::failed)?;
        if let Some(run) = runs {
            self.clones_moved();
            let (api, id) = (self.clone(), started.id.clone());
            nexus_task::spawn(async move {
                let cloned = api.clones_into(&id, run).await;
                api.on_clone(&id, |kept| {
                    kept.ended = Some(Instant::now());
                    kept.clone.stage = None;
                    kept.clone.percent = None;
                    match cloned {
                        Ok(project) => {
                            kept.clone.state = CloneState::Done;
                            kept.clone.project = Some(project);
                        }
                        Err(reason) => {
                            kept.clone.state = CloneState::Failed;
                            kept.clone.error = Some(ErrorObject::new("clone_failed", reason));
                        }
                    }
                });
            });
        }
        Ok(started)
    }

    /// Finds the folder and notes the clone, with no other clone in between. None: it runs already.
    fn starts(
        &self,
        copy: CloudCopy,
        into: String,
        repositories: Vec<Repository>,
    ) -> crate::Result<(ProjectClone, Option<Run>)> {
        let parent = clone::parent_folder(&into, &self.machine.home()?);
        let linked: HashMap<String, String> = self.workbench().store().cloud_projects(&copy.scope)?;
        let of = |folder: &Path| -> Option<String> {
            let store = self.workbench().store();
            let project = store.project_at(&folder.to_string_lossy()).ok().flatten()?;
            linked.get(&project).cloned()
        };
        let mut clones = self.repository_clones.now();
        let running = || clones.iter().filter(|kept| kept.ended.is_none());
        let same = |kept: &&Kept| {
            kept.clone.cloud.as_ref() == Some(&copy.cloud)
                && kept.place.as_ref().is_some_and(|place| place.into == into)
        };
        if let Some(kept) = running().find(same) {
            return Ok((kept.clone.clone(), None));
        }
        let free = |folder: &Path| {
            let other = of(folder);
            let taken = running().any(|kept| kept.place.as_ref().is_some_and(|place| place.folder == folder));
            !taken
                && other.as_ref().is_none_or(|cloud| *cloud == copy.cloud)
                && fits(folder, &repositories, other.is_some())
        };
        let folder = free_folder(&parent, &copy.name, free)
            .ok_or_else(|| format!("There is no free folder for {} in {}.", copy.name, parent.display()))?;
        let waiting = |repository: &Repository| RepositoryClone {
            source: repository.source.clone(),
            state: RepositoryCloneState::Waiting,
            error: None,
        };
        let clone = ProjectClone {
            id: format!("cl_{}", uuid::Uuid::new_v4().simple()),
            source: copy.name.clone(),
            state: CloneState::Running,
            stage: None,
            percent: None,
            project: None,
            error: None,
            cloud: Some(copy.cloud.clone()),
            repositories: repositories.iter().map(waiting).collect(),
            setup_error: None,
        };
        let place = Place {
            into,
            folder: folder.clone(),
        };
        clones.push(Kept {
            clone: clone.clone(),
            place: Some(place),
            ended: None,
        });
        let run = Run {
            folder,
            repositories,
            link: copy.link,
        };
        Ok((clone, Some(run)))
    }

    /// Changes what is said of clone `id`, and tells the watches.
    fn on_clone(&self, id: &str, change: impl FnOnce(&mut Kept)) {
        if let Some(kept) = self.repository_clones.now().iter_mut().find(|kept| kept.clone.id == id) {
            change(kept);
        }
        self.clones_moved();
    }

    /// Clones the repositories, then makes the folder a project with its link, and sets it up. The project's id.
    async fn clones_into(&self, id: &str, run: Run) -> crate::Result<String> {
        let Run {
            folder,
            repositories,
            link,
        } = run;
        let path = self.machine.tool_path();
        let (api, clone_id, place) = (self.clone(), id.to_owned(), folder.clone());
        let (project, new) = blocking(move || {
            // A folder that was there can hold more than what is cloned now.
            let new = !place.exists();
            let cloner = |source: &str, made: &Path, hear: &dyn Fn(Progress)| {
                clone::clone(&clone::plan(&clone::parse(source)?, &path)?, made, &path, hear)
            };
            let hear = |at: usize, step: Step| {
                api.on_clone(&clone_id, |kept| {
                    let (stage, state, error) = match step {
                        Step::Runs(progress) => (Some(progress), RepositoryCloneState::Running, None),
                        Step::Ended(Ok(())) => (None, RepositoryCloneState::Done, None),
                        Step::Ended(Err(reason)) => {
                            let error = ErrorObject::new("clone_failed", reason);
                            (None, RepositoryCloneState::Failed, Some(error))
                        }
                    };
                    kept.clone.percent = stage.as_ref().and_then(|progress| progress.percent);
                    kept.clone.stage = stage.map(|progress| progress.stage);
                    if let Some(repository) = kept.clone.repositories.get_mut(at) {
                        repository.state = state;
                        repository.error = error;
                    }
                });
            };
            if !clone_all(&place, &repositories, &clone_id, &cloner, &hear)? {
                return Err("Not every repository could be cloned. Clone the project again for the others.".into());
            }
            let project = api.workbench().add_project(&place)?;
            let key = repositories
                .first()
                .map(|repository| repository.source.to_ascii_lowercase());
            let key = key.map(|name| format!("github.com/{name}")).unwrap_or_default();
            api.workbench().store().change_cloud(&project.id, &key, &link)?;
            let clones: Vec<PathBuf> = repositories.iter().map(|one| place.join(&one.folder)).collect();
            Ok((project.id, new.then_some(clones)))
        })
        .await?;
        if let Some(clones) = new
            && let Err(error) = crate::claude_trust::own_clones::trust(self.workbench(), &project, clones).await
        {
            eprintln!("nexus-workbench: could not say whether the new clones are the organization's: {error}");
        }
        self.on_clone(id, |kept| kept.clone.stage = Some("Setting up".into()));
        let error = self.sets_up(&folder).await;
        self.on_clone(id, |kept| kept.clone.setup_error = error);
        Ok(project)
    }

    /// The folder's setup, once: a folder that was set up before keeps its run. Why it failed.
    async fn sets_up(&self, folder: &Path) -> Option<ErrorObject> {
        let (workbench, key) = (self.workbench().clone(), folder.to_path_buf());
        let ran = blocking(move || {
            let key = std::fs::canonicalize(&key).unwrap_or(key);
            workbench.store().folder_setup_run(&key.to_string_lossy())
        });
        if matches!(ran.await, Ok(Some(_))) {
            return None;
        }
        setup_error(self.folder_setup_run(folder.to_string_lossy().into_owned()).await)
    }
}

/// What a clone that starts does.
struct Run {
    folder: PathBuf,
    repositories: Vec<Repository>,
    link: CloudChange,
}

#[cfg(test)]
#[path = "cloud_clone_tests.rs"]
mod tests;
