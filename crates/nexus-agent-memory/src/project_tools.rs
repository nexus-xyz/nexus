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
use std::sync::Arc;

use serde_json::{Value, json};

use crate::project::{Access, Draft, NOT_SYNCED, NoteView, OpState, ProjectCache, Seen, SyncState, title_for};
use crate::tools::{self, NO_TEXT, NOT_FOUND, Session, optional_string};

/// The project cache a session reads and queues to: an absolute path the person's app chose.
pub const PROJECT_CACHE_ENV: &str = "NEXUS_MEMORY_PROJECT_CACHE";
/// The project's name, for the answers.
pub const PROJECT_NAME_ENV: &str = "NEXUS_MEMORY_PROJECT_NAME";
/// The cache file's instance ([`ProjectCache::instance`]) when the app started the session. Without it, the session
/// binds to the first one it opens.
pub const PROJECT_INSTANCE_ENV: &str = "NEXUS_MEMORY_PROJECT_INSTANCE";

const NO_PROJECT: &str = "This session has no project memory. Save the note without a scope.";
const UNAVAILABLE: &str = "Project memory isn't available in this session now. The person may have signed out, or lost access to the project.";
const BAD_VERSION: &str = "That version is not one recall gave. Recall the note again.";

/// A session's synced project.
#[derive(Clone, Debug)]
pub struct ProjectMemory {
    pub cache: PathBuf,
    pub name: String,
    /// The cache file this session belongs to. A file made at the same path after a sign-out and a new sign-in is
    /// another cache, and this session never reaches it.
    bound: Arc<str>,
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
        // Bound at launch: the instance the app named, else the one there now. With neither, no cache made later is
        // this session's.
        let bound = env(PROJECT_INSTANCE_ENV)
            .filter(|instance| !instance.is_empty())
            .or_else(|| {
                ProjectCache::open_existing(&cache)
                    .ok()
                    .flatten()
                    .and_then(|cache| cache.instance().ok().flatten())
            })
            .unwrap_or_default();
        Some(Self {
            cache,
            name,
            bound: Arc::from(bound),
        })
    }

    /// The cache as it is now. None when the app removed it, never made it, or made another one since.
    fn open(&self) -> Option<ProjectCache> {
        let cache = ProjectCache::open_existing(&self.cache).ok().flatten()?;
        let instance = cache.instance().ok().flatten()?;
        (*self.bound == *instance).then_some(cache)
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
            io::ErrorKind::WouldBlock => NOT_SYNCED.into(),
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
                let seen = match optional_string(args, "version").map(|version| version.map(parse_version)) {
                    Ok(Some(None)) => return Some(Err(BAD_VERSION.into())),
                    Ok(seen) => seen.flatten(),
                    Err(error) => return Some(Err(error)),
                };
                // A version names a project note: such a call never reaches the local notes, even when the note
                // is gone. Without one, the call is the project's only when the project has the note.
                let mut cache = match (cache, &seen) {
                    (Some(cache), Some(_)) => cache,
                    (None, Some(_)) => return Some(Err(UNAVAILABLE.into())),
                    (cache, None) => {
                        let cache = cache?;
                        cache.note(id).ok().flatten()?;
                        cache
                    }
                };
                Some(if name == "edit" {
                    edit(project, &mut cache, id, seen.as_ref(), args)
                } else {
                    forget(project, &mut cache, id, seen.as_ref())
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
                    "state": state(view.state),
                    "version": version(&view.seen)
                }),
            );
        }
        Ok(answer)
    }
}

/// Edit a project note. With the `version` an earlier recall gave, the edit is based on what that recall showed: if
/// the note changed since, the edit waits for the person's review instead of overwriting the change.
fn edit(
    project: &ProjectMemory,
    cache: &mut ProjectCache,
    id: &str,
    seen: Option<&Seen>,
    args: &Value,
) -> Result<Value, String> {
    let text = args["text"].as_str().ok_or(NO_TEXT)?;
    let view = cache.note(id).map_err(|error| error.to_string())?;
    // A note deleted since the recall keeps the agent's text for review, under a title made from it.
    let draft = match view {
        Some(view) => Draft {
            title: view.note.title,
            body: text.into(),
            tags: view.note.tags,
            import_source: None,
        },
        None if seen.is_some() => Draft {
            title: title_for(None, None, text),
            body: text.into(),
            ..Draft::default()
        },
        None => return Err(NOT_FOUND.into()),
    };
    let op = match seen {
        Some(seen) => cache.edit_seen(id, seen, draft),
        None => cache.edit(id, draft),
    }
    .map_err(|error| project.refusal(error))?;
    let review = match op.state {
        OpState::Pending => {
            return Ok(json!({"id": id, "edited": true, "scope": "project", "saved": project.saved()}));
        }
        OpState::Conflict { deleted: true, .. } => {
            "The note was deleted elsewhere since you read it. Your text is kept for the person's review."
        }
        _ => {
            "The note changed since you read it, so your edit waits for the person's review. Recall it again before editing."
        }
    };
    Ok(json!({"id": id, "edited": false, "scope": "project", "review": review}))
}

fn forget(project: &ProjectMemory, cache: &mut ProjectCache, id: &str, seen: Option<&Seen>) -> Result<Value, String> {
    let deleted = match seen {
        Some(seen) => cache.delete_seen(id, seen),
        None => cache.delete(id),
    };
    match deleted {
        Ok(_) => Ok(json!({"id": id, "deleted": true, "scope": "project"})),
        Err(error) if seen.is_some() && error.kind() == io::ErrorKind::NotFound => Ok(json!({
            "id": id,
            "deleted": false,
            "scope": "project",
            "gone": "The note is already gone."
        })),
        Err(error) => Err(project.refusal(error)),
    }
}

fn full(view: &NoteView) -> Value {
    json!({
        "id": view.note.id,
        "scope": "project",
        "name": view.note.title,
        "text": view.note.body,
        "tags": view.note.tags,
        "updatedAt": view.note.updated_at,
        "state": state(view.state),
        "version": version(&view.seen)
    })
}

/// The token an edit passes back to be based on what a recall showed: generation, revision and queued draft.
fn version(seen: &Seen) -> String {
    format!(
        "{}.{}.{}",
        seen.memory_generation
            .map(|generation| generation.to_string())
            .unwrap_or_default(),
        seen.revision,
        seen.based_on_op.as_deref().unwrap_or_default()
    )
}

fn parse_version(version: &str) -> Option<Seen> {
    let mut parts = version.splitn(3, '.');
    let memory_generation = Some(parts.next()?.parse().ok()?);
    let revision = parts.next()?.parse().ok()?;
    let op = parts.next()?;
    Some(Seen {
        revision,
        memory_generation,
        based_on_op: (!op.is_empty()).then(|| op.to_owned()),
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
