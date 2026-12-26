//! The organization's projects in the app's own service ([`crate::local`]), for an app that keeps no links of its own:
//! which folder is the person's own copy of a project (docs/protocol, `cloudProjects`), and what Nexus keeps for the
//! agents that work there.
//!
//! The links are in the store that every Nexus app on the computer uses (`nexus_workbench::project_links`). Gateway
//! says who the person is and which projects they are in, with the person's own sign-in. It gives no route that answers
//! a secret's value to a person's computer, so a session here gets none.

#![allow(
    clippy::result_large_err,
    reason = "a refusal is the protocol's error object, and one call makes one"
)]

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use nexus_client::Client;
use nexus_client::account::TENANT;
use nexus_client::error::Error;
use nexus_protocol::error::ErrorObject;
use nexus_workbench::project_links::{CloudChange, CloudInstructions};
use nexus_workbench::workspace::CloudCopy;
use serde_json::Value;

/// How long a start waits for the project's instructions, and an answer for its secrets' names.
const ASK_LIMIT: Duration = Duration::from_secs(5);

/// The sign-in that one call or start uses.
pub(crate) struct Signed {
    pub client: Client,
    /// The sessions' scope of its organization.
    pub scope: String,
    /// Whose it is, never its token.
    pub identity: Option<String>,
}

fn refused(message: impl Into<String>) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param("cloud")
}

/// What a Gateway refusal means to the person who named project `cloud`.
fn not_answered(error: Error) -> ErrorObject {
    match error {
        Error::Core(core) if core.status == 404 => refused("You are in no such project of your organization."),
        error if error.is_unreachable() => ErrorObject::new("server_error", "Nexus can't be reached. Try again."),
        Error::Core(core) => refused(core.message),
        other => ErrorObject::new("server_error", other.to_string()),
    }
}

/// The person as every link names them: the account's user id, else their email.
fn person(account: &Value) -> Option<String> {
    let field = |name: &str| account["user"][name].as_str().map(str::trim);
    let named = [field("id"), field("email")].into_iter().flatten();
    named.filter(|text| !text.is_empty()).map(String::from).next()
}

/// `updateProject`'s `cloud` as the store takes it. A project is linked only when Gateway says the person is in it.
/// Blank: the folder leaves its project, also with no connection.
pub(crate) async fn change(signed: Signed, cloud: &str) -> Result<CloudChange, ErrorObject> {
    if cloud.trim().is_empty() {
        return Ok(CloudChange::Unlink { scope: signed.scope });
    }
    allowed(signed, cloud.trim()).await.map(|(link, _)| link)
}

/// Project `cloud` as `cloneCloudProject` clones it: its name and repositories now.
pub(crate) async fn copy(signed: Signed, cloud: &str) -> Result<CloudCopy, ErrorObject> {
    let cloud = cloud.trim();
    if cloud.is_empty() {
        return Err(refused("Name the project."));
    }
    let scope = signed.scope.clone();
    let (link, project) = allowed(signed, cloud).await?;
    let repositories = project["repos"].as_array().into_iter().flatten();
    Ok(CloudCopy {
        cloud: cloud.to_owned(),
        name: project["name"].as_str().unwrap_or_default().to_owned(),
        repositories: repositories
            .filter_map(|repository| repository["fullName"].as_str().map(String::from))
            .collect(),
        scope,
        link,
    })
}

/// The link to project `cloud`, and the project as Gateway says it.
async fn allowed(signed: Signed, cloud: &str) -> Result<(CloudChange, Value), ErrorObject> {
    let Signed { client, scope, .. } = signed;
    let path = nexus_client::projects::one(cloud);
    let (account, project) = futures::future::join(client.get(TENANT), client.get(&path)).await;
    let project = project.map_err(not_answered)?;
    if !project["archivedAt"].is_null() {
        return Err(refused("This project is archived."));
    }
    let person = person(&account.map_err(not_answered)?);
    let person = person.ok_or_else(|| refused("This sign-in names no person, so it can link no project."))?;
    let link = CloudChange::Link {
        scope,
        person,
        project: cloud.to_owned(),
    };
    Ok((link, project))
}

/// The names of project `cloud`'s own secrets, which every member may read. No route gives a person a value. None:
/// Gateway did not say.
pub(crate) async fn secret_names(signed: Signed, cloud: &str) -> Option<Vec<String>> {
    let path = nexus_client::projects::secrets(cloud);
    let answer = tokio::time::timeout(ASK_LIMIT, signed.client.get(&path))
        .await
        .ok()?
        .ok()?;
    let secrets = answer["data"].as_array()?.iter();
    Some(
        secrets
            .filter_map(|secret| secret["name"].as_str().map(String::from))
            .collect(),
    )
}

/// Whose instructions a text is: the sign-in, the scope and the project.
type Asked = (Option<String>, String, String);

/// The last instructions of each project, for a start with no connection. Another sign-in never gets them.
#[derive(Default)]
pub(crate) struct Instructions(Mutex<HashMap<Asked, String>>);

impl Instructions {
    /// What Nexus keeps for project `project`, asked now.
    pub async fn of(&self, signed: Signed, project: &str) -> CloudInstructions {
        let path = nexus_client::projects::instructions(project);
        let key = (signed.identity, signed.scope, project.to_owned());
        let answer = tokio::time::timeout(ASK_LIMIT, signed.client.get(&path)).await;
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match answer {
            Ok(Ok(answer)) => {
                let text = answer["text"].as_str().unwrap_or_default().to_owned();
                kept.insert(key, text.clone());
                CloudInstructions {
                    text: Some(text),
                    notice: None,
                }
            }
            Ok(Err(error)) if !error.is_unreachable() => {
                kept.remove(&key);
                CloudInstructions {
                    text: None,
                    // A Gateway that keeps no instructions has nothing to say.
                    notice: (!error.is_not_offered()).then(|| {
                        "Nexus did not give this project's instructions, so this session starts without them. \
                         You may no longer be in the project."
                            .into()
                    }),
                }
            }
            Ok(Err(_)) | Err(_) => {
                let text = kept.get(&key).cloned();
                let how = match text {
                    Some(_) => "uses the project's instructions as Nexus last gave them",
                    None => "starts without the project's instructions",
                };
                CloudInstructions {
                    text,
                    notice: Some(format!("Nexus could not be reached, so this session {how}.")),
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "cloud_projects_tests.rs"]
mod tests;
