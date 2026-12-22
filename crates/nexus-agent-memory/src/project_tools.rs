//! The memory tools on a synced project's notes ([`crate::project`]), next to the person's local notes.
//!
//! The person's app gives a session the project's cache only when the project turned project memory on and is linked
//! to this folder by hand ([`PROJECT_CACHE_ENV`]). Then `remember` saves to the project by default when the person may
//! write there, and every answer names where a note went. `recall` lists both kinds of notes. `edit` and `forget` act
//! where the note lives. Local notes stay as they were: nothing copies them to the project.
//!
//! Each call opens the cache once, checks its instance, and reads access in the transaction of each operation, so a
//! session follows a lost access, a sign-out or a removed project at its next call.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Value, json};

use crate::project::{
    Access, Draft, NOT_SYNCED, NoteView, OpState, ProjectCache, Seen, SyncState, is_memory_off, title_for,
};
use crate::tools::{self, NO_TEXT, NOT_FOUND, Session, optional_string};

/// The project cache a session reads and queues to: an absolute path the person's app chose.
pub const PROJECT_CACHE_ENV: &str = "NEXUS_MEMORY_PROJECT_CACHE";
/// The project's name, for the answers.
pub const PROJECT_NAME_ENV: &str = "NEXUS_MEMORY_PROJECT_NAME";
/// The cache file's instance ([`ProjectCache::instance`]) when the app started the session. Without it, the session
/// binds to the first one it opens.
pub const PROJECT_INSTANCE_ENV: &str = "NEXUS_MEMORY_PROJECT_INSTANCE";
/// The project's name, when it turned project memory on but its first sync had not finished when the session started.
/// The session has no project notes then, and its answers say so ([`ProjectMemory::not_ready`]).
pub const PROJECT_PENDING_ENV: &str = "NEXUS_MEMORY_PROJECT_PENDING";
/// Set with [`PROJECT_PENDING_ENV`] when the project's memory waits for a sign-out's cleanup, not for a first sync.
pub const PROJECT_PAUSED_ENV: &str = "NEXUS_MEMORY_PROJECT_PAUSED";

/// What each answer says while a sign-out's cleanup is unfinished ([`ProjectCache::sign_out_pending`]).
pub const PAUSED: &str = "Project memory is paused: data from a signed-out account is still being removed from this computer. This session reads and saves local notes only until it is.";

/// What a project notice says the session still does: local notes, or (`local` false: local memory is off too) none.
fn still_does(local: bool) -> &'static str {
    match local {
        true => "this session reads and saves local notes only",
        false => "this session reads and saves no notes",
    }
}

/// The answer when local memory refused the call (`refusal`) and the project's notes are out of reach too (`notice`,
/// made with `local` false): one paragraph each, so the two switches read apart.
pub(crate) fn with_local_off(refusal: &str, notice: &str) -> String {
    format!("{refusal}\n\n{notice}")
}

const NO_PROJECT: &str = "This session has no project memory. Save the note without a scope.";
const UNAVAILABLE: &str = "Project memory isn't available in this session now. The person may have signed out, or lost access to the project.";
const BAD_VERSION: &str = "That version is not one recall gave. Recall the note again.";
const NEEDS_VERSION: &str = "This note is in the project's shared memory. Recall it first and pass its version, so you don't overwrite a newer change.";
const NO_PROJECT_FOR_VERSION: &str =
    "That version names a project note, and this session has no project memory. Nothing changed.";

/// A session's synced project.
#[derive(Clone, Debug)]
pub struct ProjectMemory {
    pub cache: PathBuf,
    pub name: String,
    /// The cache file this session belongs to. A file made at the same path after a sign-out and a new sign-in is
    /// another cache, and this session never reaches it.
    bound: Arc<str>,
    /// The project's memory was not synced yet when the session started: no cache, and answers say so.
    pending: bool,
    /// With `pending`: it waited for a sign-out's cleanup ([`PAUSED`]).
    paused: bool,
}

impl ProjectMemory {
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let Some(cache) = env(PROJECT_CACHE_ENV) else {
            let name = env(PROJECT_PENDING_ENV).filter(|name| !name.trim().is_empty())?;
            return Some(Self {
                cache: PathBuf::new(),
                name,
                bound: Arc::from(""),
                pending: true,
                paused: env(PROJECT_PAUSED_ENV).is_some_and(|paused| !paused.is_empty()),
            });
        };
        let cache = PathBuf::from(cache);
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
                ProjectCache::open_fenced(&cache)
                    .ok()
                    .flatten()
                    .and_then(|cache| cache.instance().ok().flatten())
            })
            .unwrap_or_default();
        Some(Self {
            cache,
            name,
            bound: Arc::from(bound),
            pending: false,
            paused: false,
        })
    }

    /// What a session started before the project's memory first synced says in each answer; and what any session
    /// says while a sign-out's cleanup is unfinished.
    pub(crate) fn not_ready(&self, local: bool) -> Option<String> {
        if self.paused || (!self.pending && ProjectCache::sign_out_pending(&self.cache)) {
            return Some(match local {
                true => PAUSED.to_owned(),
                false => format!(
                    "Project memory is paused: data from a signed-out account is still being removed from this computer. Until it is, {}.",
                    still_does(false)
                ),
            });
        }
        self.pending.then(|| {
            format!(
                "The project memory of {} wasn't ready when this session started, so {}. A new session will have it.",
                self.name,
                still_does(local)
            )
        })
    }

    /// What each answer says while the session can't reach the project's notes: their first sync had not finished
    /// when it started, a sign-out's cleanup is unfinished ([`Self::not_ready`]), or the project turned its memory
    /// off. `cache` is the call's own ([`Self::open`]), so the answer reads the state the call acts on. Calls work
    /// again once it is on.
    /// `local`: whether the session's local notes are on, as the call found them.
    pub(crate) fn notice(&self, cache: Option<&ProjectCache>, local: bool) -> Option<String> {
        self.not_ready(local).or_else(|| self.off(cache?, local))
    }

    fn off(&self, cache: &ProjectCache, local: bool) -> Option<String> {
        cache.memory_off().ok()?.then(|| self.off_text(local))
    }

    /// What an answer says while the project's memory is off; `local` as for [`Self::notice`].
    pub(crate) fn off_text(&self, local: bool) -> String {
        format!(
            "Project memory is off for this project ({}), so {}. Its notes come back when the project turns memory on again.",
            self.name,
            still_does(local)
        )
    }

    /// The cache as it is now, opened once per call. None when the app removed it, never made it, or made another one
    /// since, and while a sign-out's cleanup is unfinished, even one that started while it opened
    /// ([`ProjectCache::open_fenced`]). Its writes pass the same deadline and write admission as the session's local
    /// notes (`store`), inside their transaction.
    pub(crate) fn open(&self, store: &crate::Store) -> Option<ProjectCache> {
        if self.pending {
            return None;
        }
        let cache = ProjectCache::open_fenced(&self.cache).ok().flatten()?;
        let instance = cache.instance().ok().flatten()?;
        (*self.bound == *instance).then(|| cache.guarded(store.write_guard()).until(store.deadline()))
    }

    fn saved(&self) -> String {
        format!(
            "Saved to the project memory of {}, for everyone in the project. It reaches Nexus when this computer syncs.",
            self.name
        )
    }

    fn refusal(&self, error: io::Error, seen: &SeenOff) -> String {
        if is_memory_off(&error) {
            return self.off_text(seen.local);
        }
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

/// What a project operation's own transaction read of memory off: `Some(true)` off, `Some(false)` on, None when no
/// project operation decided the call. The answer's notice follows it, so a toggle between the operation and the
/// answer never makes the two disagree. `local`: whether the call found local notes on, so an off answer never
/// promises local notes the session no longer has.
pub(crate) struct SeenOff {
    off: std::cell::Cell<Option<bool>>,
    pub(crate) local: bool,
}

impl SeenOff {
    pub(crate) fn new(local: bool) -> Self {
        Self {
            off: std::cell::Cell::new(None),
            local,
        }
    }

    pub(crate) fn get(&self) -> Option<bool> {
        self.off.get()
    }

    fn set(&self, off: Option<bool>) {
        self.off.set(off);
    }
}

/// Record what `result`'s transaction read: done means on; refused because off means off; another refusal tells
/// nothing.
fn observe<T>(seen: &SeenOff, result: &io::Result<T>) {
    match result {
        Ok(_) => seen.set(Some(false)),
        Err(error) if is_memory_off(error) => seen.set(Some(true)),
        Err(_) => {}
    }
}

impl Session {
    /// Answer a call that is for the project's notes, on the call's `cache`. None: it is for the local notes.
    pub(crate) fn call_project(
        &self,
        name: &str,
        args: &Value,
        notice: Option<&str>,
        cache: Option<&mut ProjectCache>,
        seen: &SeenOff,
    ) -> Option<Result<Value, String>> {
        let scope = match optional_string(args, "scope") {
            Ok(scope) => scope,
            Err(error) => return Some(Err(error)),
        };
        let mutation = matches!(name, "edit" | "forget");
        let versioned = mutation && args.get("version").is_some_and(|version| !version.is_null());
        let Some(project) = &self.project else {
            // A version names a project note: with no project here, it never reaches a local note of the same ID.
            if versioned {
                return Some(Err(NO_PROJECT_FOR_VERSION.into()));
            }
            return (name == "remember" && scope == Some("project")).then(|| Err(NO_PROJECT.into()));
        };
        if let Some(notice) = notice {
            // Nothing reaches the project's notes; the rest goes to the local notes, and each answer says why.
            let project_only = (name == "remember" && scope == Some("project")) || versioned;
            return project_only.then(|| Err(notice.to_owned()));
        }
        match name {
            "remember" => {
                // The routing reads off with access: a default-scope note kept locally because memory is off says so.
                let state = cache.as_deref().and_then(|cache| cache.access_and_off().ok());
                if let Some((_, off)) = state {
                    seen.set(Some(off));
                }
                let writable = state.map(|(access, _)| access) == Some(Access::Write);
                match scope {
                    Some("project") => Some(self.remember_in_project(project, cache, args, seen)),
                    None if writable => Some(self.remember_in_project(project, cache, args, seen)),
                    _ => None,
                }
            }
            "recall" => Some(self.recall_with_project(&project.bound, cache, args, seen)),
            "edit" | "forget" => {
                let id = args["id"].as_str()?;
                let parse = |version| parse_version(version, &project.bound, id);
                let version = match optional_string(args, "version").map(|version| version.map(parse)) {
                    Ok(Some(None)) => return Some(Err(BAD_VERSION.into())),
                    Ok(version) => version.flatten(),
                    Err(error) => return Some(Err(error)),
                };
                // A version names a project note: such a call never reaches the local notes, even when the note
                // is gone. Without one, a call on a local note stays local, and one on a project note is refused:
                // the agent may not have seen the newest version.
                let (cache, version) = match (cache, version) {
                    (Some(cache), Some(version)) => (cache, version),
                    (None, Some(_)) => return Some(Err(UNAVAILABLE.into())),
                    (cache, None) => {
                        // Whether the ID is a project note, read with off: one hidden by off goes to the local notes,
                        // and the answer says why.
                        let (notes, off) = cache?.notes_and_off().ok()?;
                        seen.set(Some(off));
                        notes.iter().find(|view| view.note.id == id)?;
                        let done = if name == "edit" { "edited" } else { "deleted" };
                        return Some(Ok(
                            json!({"id": id, (done): false, "scope": "project", "message": NEEDS_VERSION}),
                        ));
                    }
                };
                Some(if name == "edit" {
                    edit(project, cache, id, &version, args, seen)
                } else {
                    forget(project, cache, id, &version, seen)
                })
            }
            _ => None,
        }
    }

    fn remember_in_project(
        &self,
        project: &ProjectMemory,
        cache: Option<&mut ProjectCache>,
        args: &Value,
        seen: &SeenOff,
    ) -> Result<Value, String> {
        let text = args["text"].as_str().ok_or(NO_TEXT)?;
        let cache = cache.ok_or(UNAVAILABLE)?;
        let draft = Draft {
            title: title_for(
                optional_string(args, "name")?,
                optional_string(args, "description")?,
                text,
            ),
            body: text.into(),
            ..Draft::default()
        };
        let created = cache.create(draft);
        observe(seen, &created);
        let op = created.map_err(|error| project.refusal(error, seen))?;
        Ok(json!({"id": op.note_id, "scope": "project", "saved": project.saved()}))
    }

    /// The local notes the session may read, then the project's.
    fn recall_with_project(
        &self,
        instance: &str,
        cache: Option<&mut ProjectCache>,
        args: &Value,
        seen: &SeenOff,
    ) -> Result<Value, String> {
        let full = |view: &NoteView| full(instance, view);
        let id = optional_string(args, "id")?;
        let query = optional_string(args, "query")?;
        tools::check_recall(id, query)?;
        let notes = match cache {
            Some(cache) => {
                let (notes, off) = cache.notes_and_off().map_err(|error| error.to_string())?;
                seen.set(Some(off));
                notes
            }
            None => Vec::new(),
        };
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
            let more_room = tools::RECALL_MORE_LIMIT.saturating_sub(answer["more"].as_array().map_or(0, Vec::len));
            for view in found.iter().skip(room).take(more_room) {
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
                    "version": version(instance, &view.note.id, &view.seen)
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
    seen: &Seen,
    args: &Value,
    seen_off: &SeenOff,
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
        None => Draft {
            title: title_for(None, None, text),
            body: text.into(),
            ..Draft::default()
        },
    };
    let edited = cache.edit_seen(id, seen, draft);
    observe(seen_off, &edited);
    let op = edited.map_err(|error| project.refusal(error, seen_off))?;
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

/// Delete a project note as the recall that gave `seen` showed it. The answer says what happened: queued, cancelled
/// (it was only queued here), already gone, or held for review because the note changed since the recall.
fn forget(
    project: &ProjectMemory,
    cache: &mut ProjectCache,
    id: &str,
    seen: &Seen,
    seen_off: &SeenOff,
) -> Result<Value, String> {
    let answer = |deleted: bool, outcome: &str, message: &str| json!({"id": id, "deleted": deleted, "scope": "project", "outcome": outcome, "message": message});
    let deleted = cache.delete_seen(id, seen);
    observe(seen_off, &deleted);
    Ok(match deleted {
        Ok(None) => answer(
            true,
            "cancelled",
            "The note was only queued on this computer, so nothing reaches the project.",
        ),
        Ok(Some(op)) if op.state == OpState::Pending => answer(
            true,
            "queued",
            "The note is hidden now, and its delete reaches the project when this computer syncs.",
        ),
        Ok(Some(_)) => answer(
            false,
            "review",
            "The note changed since you read it, so it stays, and your delete waits for the person's review.",
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => answer(false, "gone", "The note is already gone."),
        Err(error) => return Err(project.refusal(error, seen_off)),
    })
}

fn full(instance: &str, view: &NoteView) -> Value {
    json!({
        "id": view.note.id,
        "scope": "project",
        "name": view.note.title,
        "text": view.note.body,
        "tags": view.note.tags,
        "updatedAt": view.note.updated_at,
        "state": state(view.state),
        "version": version(instance, &view.note.id, &view.seen)
    })
}

/// The token an edit passes back to be based on what a recall showed: `<generation>.<revision>.<tag>.<op>`. The tag
/// binds it to one note of one cache ([`version_tag`]), so a token from another note, or from a cache made at
/// another sign-in, is refused. `op` is the queued draft it showed, empty for none.
fn version(instance: &str, id: &str, seen: &Seen) -> String {
    format!(
        "{}.{}.{}.{}",
        seen.memory_generation
            .map(|generation| generation.to_string())
            .unwrap_or_default(),
        seen.revision,
        version_tag(instance, id),
        seen.based_on_op.as_deref().unwrap_or_default()
    )
}

/// The first 16 hex digits of SHA-256 over the cache's instance and the note's ID, joined by U+001F.
fn version_tag(instance: &str, id: &str) -> String {
    let mut tag = crate::hash(&format!("{instance}\u{1f}{id}"));
    tag.truncate(16);
    tag
}

/// The [`Seen`] a token names, when it was made for note `id` of this cache.
fn parse_version(version: &str, instance: &str, id: &str) -> Option<Seen> {
    let mut parts = version.splitn(4, '.');
    let memory_generation = Some(parts.next()?.parse().ok()?);
    let revision = parts.next()?.parse().ok()?;
    if parts.next()? != version_tag(instance, id) {
        return None;
    }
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
