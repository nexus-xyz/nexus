//! What a Nexus app does with the engine of its computer: it signs it in, and adds folders as projects.

use nexus_protocol::args::{AddProjectArgs, ListProjectsArgs, SignInEngineArgs};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::folders::ListFoldersArgs;
use nexus_protocol::rows::Project;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

/// The one folder of the fake's computer. A scenario names it, and the fake needs no value for it.
const FOLDER: &str = "$var:folder";

fn project() -> Project {
    Project {
        id: "pr_folder".into(),
        name: "folder".into(),
        org: None,
    }
}

pub(crate) fn sign_in(args: &Value) -> Answer {
    let args: SignInEngineArgs = parse(args)?;
    for (param, value) in [("gateway", &args.gateway), ("org", &args.org)] {
        if value.is_empty() {
            return Err(ErrorObject::new("invalid_request", format!("{param} is empty.")).with_param(param));
        }
    }
    Ok(json!({}))
}

impl FakeServer {
    pub(crate) fn list_projects(&self, args: &Value) -> Answer {
        let args: ListProjectsArgs = parse(args)?;
        let of = |project: &&Project| args.org.is_none() || project.org == args.org;
        let archived = |project: &Project| self.kept_projects.get(&project.id).is_some_and(|kept| kept.archived);
        let listed = self.projects.iter().filter(of).filter(|project| !archived(project));
        let projects: Vec<&Project> = listed.collect();
        Ok(json!({"projects": projects}))
    }

    /// The computer's one folder is in the person's home folder, and has no folder in it.
    pub(crate) fn list_folders(&self, args: &Value) -> Answer {
        let args: ListFoldersArgs = parse(args)?;
        let new = project();
        let added = self.projects.iter().any(|known| known.id == new.id);
        let mark = |mut folder: Value| {
            if added {
                folder["project"] = new.id.as_str().into();
            }
            folder
        };
        match args.path.as_str() {
            FOLDER => Ok(mark(json!({"path": FOLDER, "folders": []}))),
            "" | "~" => Ok(json!({"path": "/home/person", "folders": [mark(json!({"name": new.name}))]})),
            path => Err(ErrorObject::new("invalid_request", format!("No folder at {path}.")).with_param("path")),
        }
    }

    pub(crate) fn add_project(&mut self, args: &Value) -> Answer {
        let args: AddProjectArgs = parse(args)?;
        if args.folder != FOLDER {
            let error = ErrorObject::new("invalid_request", format!("{} is not a folder.", args.folder));
            return Err(error.with_param("folder"));
        }
        let new = project();
        // An archived project comes back, and a renamed one keeps its name.
        if let Some(kept) = self.kept_projects.get_mut(&new.id) {
            kept.archived = false;
        }
        if let Some(known) = self.projects.iter().find(|known| known.id == new.id) {
            return Ok(json!({ "project": known }));
        }
        self.projects.push(new.clone());
        Ok(json!({ "project": new }))
    }
}
