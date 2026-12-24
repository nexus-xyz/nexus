//! The list of projects as it changes, and the clones that become projects.

use std::collections::BTreeMap;

use nexus_protocol::args::ListProjectsArgs;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::projects::{CloneProjectArgs, CloneState, ProjectClone};
use nexus_protocol::rows::Project;
use serde_json::{Value, json};

use crate::calls::{Answer, Effect, parse};
use crate::{FakeServer, Follows, Watch};

/// What a watch on the projects sent last, each by its id.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Told {
    projects: BTreeMap<String, Project>,
    clones: BTreeMap<String, ProjectClone>,
}

/// The values that are new or not as they were.
fn changed<T: Clone + PartialEq>(before: &BTreeMap<String, T>, now: &BTreeMap<String, T>) -> Vec<T> {
    let new = now.iter().filter(|(id, value)| before.get(*id) != Some(value));
    new.map(|(_, value)| value.clone()).collect()
}

/// GitHub's `owner/name`, the only source that the fake can clone.
fn github(source: &str) -> Option<&str> {
    let (owner, name) = source.split_once('/')?;
    let plain = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (plain(owner) && plain(name)).then_some(name)
}

impl FakeServer {
    /// Every project, with what the person set of it.
    fn all_projects(&self) -> impl Iterator<Item = Project> + '_ {
        self.projects.iter().map(|project| {
            let kept = self.kept_projects.get(&project.id);
            Project {
                pinned: kept.map_or(project.pinned, |kept| kept.pinned),
                archived: kept.map_or(project.archived, |kept| kept.archived),
                ..project.clone()
            }
        })
    }

    pub(crate) fn project(&self, id: &str) -> Option<Project> {
        self.all_projects().find(|project| project.id == id)
    }

    pub(crate) fn list_projects(&self, args: &Value) -> Answer {
        let args: ListProjectsArgs = parse(args)?;
        let of = |project: &Project| args.org.is_none() || project.org == args.org;
        let listed = self
            .all_projects()
            .filter(|project| of(project) && project.archived == args.archived);
        Ok(json!({"projects": listed.collect::<Vec<_>>()}))
    }

    /// `cloneProject` answers when the clone starts. The clone ends after the answer.
    pub(crate) fn clone_project(&mut self, args: &Value, after: &mut Vec<Effect>) -> Answer {
        let args: CloneProjectArgs = parse(args)?;
        if github(&args.source).is_none() {
            let error = ErrorObject::new("invalid_request", format!("{} is no repository.", args.source));
            return Err(error.with_param("source"));
        }
        let clone = ProjectClone {
            id: format!("cl_{}", self.clones.len() + 1),
            source: args.source,
            state: CloneState::Running,
            stage: Some("Connecting".into()),
            percent: None,
            project: None,
            error: None,
        };
        self.clones.insert(clone.id.clone(), clone.clone());
        after.push(Effect::CloneEnds(clone.id.clone()));
        Ok(json!({ "clone": clone }))
    }

    /// A clone of a repository that is a project already fails: its folder is there.
    pub(crate) fn clone_ends(&mut self, id: &str) {
        self.send_projects();
        let Some(mut clone) = self.clones.get(id).cloned() else {
            return;
        };
        let name = github(&clone.source).unwrap_or_default().to_owned();
        let project = format!("pr_{name}");
        clone.stage = None;
        if self.projects.iter().any(|known| known.id == project) {
            clone.state = CloneState::Failed;
            clone.error = Some(ErrorObject::new(
                "clone_failed",
                format!("There is a folder {name} already."),
            ));
        } else {
            self.projects.push(Project {
                id: project.clone(),
                name,
                git: Some(true),
                repositories: vec![format!("github.com/{}", clone.source.to_ascii_lowercase())],
                ..Project::default()
            });
            clone.state = CloneState::Done;
            clone.project = Some(project);
        }
        self.clones.insert(id.to_owned(), clone);
    }

    fn told(&self) -> Told {
        Told {
            projects: self
                .all_projects()
                .map(|project| (project.id.clone(), project))
                .collect(),
            // Only a Nexus app of the owner hears of a clone.
            clones: if self.guest || self.third_party {
                BTreeMap::new()
            } else {
                self.clones.clone()
            },
        }
    }

    /// The first push of a watch on the projects: all of them.
    pub(crate) fn start_projects(&mut self, sub: u32) {
        let watch = Watch {
            session: String::new(),
            follows: Follows::Projects(Told::default()),
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.tell_projects(sub, true);
    }

    /// Sends each watch on the projects what changed since its last push.
    pub(crate) fn send_projects(&mut self) {
        let subs: Vec<u32> = self.watches.keys().copied().collect();
        for sub in subs {
            self.tell_projects(sub, false);
        }
    }

    fn tell_projects(&mut self, sub: u32, reset: bool) {
        let now = self.told();
        let Some(Follows::Projects(before)) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows) else {
            return;
        };
        let before = std::mem::replace(before, now.clone());
        if !reset && before == now {
            return;
        }
        let gone = before.projects.keys().filter(|id| !now.projects.contains_key(*id));
        let removed: Vec<&String> = gone.collect();
        let mut payload = json!({
            "reset": reset, "more": false, "projects": changed(&before.projects, &now.projects), "removed": removed,
        });
        let clones = changed(&before.clones, &now.clones);
        if !clones.is_empty() {
            payload["clones"] = json!(clones);
        }
        self.send_to(sub, "projectsChanged", payload, None);
    }
}
