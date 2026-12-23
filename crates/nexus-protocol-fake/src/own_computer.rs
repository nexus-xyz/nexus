//! What a Nexus app does with the engine of its computer: it signs it in, and adds folders as projects.

use nexus_protocol::args::{AddProjectArgs, ListProjectsArgs, SignInEngineArgs};
use nexus_protocol::error::ErrorObject;
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

/// The one folder of the fake's computer. A scenario names it, and the fake needs no value for it.
const FOLDER: &str = "$var:folder";

fn project() -> Value {
    json!({"id": "pr_folder", "name": "folder", "org": null})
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
        let projects: Vec<Value> = (self.folder_added && args.org.is_none())
            .then(project)
            .into_iter()
            .collect();
        Ok(json!({"projects": projects}))
    }

    pub(crate) fn add_project(&mut self, args: &Value) -> Answer {
        let args: AddProjectArgs = parse(args)?;
        if args.folder != FOLDER {
            let error = ErrorObject::new("invalid_request", format!("{} is not a folder.", args.folder));
            return Err(error.with_param("folder"));
        }
        self.folder_added = true;
        Ok(json!({"project": project()}))
    }
}
