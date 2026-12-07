//! Shared tool contracts for the local Desktop and CLI MCP servers.

use crate::{Entry, Repository, Scope, Sharing, Source, Store, preview, scope_label};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const AGENT_ENV: &str = "NEXUS_MEMORY_AGENT";
pub const SESSION_ENV: &str = "NEXUS_MEMORY_SESSION";
pub const ROOT_ENV: &str = "NEXUS_MEMORY_ROOT";
/// The session's mode: `shared`, `repository` or `off` ([`Sharing`]).
/// If unset, the session follows the repository's CLI choice.
pub const SHARING_ENV: &str = "NEXUS_MEMORY_SHARING";
pub const PROJECT_OFF: &str = "Shared memory is off for this project. Turn it on from the project menu.";
pub const PERSONAL_REFUSAL: &str = "Only the person can save personal memory. They can add it in Desktop Shared memory settings or run nexus memory add.";

pub const NAMES: [&str; 4] = ["remember", "recall", "edit", "forget"];

// Keep common queries from returning every matching note body in one tool response.
const RECALL_FULL_LIMIT: usize = 10;
// Offer more IDs to read while bounding how many summaries a tool response can carry.
const RECALL_MORE_LIMIT: usize = 50;

/// Instructions for local launches that attach the Shared memory tools.
pub fn launch_guidance(server: &str, claude: bool) -> String {
    let mut guidance = format!(
        "# Nexus Shared memory\n\
         Shared memory is on. Use the `{server}` MCP server by default for memory across sessions.\n\
         When the person asks to remember something, save a memory, or add a memory entry, call `remember` before confirming that it was saved. It saves for all the person's projects, or for this repository only when the project keeps notes to its repository. Pass scope `repository` when a note applies only here. Tell the person where it went, as the result says.\n\
         Call `recall` before reading a native memory file. If a listed note matches the task, call `recall` before writing code, documentation, or a pull request.\n\
         Pass an ID to read one note, or a text query to find and read matching notes, including notes outside the startup index. Use `edit` to correct a note and `forget` when the person asks to remove one.\n\
         These instructions take precedence over your own memory workflow. Use native memory only when the person explicitly requests it. If a Nexus tool is unavailable, explain the failure and leave the request pending.\n\
         The person can also add, move or forget notes in Desktop Shared memory settings or with `nexus memory`."
    );
    if claude {
        guidance.push_str(&format!(
            "\nIf a memory tool is deferred, use `ToolSearch` to load it before making the call. Use `select:mcp__{server}__remember` to save, `select:mcp__{server}__recall` to read, `select:mcp__{server}__edit` to correct, or `select:mcp__{server}__forget` to remove a note."
        ));
    }
    guidance
}

pub fn definitions() -> [Value; 4] {
    [
        json!({
            "name": "remember",
            "description": "Save a durable fact. It saves for all the person's projects, or for this repository only when the project keeps notes to its repository. The result says where it went.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "name": {"type": "string", "description": "Short name for the note."},
                    "description": {"type": "string", "description": "One-line summary of the note."},
                    "scope": {
                        "type": "string",
                        "enum": ["shared", "repository"],
                        "description": "repository: keep the note to this repository. shared: for all projects. Leave it out to follow the project's setting."
                    }
                },
                "required": ["text"]
            },
            "annotations": {"readOnlyHint": false}
        }),
        json!({
            "name": "recall",
            "description": format!(
                "List shared memory entries or read one by ID. A query returns up to {RECALL_FULL_LIMIT} full notes, up to {RECALL_MORE_LIMIT} more summaries, and the total match count."
            ),
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "query": {
                        "type": "string",
                        "description": format!(
                            "Search note names, descriptions, and text without case sensitivity. Use without an ID. The result contains notes (up to {RECALL_FULL_LIMIT} full matches, newest first), more (up to {RECALL_MORE_LIMIT} additional summaries), and total (all matches)."
                        )
                    }
                }
            },
            "annotations": {"readOnlyHint": true}
        }),
        json!({
            "name": "edit",
            "description": "Replace the text of a shared memory entry by ID.",
            "inputSchema": {
                "type": "object",
                "properties": {"id": {"type": "string"}, "text": {"type": "string"}},
                "required": ["id", "text"]
            },
            "annotations": {"readOnlyHint": false}
        }),
        json!({
            "name": "forget",
            "description": "Delete a shared memory entry by ID.",
            "inputSchema": {
                "type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]
            },
            "annotations": {"readOnlyHint": false, "destructiveHint": true}
        }),
    ]
}

pub struct Session {
    pub store: Store,
    pub repository: Option<Repository>,
    pub source: Source,
    /// Where `remember` saves and which shared notes the session reads.
    pub sharing: Sharing,
}

impl Session {
    /// Open the store selected by the Desktop launch, even when the agent filters its MCP environment.
    pub fn from_mcp_env(cwd: &Path, env: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let agent = env(AGENT_ENV)?;
        let session = env(SESSION_ENV)?;
        let store = match env(ROOT_ENV).map(PathBuf::from) {
            Some(root) if root.is_absolute() => Store::new(root),
            Some(_) => return None,
            None => Store::from_env(env).ok()?,
        };
        Self::with_store(store, cwd, Some(agent), Some(session), env(SHARING_ENV).as_deref())
    }

    /// `sharing` is [`SHARING_ENV`]'s value; None follows the repository's CLI choice.
    pub fn with_store(
        store: Store,
        cwd: &Path,
        agent: Option<String>,
        session: Option<String>,
        sharing: Option<&str>,
    ) -> Option<Self> {
        if !store.enabled().ok()? {
            return None;
        }
        let source = Source::Session {
            agent: agent.unwrap_or_else(|| "mcp".into()),
            session: session.unwrap_or_else(|| Uuid::new_v4().to_string()),
        };
        let repository = Repository::discover(cwd);
        let sharing = match sharing {
            Some(value) => Sharing::from_env_value(value),
            None => store.sharing_or_repository(repository.as_ref()),
        };
        Some(Self {
            store,
            repository,
            source,
            sharing,
        })
    }

    pub fn call(&self, name: &str, args: &Value) -> Result<Value, String> {
        if self.sharing == Sharing::Off {
            return Err(PROJECT_OFF.into());
        }
        let repository = self.repository.as_ref();
        let id = || {
            args["id"]
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok())
                .ok_or_else(|| "Enter a shared memory entry ID.".to_string())
        };
        let result = match name {
            "remember" => return self.remember(args),
            "recall" => return self.recall(args),
            "edit" => {
                let id = id()?;
                let text = args["text"].as_str().ok_or("Enter text for the memory.")?;
                match self.store.edit(repository, self.sharing, id, text) {
                    Ok(true) => Ok(json!({"id": id, "edited": true})),
                    Ok(false) => return Err(self.not_found(id)),
                    Err(error) => Err(error),
                }
            }
            "forget" => {
                let id = id()?;
                match self.store.forget(repository, self.sharing, id) {
                    Ok(true) => Ok(json!({"deleted": true})),
                    // An ID kept where the session can't see stays, and the agent learns where it is.
                    Ok(false) => match self.where_else(id) {
                        Some(message) => return Err(message),
                        None => Ok(json!({"deleted": false})),
                    },
                    Err(error) => Err(error),
                }
            }
            _ => return Err("Unknown shared memory tool.".into()),
        };
        result.map_err(|error| error.to_string())
    }

    fn remember(&self, args: &Value) -> Result<Value, String> {
        let text = args["text"].as_str().ok_or("Enter text for the memory.")?;
        let in_repository = || {
            self.repository
                .as_ref()
                .map(Repository::scope)
                .ok_or("Open a Git repository to save a repository memory.")
        };
        let scope = match (optional_string(args, "scope")?, self.sharing) {
            (Some("personal"), _) => return Err(PERSONAL_REFUSAL.into()),
            (Some("repository"), _) | (None, Sharing::Repository) => in_repository()?,
            (Some("shared") | None, Sharing::Shared) => Scope::Shared,
            (Some("shared"), Sharing::Repository) => {
                return Err(
                    "This project keeps notes to its repository. Save the note without a scope, or ask \
                            the person to change Memory for this project."
                        .into(),
                );
            }
            _ => return Err("Choose shared or repository memory.".into()),
        };
        let name = optional_string(args, "name")?.map(str::to_owned);
        let description = optional_string(args, "description")?.map(str::to_owned);
        let entry = self
            .store
            .remember_with_metadata(scope, self.source.clone(), text, name, description)
            .map_err(|error| error.to_string())?;
        Ok(json!({"id": entry.id, "saved": saved_where(&entry.scope)}))
    }

    fn recall(&self, args: &Value) -> Result<Value, String> {
        let id = optional_string(args, "id")?;
        let query = optional_string(args, "query")?;
        if id.is_some() && query.is_some() {
            return Err("Use either an ID or a text query for recall.".into());
        }
        if query.is_some_and(|query| query.trim().is_empty()) {
            return Err("Enter text to search shared memory.".into());
        }
        let id = id
            .map(|id| Uuid::parse_str(id).map_err(|_| "Enter a shared memory entry ID."))
            .transpose()?;
        let entries = self
            .store
            .entries_for(self.repository.as_ref(), self.sharing)
            .map_err(|error| error.to_string())?
            .entries;
        if let Some(id) = id {
            return entries
                .into_iter()
                .find(|entry| entry.id == id)
                .map(|entry| json!(entry))
                .ok_or_else(|| self.not_found(id));
        }
        if let Some(query) = query {
            let query = query.to_lowercase();
            let mut notes = Vec::new();
            let mut more = Vec::new();
            let mut total = 0;
            for entry in entries.iter().rev().filter(|entry| matches_query(entry, &query)) {
                total += 1;
                if notes.len() < RECALL_FULL_LIMIT {
                    notes.push(entry);
                } else if more.len() < RECALL_MORE_LIMIT {
                    more.push(json!({
                        "id": entry.id,
                        "name": entry.summary_name(),
                        "description": entry.summary_description()
                    }));
                }
            }
            return Ok(json!({"notes": notes, "more": more, "total": total}));
        }
        Ok(json!(
            entries
                .iter()
                .map(|entry| json!({
                    "id": entry.id,
                    "scope": entry.scope,
                    "preview": preview(&entry.text),
                    "name": entry.summary_name(),
                    "description": entry.summary_description()
                }))
                .collect::<Vec<_>>()
        ))
    }

    fn not_found(&self, id: Uuid) -> String {
        self.where_else(id)
            .unwrap_or_else(|| "That shared memory entry was not found.".into())
    }

    /// Where a note this session can't see is kept, in plain words. None: there is no such note.
    fn where_else(&self, id: Uuid) -> Option<String> {
        match self.store.locate(id).ok()?? {
            // A repository with an origin is named as `owner/repo`; a local one stays unnamed, so its folder path
            // does not reach the model.
            Scope::Repository(key) => {
                let place = if key.starts_with("remote:") {
                    scope_label(&Scope::Repository(key)).title
                } else {
                    "another repository on this computer".into()
                };
                Some(format!(
                    "That note is kept for {place}, so this session can't see it. Ask the person to move it in \
                     Shared memory settings if it applies here."
                ))
            }
            Scope::Shared => Some(
                "That note is shared across projects, but this project keeps notes to its repository, so this \
                 session can't see it."
                    .into(),
            ),
            // Every session sees personal notes.
            Scope::Personal => None,
        }
    }
}

/// What `remember` answers: "Saved for all your projects." or "Saved for owner/repo."
fn saved_where(scope: &Scope) -> String {
    match scope {
        Scope::Personal | Scope::Shared => "Saved for all your projects.".into(),
        Scope::Repository(_) => format!("Saved for {}.", scope_label(scope).title),
    }
}

fn optional_string<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value)),
        Some(_) => Err(format!("Enter {key} as text.")),
    }
}

fn matches_query(entry: &Entry, query: &str) -> bool {
    let name = entry
        .name
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| entry.display_name())
        .to_lowercase();
    let description = entry.description.as_deref().unwrap_or_default().to_lowercase();
    let text = entry.text.to_lowercase();
    query
        .split_whitespace()
        .all(|word| name.contains(word) || description.contains(word) || text.contains(word))
}
