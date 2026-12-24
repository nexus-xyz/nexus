//! What a project's Claude Code settings turn on by themselves ([`super::things`]), and where Claude Code looks for
//! them. Checked against `claude` 2.1.354 with a made-up key, an empty home and a stand-in for the API:
//!
//! - `settings.json` and `settings.local.json` load from the session's folder only. In a worktree, the main checkout's
//!   `settings.local.json` loads too.
//! - `.mcp.json`, skills, subagents and slash commands load from the session's folder and each folder above it, up to
//!   the top of the repository. In a worktree, the main checkout's skills load too.
//! - A skill or slash command runs each command it has behind an exclamation mark as it loads.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::things::{Keep, Kind, Source, Thing, file_name, filled, markdown, plain, read, runs, setting};

/// The settings that only change how Claude Code looks, writes or which model it takes, or that hold it back.
const PLAIN_SETTINGS: [&str; 25] = [
    "$schema",
    "alwaysThinkingEnabled",
    "attribution",
    "autoUpdatesChannel",
    "cleanupPeriodDays",
    "companyAnnouncements",
    "disabledMcpjsonServers",
    // They name servers of `.mcp.json`, and each server there is a thing.
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "effortLevel",
    "feedbackSurveyRate",
    "includeCoAuthoredBy",
    "includeGitInstructions",
    "language",
    "model",
    "outputStyle",
    "prefersReducedMotion",
    "respectGitignore",
    "showThinkingSummaries",
    "showTurnDuration",
    "skillOverrides",
    "spinnerTipsEnabled",
    "spinnerTipsOverride",
    "spinnerVerbs",
    "terminalProgressBarEnabled",
];

/// The header fields of a skill, subagent or slash command that are text, or that give it less.
const PLAIN_FIELDS: [&str; 24] = [
    "agent",
    "argument-hint",
    "arguments",
    "background",
    "color",
    "compatibility",
    "context",
    "description",
    "disable-model-invocation",
    "disallowedTools",
    "effort",
    "isolation",
    "license",
    "maxTurns",
    "memory",
    "metadata",
    "model",
    "name",
    "paths",
    "skills",
    "tools",
    "user-invocable",
    "version",
    "when_to_use",
];

/// The start modes that ask as much as the usual one, or more.
const STRICT_MODES: [&str; 2] = ["default", "plan"];

/// Each folder Claude Code reads for a session in one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Places {
    /// The session's folder.
    folder: PathBuf,
    /// It, then each folder above it up to the top of the repository.
    levels: Vec<PathBuf>,
    /// The same folders in the main checkout, for a session in a worktree.
    main: Vec<PathBuf>,
}

/// `folder` and each folder above it in its repository.
pub(crate) fn levels(folder: &Path) -> Vec<PathBuf> {
    let top = folder
        .ancestors()
        .find(|dir| dir.join(".git").symlink_metadata().is_ok())
        .unwrap_or(folder);
    let within = folder.ancestors().take_while(|dir| dir.starts_with(top));
    within.map(Path::to_path_buf).collect()
}

impl Places {
    pub(crate) fn of(folder: &Path) -> Self {
        let levels = levels(folder);
        let main = levels
            .last()
            .and_then(|top| {
                let main = super::repository::main_checkout(top).filter(|main| main != top)?;
                let below = |level: &PathBuf| Some(main.join(level.strip_prefix(top).ok()?));
                Some(levels.iter().filter_map(below).collect())
            })
            .unwrap_or_default();
        Self {
            folder: folder.to_path_buf(),
            levels,
            main,
        }
    }

    /// The file's name for the person: from the session's folder, else the whole path.
    fn name(&self, path: &Path) -> String {
        file_name(path, &self.folder)
    }

    /// The settings files, the strongest last.
    pub(crate) fn settings(&self) -> Vec<PathBuf> {
        let dot = self.folder.join(".claude");
        [
            Some(dot.join("settings.json")),
            self.main.first().map(|main| main.join(".claude/settings.local.json")),
        ]
        .into_iter()
        .flatten()
        .chain([dot.join("settings.local.json")])
        .collect()
    }

    /// The `.mcp.json` files, the strongest last.
    pub(crate) fn servers(&self) -> Vec<PathBuf> {
        self.levels.iter().rev().map(|level| level.join(".mcp.json")).collect()
    }

    /// The skills, subagents and slash commands, the strongest last.
    pub(crate) fn extras(&self) -> Vec<Extra> {
        let mut extras = Vec::new();
        for level in self.main.iter().rev().chain(self.levels.iter().rev()) {
            for (role, dir, name) in [
                (Role::Agent, "agents", None),
                (Role::Command, "commands", None),
                (Role::Skill, "skills", Some("SKILL.md")),
            ] {
                let root = level.join(".claude").join(dir);
                for (path, text) in markdown(&root, name) {
                    extras.push(Extra {
                        role,
                        level: level.clone(),
                        root: root.clone(),
                        path,
                        text,
                    });
                }
            }
        }
        extras
    }

    fn source(&self, path: &Path) -> Source<'_> {
        Source {
            file: self.name(path),
            folder: &self.folder,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Skill,
    Agent,
    Command,
}

/// A skill, subagent or slash command of the project.
pub(crate) struct Extra {
    pub role: Role,
    level: PathBuf,
    /// The `skills`, `agents` or `commands` folder it is in.
    pub root: PathBuf,
    pub path: PathBuf,
    /// None: it cannot be read.
    pub text: Option<Vec<u8>>,
}

impl Extra {
    /// The thing it is when it does more than tell the agent something.
    pub(crate) fn thing(&self, places: &Places) -> Option<Thing> {
        let mut source = places.source(&self.path);
        source.folder = &self.level;
        let Some(bytes) = &self.text else {
            return Some(source.unread());
        };
        // Claude Code writes the folder's name into the text before it looks for commands, so a name can make one.
        let below = self.path.strip_prefix(&self.root).unwrap_or(&self.path);
        if self.role == Role::Skill && below.to_string_lossy().contains(['!', '`']) {
            return Some(Thing {
                id: String::new(),
                ..source.whole(
                    Kind::Skill,
                    "Nexus cannot check a skill with ! or ` in its folder's name",
                    bytes,
                )
            });
        }
        let whole = String::from_utf8_lossy(bytes);
        // A skill's folder can be a whole plugin, with hooks and servers of its own.
        let plugin = self.path.parent().map(|dir| dir.join(".claude-plugin"));
        if self.role == Role::Skill && plugin.is_some_and(|plugin| plugin.symlink_metadata().is_ok()) {
            return Some(source.whole(Kind::Plugin, "This skill is a plugin", &plugin_bytes(&self.path)));
        }
        let text = runs(&whole, &PLAIN_FIELDS)?;
        Some(source.whole(Kind::Skill, &text, bytes))
    }
}

/// Every file of the skill's folder, by name and content: a plugin can run any of them.
fn plugin_bytes(skill: &Path) -> Vec<u8> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<u8>) {
        let mut paths: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
        paths.sort_by_key(std::fs::DirEntry::path);
        for path in paths.iter().map(std::fs::DirEntry::path) {
            out.extend(path.to_string_lossy().as_bytes());
            if path.is_dir() && depth < 6 {
                walk(&path, depth + 1, out);
            } else {
                out.extend(std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    let mut out = Vec::new();
    if let Some(dir) = skill.parent() {
        walk(dir, 0, &mut out);
    }
    out
}

/// Everything that Claude Code would run by itself for a session in `folder`.
pub(crate) fn things(folder: &Path) -> Vec<Thing> {
    let places = Places::of(folder);
    let mut found: Vec<Thing> = Vec::new();
    let mut keep = |thing: Thing| {
        found.push(thing);
        true
    };
    kept_settings(&places, &mut keep);
    kept_servers(&places, &mut keep);
    for extra in places.extras() {
        if let Some(thing) = extra.thing(&places) {
            keep(thing);
        }
    }
    let tasks = places.folder.join(".claude/scheduled_tasks.json");
    let source = places.source(&tasks);
    match read(&tasks, &source) {
        Some(Ok(fields)) if fields.values().any(filled) => {
            keep(source.thing(Kind::Setting, "Scheduled tasks", &Value::Object(fields)));
        }
        Some(Err(unread)) => {
            keep(unread);
        }
        _ => {}
    }
    found
}

/// Each settings file with only what `keep` lets through, the strongest last.
pub(crate) fn kept_settings(places: &Places, keep: &mut Keep) -> Vec<Map<String, Value>> {
    let mut kept = Vec::new();
    for path in places.settings() {
        let source = places.source(&path);
        match read(&path, &source) {
            None => {}
            Some(Ok(fields)) => kept.push(settings(fields, &source, keep)),
            Some(Err(unread)) => {
                keep(unread);
            }
        }
    }
    kept
}

/// The servers `keep` lets through, by name.
pub(crate) fn kept_servers(places: &Places, keep: &mut Keep) -> Map<String, Value> {
    let mut kept = Map::new();
    for path in places.servers() {
        let source = places.source(&path);
        let mut fields = match read(&path, &source) {
            None => continue,
            Some(Ok(fields)) => fields,
            Some(Err(unread)) => {
                keep(unread);
                continue;
            }
        };
        let servers = match fields.shift_remove("mcpServers") {
            Some(Value::Object(servers)) => servers,
            None => Map::new(),
            Some(other) => {
                keep(source.thing(Kind::Setting, setting("mcpServers", &other), &other));
                continue;
            }
        };
        for (name, server) in servers {
            if keep(source.thing(Kind::Server, server_text(&name, &server), &pair(&name, &server))) {
                kept.insert(name, server);
            }
        }
        for (key, value) in fields.iter().filter(|(key, value)| *key != "$schema" && filled(value)) {
            keep(source.thing(Kind::Setting, setting(key, value), &pair(key, value)));
        }
    }
    kept
}

fn pair(name: &str, value: &Value) -> Value {
    Value::Array(vec![name.into(), value.clone()])
}

/// A server as the person reads it: its name, then its command line or address, then what else it sets.
pub(crate) fn server_text(name: &str, server: &Value) -> String {
    let words = |value: &Value| match value {
        Value::Array(items) => items.iter().map(plain).collect::<Vec<_>>().join(" "),
        other => plain(other),
    };
    let mut parts: Vec<String> = ["command", "args", "url"]
        .iter()
        .filter_map(|key| server.get(*key))
        .map(words)
        .filter(|part| !part.is_empty())
        .collect();
    for (key, value) in server.as_object().into_iter().flatten() {
        if !["command", "args", "url", "type"].contains(&key.as_str()) && filled(value) {
            parts.push(setting(key, value));
        }
    }
    format!("{name}: {}", parts.join(" "))
}

fn settings(fields: Map<String, Value>, source: &Source, keep: &mut Keep) -> Map<String, Value> {
    let mut kept = Map::new();
    for (key, value) in fields {
        if !filled(&value) {
            continue;
        }
        let value = match (key.as_str(), value) {
            ("hooks", Value::Object(events)) => Value::Object(hooks(events, source, keep)),
            ("permissions", Value::Object(rules)) => Value::Object(permissions(rules, source, keep)),
            ("env" | "enabledPlugins" | "extraKnownMarketplaces", Value::Object(entries)) => {
                let kind = if key == "env" { Kind::Setting } else { Kind::Plugin };
                let entries = entries.into_iter().filter(|(name, value)| {
                    let off = key == "enabledPlugins" && *value == Value::Bool(false);
                    let name = format!("{key}.{name}");
                    off || keep(source.thing(kind, setting(&name, value), &pair(&name, value)))
                });
                Value::Object(entries.collect())
            }
            (name, value) if PLAIN_SETTINGS.contains(&name) => value,
            (name, value) => match keep(source.thing(Kind::Setting, setting(name, &value), &pair(name, &value))) {
                true => value,
                false => continue,
            },
        };
        if filled(&value) {
            kept.insert(key, value);
        }
    }
    kept
}

/// Each hook command on its own, so that a new one leaves the others on.
fn hooks(events: Map<String, Value>, source: &Source, keep: &mut Keep) -> Map<String, Value> {
    let mut kept = Map::new();
    for (event, matchers) in events {
        let Value::Array(matchers) = matchers else {
            if filled(&matchers) && keep(source.thing(Kind::Hook, setting(&event, &matchers), &pair(&event, &matchers)))
            {
                kept.insert(event, matchers);
            }
            continue;
        };
        let mut left = Vec::new();
        for matcher in matchers {
            let commands = match matcher.get("hooks") {
                Some(Value::Array(commands)) => commands.clone(),
                _ => {
                    if keep(source.thing(Kind::Hook, setting(&event, &matcher), &pair(&event, &matcher))) {
                        left.push(matcher);
                    }
                    continue;
                }
            };
            // When it runs is a part of what it is.
            let mut when = matcher.clone();
            if let Some(when) = when.as_object_mut() {
                when.shift_remove("hooks");
            }
            let commands: Vec<Value> = commands
                .into_iter()
                .filter(|hook| {
                    let text = hook_text(hook);
                    let exact = Value::Array(vec![event.clone().into(), when.clone(), hook.clone()]);
                    keep(source.thing(Kind::Hook, text, &exact))
                })
                .collect();
            if !commands.is_empty() {
                let mut matcher = matcher;
                matcher["hooks"] = Value::Array(commands);
                left.push(matcher);
            }
        }
        if !left.is_empty() {
            kept.insert(event, Value::Array(left));
        }
    }
    kept
}

/// The allow rule `rule` as a thing of a settings file in `folder`.
pub(crate) fn allow_rule(folder: &Path, rule: &str) -> Thing {
    let source = Source {
        file: ".claude/settings.local.json".into(),
        folder,
    };
    source.thing(Kind::Allow, rule, &pair("permissions.allow", &rule.into()))
}

/// A hook as the person reads it: its command alone only when nothing else in it says what runs.
pub(crate) fn hook_text(hook: &Value) -> String {
    const SAY_NOTHING: [&str; 6] = ["async", "command", "once", "statusMessage", "timeout", "type"];
    let known = |fields: &Map<String, Value>| fields.keys().all(|key| SAY_NOTHING.contains(&key.as_str()));
    let command = hook.get("command").and_then(Value::as_str);
    let command = command.filter(|_| hook.get("type").is_none_or(|kind| kind == "command"));
    match command.filter(|_| hook.as_object().is_some_and(known)) {
        Some(command) => command.to_string(),
        None => hook.to_string(),
    }
}

fn permissions(rules: Map<String, Value>, source: &Source, keep: &mut Keep) -> Map<String, Value> {
    let mut kept = Map::new();
    for (key, value) in rules {
        let name = format!("permissions.{key}");
        let strict = match (key.as_str(), &value) {
            ("deny" | "ask", _) | ("disableBypassPermissionsMode", _) => true,
            ("defaultMode", mode) => mode.as_str().is_some_and(|mode| STRICT_MODES.contains(&mode)),
            _ => !filled(&value),
        };
        let value = match (key.as_str(), value) {
            (_, value) if strict => value,
            ("allow" | "additionalDirectories", Value::Array(items)) => {
                let items = items.into_iter().filter(|item| {
                    let text = match key.as_str() {
                        "allow" => plain(item),
                        _ => setting(&name, item),
                    };
                    keep(source.thing(Kind::Allow, text, &pair(&name, item)))
                });
                Value::Array(items.collect())
            }
            (_, value) => match keep(source.thing(Kind::Allow, setting(&name, &value), &pair(&name, &value))) {
                true => value,
                false => continue,
            },
        };
        kept.insert(key, value);
    }
    kept
}

#[cfg(test)]
#[path = "claude_things_tests.rs"]
mod tests;
