//! The `projects` operations: a watch on the projects of this computer, and the clones that become projects.

use std::collections::BTreeMap;
use std::time::Duration;

use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::projects::{
    CloneCloudProjectArgs, CloneProjectAnswer, CloneProjectArgs, ProjectClone, ProjectsChanged,
};
use nexus_protocol::rows::Project;
use nexus_workbench::Workbench;
use nexus_workbench::session_feed::Moved;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::Instant;

use super::calls::{Answer, Client, args, failed, ok, read};
use super::watch::{Over, Pushes};
use super::workspace::refused;

pub(super) const COMMANDS: &[&str] = &[ops::CloneProject::INFO.name, ops::CloneCloudProject::INFO.name];

/// How far a clone is goes at most this often.
const EVERY: Duration = Duration::from_secs(1);
/// While sessions work, the projects are read this often: an agent can make a repository or add a remote.
const WITH_SESSIONS: Duration = Duration::from_secs(10);

/// What an app knows, each by its id.
#[derive(Default)]
struct Told {
    projects: BTreeMap<String, Project>,
    clones: BTreeMap<String, ProjectClone>,
}

/// The values that `before` does not have, or has otherwise.
fn changed<T: Clone + PartialEq>(before: &BTreeMap<String, T>, now: &BTreeMap<String, T>) -> Vec<T> {
    let new = now.iter().filter(|(id, value)| before.get(*id) != Some(value));
    new.map(|(_, value)| value.clone()).collect()
}

impl Told {
    /// What an app that knows `self` misses, now that `now` is the case.
    fn misses(&self, now: &Told) -> ProjectsChanged {
        let gone = self.projects.keys().filter(|id| !now.projects.contains_key(*id));
        ProjectsChanged {
            reset: false,
            more: false,
            projects: changed(&self.projects, &now.projects),
            removed: gone.cloned().collect(),
            clones: changed(&self.clones, &now.clones),
        }
    }
}

async fn now(client: &Client) -> Answer<Told> {
    client.reachable()?;
    let api = client.server.api.clone();
    let projects = client.listed_projects();
    read(client.workbench(), move |workbench| {
        let projects = projects(workbench)?.into_iter();
        Ok(Told {
            projects: projects.map(|project| (project.id.clone(), project)).collect(),
            clones: api
                .project_clones()
                .into_iter()
                .map(|clone| (clone.id.clone(), clone))
                .collect(),
        })
    })
    .await
}

pub(super) async fn watch(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let Call { id, args: given, .. } = call;
    let opened = async {
        let Empty {} = args::<ops::WatchProjects>(given)?;
        now(client).await
    };
    let mut told = match opened.await {
        Ok(told) => told,
        Err(error) => return pushes.answer(id, Err(error)).await,
    };
    let answer = ok::<ops::WatchProjects>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(id, answer).await?;
    let all = ProjectsChanged {
        reset: true,
        ..Told::default().misses(&told)
    };
    pushes.send("projectsChanged", &all).await?;
    let mut read_at = Instant::now();
    loop {
        changes(&mut moves, read_at).await?;
        client.running.answered_on_projects().await;
        let now = match now(client).await {
            Ok(now) => now,
            Err(error) => return Err(pushes.end(error).await),
        };
        read_at = Instant::now();
        let misses = told.misses(&now);
        told = now;
        if misses != ProjectsChanged::default() {
            pushes.send("projectsChanged", &misses).await?;
        }
    }
}

/// Waits until something changed that the projects can show, and the last read, at `read_at`, is long enough ago for it.
async fn changes(moves: &mut broadcast::Receiver<Moved>, read_at: Instant) -> Result<(), Over> {
    let mut due: Option<Instant> = None;
    loop {
        let moved = tokio::select! {
            biased;
            moved = moves.recv() => moved,
            () = tokio::time::sleep_until(due.unwrap_or(read_at)), if due.is_some() => return Ok(()),
        };
        let pace = match moved {
            Ok(Moved::Projects) => Duration::ZERO,
            Ok(Moved::Clone | Moved::Every) | Err(RecvError::Lagged(_)) => EVERY,
            Ok(Moved::Session(_)) => WITH_SESSIONS,
            Ok(Moved::Text(_)) => continue,
            Err(RecvError::Closed) => return Err(Over),
        };
        let at = read_at + pace;
        due = Some(due.map_or(at, |due| due.min(at)));
    }
}

impl Client {
    /// Reads every project of this computer, each with the organization's project it is a copy of.
    pub(super) fn listed_projects(&self) -> impl FnOnce(&Workbench) -> Answer<Vec<Project>> + Send + use<> {
        let scope = self.server.cloud_scope();
        move |workbench| {
            let mut projects = workbench.listed_projects().map_err(failed)?;
            if let Some(scope) = scope {
                workbench.show_cloud_projects(&scope, &mut projects).map_err(failed)?;
            }
            Ok(projects)
        }
    }

    /// `project` with the organization's project it is a copy of.
    pub(super) async fn linked(&self, mut project: Project) -> Answer<Project> {
        let Some(scope) = self.server.cloud_scope() else {
            return Ok(project);
        };
        read(self.workbench(), move |workbench| {
            let shown = workbench.show_cloud_projects(&scope, std::slice::from_mut(&mut project));
            shown.map_err(failed).map(|()| project)
        })
        .await
    }

    pub(super) async fn clone_project(&self, call: Call) -> Answer {
        if call.call == ops::CloneCloudProject::INFO.name {
            let CloneCloudProjectArgs { cloud, into, .. } = args::<ops::CloneCloudProject>(call.args)?;
            let Some(host) = self.server.local.as_ref().filter(|host| host.links_projects()) else {
                let message = "This Nexus host does not offer cloneCloudProject.";
                return Err(ErrorObject::new("unknown_call", message));
            };
            let signed = host
                .signed()
                .ok_or_else(|| ErrorObject::new("engine_signed_out", "Sign in to Nexus first."))?;
            let copy = crate::cloud_projects::copy(signed, &cloud).await?;
            let clone = self.server.api.clone_cloud_project(copy, into).await.map_err(refused)?;
            return ok::<ops::CloneCloudProject>(&CloneProjectAnswer { clone });
        }
        let CloneProjectArgs { source, into, .. } = args::<ops::CloneProject>(call.args)?;
        let clone = self.server.api.clone_project(source, into).await.map_err(refused)?;
        ok::<ops::CloneProject>(&CloneProjectAnswer { clone })
    }
}
