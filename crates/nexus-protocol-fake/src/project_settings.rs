//! The `projectSettings` operations: a project's name, its place in the list and its setup script.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::project_settings::{GetProjectSettingsArgs, RemoveProjectArgs, UpdateProjectArgs};
use nexus_protocol::shared_memory::ProjectMemory;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

/// The one project of the organization that the fake's person is in.
pub(crate) const CLOUD_PROJECT: &str = "prj_website";

/// What a person set of a project besides its name.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    pub(crate) pinned: bool,
    pub(crate) archived: bool,
    setup: Option<String>,
    /// `None`: shared.
    memory: Option<ProjectMemory>,
}

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

fn unknown() -> ErrorObject {
    refused("project", "There is no such project.")
}

impl FakeServer {
    fn settings_of(&self, id: &str) -> Answer {
        let project = self.project(id).ok_or_else(unknown)?;
        let none = Kept::default();
        let kept = self.kept_projects.get(id).unwrap_or(&none);
        let mut settings = json!({"project": project, "pinned": project.pinned, "archived": project.archived});
        settings["sharedMemory"] = json!(kept.memory.as_ref().unwrap_or(&ProjectMemory::Shared));
        if let Some(setup) = &kept.setup {
            settings["setup"] = setup.as_str().into();
        }
        if project.cloud.is_some() {
            settings["missingSecrets"] = json!(["DATABASE_URL"]);
        }
        Ok(settings)
    }

    pub(crate) fn project_settings(&self, args: &Value) -> Answer {
        let args: GetProjectSettingsArgs = parse(args)?;
        self.settings_of(&args.project)
    }

    pub(crate) fn update_project(&mut self, args: &Value) -> Answer {
        let args: UpdateProjectArgs = parse(args)?;
        let before = self.project(&args.project).ok_or_else(unknown)?;
        let project = self.projects.iter_mut().find(|known| known.id == args.project);
        let project = project.ok_or_else(unknown)?;
        let name = args.name.map(|name| name.trim().to_owned());
        if name.as_ref().is_some_and(String::is_empty) {
            return Err(refused("name", "A project needs a name."));
        }
        if let Some(ProjectMemory::Other(_)) = args.shared_memory {
            return Err(refused("sharedMemory", "There is no such choice."));
        }
        let cloud = args.cloud.map(|cloud| cloud.trim().to_owned());
        if cloud
            .as_ref()
            .is_some_and(|cloud| !cloud.is_empty() && cloud != CLOUD_PROJECT)
        {
            return Err(refused("cloud", "You are in no such project of your organization."));
        }
        if let Some(cloud) = cloud {
            project.cloud = Some(cloud).filter(|cloud| !cloud.is_empty());
        }
        project.name = name.unwrap_or_else(|| project.name.clone());
        let kept = self.kept_projects.entry(args.project.clone()).or_default();
        kept.pinned = args.pinned.unwrap_or(before.pinned);
        kept.archived = args.archived.unwrap_or(before.archived);
        if let Some(setup) = args.setup {
            kept.setup = Some(setup.trim().to_owned()).filter(|setup| !setup.is_empty());
        }
        kept.memory = args.shared_memory.or(kept.memory.take());
        self.settings_of(&args.project)
    }

    pub(crate) fn remove_project(&mut self, args: &Value) -> Answer {
        let args: RemoveProjectArgs = parse(args)?;
        self.settings_of(&args.project)?;
        self.projects.retain(|known| known.id != args.project);
        self.kept_projects.remove(&args.project);
        self.project_commands.remove(&args.project);
        self.schedules.retain(|kept| kept.schedule.project != args.project);
        Ok(json!({}))
    }
}
