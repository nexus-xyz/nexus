//! The memory tools on a synced project's notes ([`crate::project`]), next to the person's local notes.
//!
//! The person's app gives a session the project's cache only when the project turned project memory on and is linked
//! to this folder by hand ([`PROJECT_CACHE_ENV`]). Then `remember` saves to the project by default when the person may
//! write there, and every answer names where a note went. `recall` lists both kinds of notes. `edit` and `forget` act
//! where the note lives. Local notes stay as they were: nothing copies them to the project.
//!
//! Each call opens the cache again and reads access in its own transaction, so a session follows a lost access, a
//! sign-out or a removed project at its next call.

use std::io;
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::project::{Access, Draft, NoteView, ProjectCache, SyncState, title_for};
use crate::tools::{self, NO_TEXT, NOT_FOUND, Session, optional_string};

/// The project cache a session reads and queues to: an absolute path the person's app chose.
pub const PROJECT_CACHE_ENV: &str = "NEXUS_MEMORY_PROJECT_CACHE";
/// The project's name, for the answers.
pub const PROJECT_NAME_ENV: &str = "NEXUS_MEMORY_PROJECT_NAME";

const NO_PROJECT: &str = "This session has no project memory. Save the note without a scope.";
const UNAVAILABLE: &str = "Project memory isn't available in this session now. The person may have signed out, or lost access to the project.";

/// A session's synced project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectMemory {
    pub cache: PathBuf,
    pub name: String,
}

impl ProjectMemory {
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let cache = PathBuf::from(env(PROJECT_CACHE_ENV)?);
        if !cache.is_absolute() {
            return None;
        }
        let name = env(PROJECT_NAME_ENV)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "this project".into());
        Some(Self { cache, name })
    }

    /// The cache as it is now. None when the app removed it, or never made it.
    fn open(&self) -> Option<ProjectCache> {
        ProjectCache::open_existing(&self.cache).ok().flatten()
    }

    fn saved(&self) -> String {
        format!(
            "Saved to the project memory of {}, for everyone in the project. It reaches Nexus when this computer syncs.",
            self.name
        )
    }

    fn refusal(&self, error: io::Error) -> String {
        match error.kind() {
            io::ErrorKind::PermissionDenied => format!(
                "You can't change the project memory of {}: the person can read it but not write to it, or has no access now.",
                self.name
            ),
            io::ErrorKind::NotFound => NOT_FOUND.into(),
            _ => format!("Project memory failed: {error}"),
        }
    }
}

impl Session {
    /// Answer a call that is for the project's notes. None: it is for the local notes.
    pub(crate) fn call_project(&self, name: &str, args: &Value) -> Option<Result<Value, String>> {
        let scope = match optional_string(args, "scope") {
            Ok(scope) => scope,
            Err(error) => return Some(Err(error)),
        };
        let Some(project) = &self.project else {
            return (name == "remember" && scope == Some("project")).then(|| Err(NO_PROJECT.into()));
        };
        let cache = project.open();
        match name {
            "remember" => {
                let writable = cache.as_ref().and_then(|cache| cache.access().ok()) == Some(Access::Write);
                match scope {
                    Some("project") => Some(self.remember_in_project(project, cache, args)),
                    None if writable => Some(self.remember_in_project(project, cache, args)),
                    _ => None,
                }
            }
            "recall" => Some(self.recall_with_project(cache, args)),
            "edit" | "forget" => {
                let id = args["id"].as_str()?;
                let mut cache = cache?;
                cache.note(id).ok().flatten()?;
                Some(if name == "edit" {
                    edit(project, &mut cache, id, args)
                } else {
                    cache
                        .delete(id)
                        .map(|_| json!({"id": id, "deleted": true, "scope": "project"}))
                        .map_err(|error| project.refusal(error))
                })
            }
            _ => None,
        }
    }

    fn remember_in_project(
        &self,
        project: &ProjectMemory,
        cache: Option<ProjectCache>,
        args: &Value,
    ) -> Result<Value, String> {
        let text = args["text"].as_str().ok_or(NO_TEXT)?;
        let mut cache = cache.ok_or(UNAVAILABLE)?;
        let draft = Draft {
            title: title_for(
                optional_string(args, "name")?,
                optional_string(args, "description")?,
                text,
            ),
            body: text.into(),
            ..Draft::default()
        };
        let op = cache.create(draft).map_err(|error| project.refusal(error))?;
        Ok(json!({"id": op.note_id, "scope": "project", "saved": project.saved()}))
    }

    /// The local notes the session may read, then the project's.
    fn recall_with_project(&self, cache: Option<ProjectCache>, args: &Value) -> Result<Value, String> {
        let notes = match cache {
            Some(cache) => cache.notes().map_err(|error| error.to_string())?,
            None => Vec::new(),
        };
        let id = optional_string(args, "id")?;
        let query = optional_string(args, "query")?;
        if let Some(id) = id
            && let Some(view) = notes.iter().find(|view| view.note.id == id)
        {
            return Ok(full(view));
        }
        let local = self.recall_local(args);
        if id.is_some() || notes.is_empty() {
            return local;
        }
        let local = local.unwrap_or_else(|_| empty(query.is_some()));
        if let Some(query) = query {
            let query = query.to_lowercase();
            let found: Vec<&NoteView> = notes.iter().filter(|view| matches(view, &query)).collect();
            let mut answer = local;
            let shown = answer["notes"].as_array().map_or(0, Vec::len);
            let room = tools::RECALL_FULL_LIMIT.saturating_sub(shown);
            for view in found.iter().take(room) {
                push(&mut answer["notes"], full(view));
            }
            for view in found.iter().skip(room).take(tools::RECALL_MORE_LIMIT) {
                push(
                    &mut answer["more"],
                    json!({"id": view.note.id, "name": view.note.title}),
                );
            }
            let total = answer["total"].as_u64().unwrap_or(0) + found.len() as u64;
            answer["total"] = total.into();
            return Ok(answer);
        }
        let mut answer = local;
        for view in &notes {
            push(
                &mut answer,
                json!({
                    "id": view.note.id,
                    "scope": "project",
                    "preview": crate::preview(&view.note.body),
                    "name": view.note.title,
                    "state": state(view.state)
                }),
            );
        }
        Ok(answer)
    }
}

fn edit(project: &ProjectMemory, cache: &mut ProjectCache, id: &str, args: &Value) -> Result<Value, String> {
    let text = args["text"].as_str().ok_or(NO_TEXT)?;
    let view = cache.note(id).map_err(|error| error.to_string())?.ok_or(NOT_FOUND)?;
    let draft = Draft {
        title: view.note.title,
        body: text.into(),
        tags: view.note.tags,
        import_source: None,
    };
    cache.edit(id, draft).map_err(|error| project.refusal(error))?;
    Ok(json!({"id": id, "edited": true, "scope": "project", "saved": project.saved()}))
}

fn full(view: &NoteView) -> Value {
    json!({
        "id": view.note.id,
        "scope": "project",
        "name": view.note.title,
        "text": view.note.body,
        "tags": view.note.tags,
        "updatedAt": view.note.updated_at,
        "state": state(view.state)
    })
}

fn state(state: SyncState) -> &'static str {
    match state {
        SyncState::Synced => "synced",
        SyncState::Pending => "pending",
        SyncState::Review => "review",
    }
}

fn empty(query: bool) -> Value {
    if query {
        json!({"notes": [], "more": [], "total": 0})
    } else {
        json!([])
    }
}

fn push(list: &mut Value, item: Value) {
    if let Some(list) = list.as_array_mut() {
        list.push(item);
    }
}

fn matches(view: &NoteView, query: &str) -> bool {
    let title = view.note.title.to_lowercase();
    let body = view.note.body.to_lowercase();
    query
        .split_whitespace()
        .all(|word| title.contains(word) || body.contains(word) || view.note.tags.iter().any(|tag| tag.contains(word)))
}

#[cfg(test)]
#[path = "project_tools_tests.rs"]
mod tests;
