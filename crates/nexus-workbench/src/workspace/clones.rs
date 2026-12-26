//! The core protocol's `cloneProject`. The clone itself is [`Api::project_clone`]'s: this keeps where each one stands,
//! for the watches on the projects.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use nexus_protocol::error::ErrorObject;
use nexus_protocol::projects::{CloneState, ProjectClone};

use super::{Found, Problem};
use crate::api::Api;
use crate::clone;
use crate::git::without_credentials;
use crate::session_feed::Moved;

/// How long a clone that ended stays, for an app that connects again.
const KEPT: Duration = Duration::from_secs(10 * 60);

pub(super) struct Kept {
    pub(super) clone: ProjectClone,
    /// Where a project of the organization goes, so another one gets another folder. None: one repository.
    pub(super) place: Option<super::cloud_clone::Place>,
    pub(super) ended: Option<Instant>,
}

/// The clones that run, and those that ended a short time ago.
#[derive(Default)]
pub(crate) struct Clones(Mutex<Vec<Kept>>);

impl Clones {
    pub(super) fn now(&self) -> MutexGuard<'_, Vec<Kept>> {
        let mut clones = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        clones.retain(|kept| kept.ended.is_none_or(|at| at.elapsed() < KEPT));
        clones
    }
}

/// `message` without the credentials that `source` has: git can repeat the address.
fn without_secret(message: &str, source: &str) -> String {
    let address = source.split_once("://").and_then(|(_, rest)| rest.split('/').next());
    let Some((user, _)) = address.and_then(|address| address.rsplit_once('@')) else {
        return message.to_owned();
    };
    let message = message.replace(&format!("{user}@"), "");
    match user.split_once(':') {
        Some((_, password)) if !password.is_empty() => message.replace(password, "…"),
        _ => message,
    }
}

/// The folder that `into` names, as the person wrote it. Blank: the home folder.
pub(super) fn parent(into: Option<String>) -> Found<String> {
    let into = into.unwrap_or_default().trim().to_owned();
    // Any other path would be read from this process's own folder.
    if !into.is_empty() && !into.starts_with('~') && !std::path::Path::new(&into).is_absolute() {
        return Err(Problem::argument("into", format!("{into} is not a full path.")));
    }
    Ok(into)
}

impl Api {
    /// `cloneProject`: starts the clone, and answers where it stands.
    pub async fn clone_project(&self, source: String, into: Option<String>) -> Found<ProjectClone> {
        clone::parse(&source).map_err(|reason| Problem::argument("source", reason))?;
        let into = parent(into)?;
        let clone = ProjectClone {
            id: format!("cl_{}", uuid::Uuid::new_v4().simple()),
            source: without_credentials(source.trim()),
            state: CloneState::Running,
            stage: None,
            percent: None,
            project: None,
            error: None,
            cloud: None,
            repositories: Vec::new(),
            setup_error: None,
        };
        self.repository_clones.now().push(Kept {
            clone: clone.clone(),
            place: None,
            ended: None,
        });
        self.clones_moved();
        let (api, id) = (self.clone(), clone.id.clone());
        nexus_task::spawn(async move {
            let cloned = api.project_clone(source.clone(), into, id.clone()).await;
            if let Some(kept) = api.repository_clones.now().iter_mut().find(|kept| kept.clone.id == id) {
                kept.ended = Some(Instant::now());
                match cloned {
                    Ok(project) => {
                        kept.clone.state = CloneState::Done;
                        kept.clone.project = Some(project.id);
                    }
                    Err(reason) => {
                        kept.clone.state = CloneState::Failed;
                        kept.clone.error = Some(ErrorObject::new("clone_failed", without_secret(&reason, &source)));
                    }
                }
            }
            api.clones_moved();
        });
        Ok(clone)
    }

    pub(crate) fn clones_moved(&self) {
        self.workbench().inner.host.moved(Moved::Projects);
    }

    /// The clones that run, and those that ended a short time ago, oldest first.
    pub fn project_clones(&self) -> Vec<ProjectClone> {
        let mut clones: Vec<ProjectClone> = self
            .repository_clones
            .now()
            .iter()
            .map(|kept| kept.clone.clone())
            .collect();
        for clone in clones.iter_mut().filter(|clone| clone.state == CloneState::Running) {
            // `cloud_clone` writes its own.
            if clone.cloud.is_some() {
                continue;
            }
            let progress = self.clone_progress(&clone.id);
            clone.percent = progress.as_ref().and_then(|progress| progress.percent);
            clone.stage = progress.map(|progress| progress.stage);
        }
        clones
    }
}

#[cfg(test)]
mod tests {
    use super::without_secret;

    #[test]
    fn a_failure_names_no_credentials() {
        let source = "https://me:tok_1@host.example/acme/web";
        let said = "could not read https://me:tok_1@host.example/acme/web: tok_1 is no token";
        assert_eq!(
            without_secret(said, source),
            "could not read https://host.example/acme/web: … is no token"
        );
        assert_eq!(
            without_secret("no such host", "git@host.example:acme/web"),
            "no such host"
        );
    }
}
