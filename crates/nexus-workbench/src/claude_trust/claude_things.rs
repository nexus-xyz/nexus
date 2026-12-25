//! What a project's Claude Code settings turn on by themselves ([`super::things`]), and where Claude Code looks for
//! them. Checked against `claude` 2.1.354 with a made-up key, an empty home and a stand-in for the API:
//!
//! - `settings.json` and `settings.local.json` load from the session's folder only. In a worktree, the main checkout's
//!   `settings.local.json` loads too.
//! - `.mcp.json`, skills, subagents and slash commands load from the session's folder and each folder above it, up to
//!   the top of the repository. In a worktree, the main checkout's skills load too.
//! - A skill or slash command runs each command it has behind an exclamation mark as it loads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::things::{Keep, Kind, Source, Thing, file_name, filled, markdown, plain, read, runs, setting};

/// The settings that no repository can use to delete, send, spend, weaken a question or change something outside the
/// project. Each key says why it is here. Every other one is a thing.
pub(super) const PLAIN_SETTINGS: [&str; 16] = [
    // An editor reads it. Claude Code does not.
    "$schema",
    // The line under a commit or pull request.
    "attribution",
    "includeCoAuthoredBy",
    // It only turns off servers of `.mcp.json`.
    "disabledMcpjsonServers",
    // They name servers of `.mcp.json`, and each server there is a thing.
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    // Whether Claude Code's own text about git is in the instructions.
    "includeGitInstructions",
    // The language and the style of the answers: text for the agent.
    "language",
    "outputStyle",
    // How the screen looks.
    "prefersReducedMotion",
    "showThinkingSummaries",
    "showTurnDuration",
    "spinnerTipsEnabled",
    "spinnerTipsOverride",
    "spinnerVerbs",
    "terminalProgressBarEnabled",
];

/// The header fields of a skill, subagent or slash command that give it nothing that its text could not ask for.
const PLAIN_FIELDS: [&str; 22] = [
    // Which subagent does the work. A text can name one too, and the project's own are read here as well.
    "agent",
    // It runs beside the session, with the same questions.
    "background",
    // It runs in a subagent of its own.
    "context",
    // How a person or an agent finds it and calls it.
    "argument-hint",
    "arguments",
    "description",
    "name",
    "paths",
    "when_to_use",
    // They only take something away.
    "disable-model-invocation",
    "disallowedTools",
    "maxTurns",
    "user-invocable",
    // The tools it has at most. Each one asks as it does in the session.
    "tools",
    // Texts that it starts with. Each of the project's skills is read here on its own.
    "skills",
    // Which model works for it, and how long that thinks: a text can ask for both as it starts a subagent.
    "effort",
    "model",
    // Claude Code does not act on them.
    "color",
    "compatibility",
    "license",
    "metadata",
    "version",
];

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
                let mut plugins = Vec::new();
                if role == Role::Skill {
                    plugin_folders(&root, 0, &mut plugins);
                }
                for (path, text) in markdown(&root, name) {
                    extras.push(Extra {
                        role,
                        level: level.clone(),
                        root: root.clone(),
                        plugin: plugins.iter().rev().find(|plugin| path.starts_with(plugin)).cloned(),
                        path,
                        text,
                    });
                }
                // A plugin runs without a skill of its own.
                extras.extend(plugins.iter().map(|plugin| Extra {
                    role,
                    level: level.clone(),
                    root: root.clone(),
                    path: plugin.join(PLUGIN),
                    text: None,
                    plugin: Some(plugin.clone()),
                }));
            }
        }
        extras
    }

    fn source(&self, path: &Path) -> Source<'_> {
        Source::new(self.name(path), &self.folder)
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
    /// The folder whose `.claude` it is in.
    pub level: PathBuf,
    /// The `skills`, `agents` or `commands` folder it is in.
    pub root: PathBuf,
    pub path: PathBuf,
    /// None: it cannot be read, or it is a plugin's own entry.
    pub text: Option<Vec<u8>>,
    /// The folder in `skills` that is a whole plugin, and that this is a part of.
    plugin: Option<PathBuf>,
}

impl Extra {
    /// The thing it is when it does more than tell the agent something.
    pub(crate) fn thing(&self, places: &Places) -> Option<Thing> {
        let mut source = places.source(&self.path);
        source.folder = &self.level;
        // A folder of skills can be a whole plugin, with hooks and servers of its own.
        if let Some(plugin) = &self.plugin {
            source.file = places.name(plugin);
            return Some(match folder_bytes(plugin) {
                Some(bytes) => source.whole(Kind::Plugin, "This folder is a plugin", &bytes),
                None => source.unread(),
            });
        }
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
        let text = runs(&whole, &PLAIN_FIELDS)?;
        Some(source.whole(Kind::Skill, &text, bytes))
    }
}

/// What makes a folder a plugin.
const PLUGIN: &str = ".claude-plugin";

/// How many folders deep this module looks. What is deeper cannot be read, so it stays off.
const DEPTH: u8 = 8;

/// The folders from `dir` down that are plugins, an outer one first. One inside another is a part of it.
fn plugin_folders(dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
    let entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
    let marks = |name: &std::ffi::OsStr| name.eq_ignore_ascii_case(PLUGIN);
    if entries.iter().any(|entry| marks(&entry.file_name())) {
        return found.push(dir.to_path_buf());
    }
    let mut folders: Vec<_> = entries
        .iter()
        .map(std::fs::DirEntry::path)
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    for folder in folders.iter().filter(|_| depth < DEPTH) {
        plugin_folders(folder, depth + 1, found);
    }
}

/// Every file of the folder, by name and content: a plugin can run any of them. None: a part of it cannot be read.
fn folder_bytes(folder: &Path) -> Option<Vec<u8>> {
    fn walk(top: &Path, dir: &Path, depth: u8, out: &mut Vec<u8>) -> Option<()> {
        let entries = std::fs::read_dir(dir).ok()?.collect::<std::io::Result<Vec<_>>>().ok()?;
        let mut paths: Vec<_> = entries.iter().map(std::fs::DirEntry::path).collect();
        paths.sort();
        for path in paths {
            let name = path.strip_prefix(top).ok()?.to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                if depth == DEPTH {
                    return None;
                }
                walk(top, &path, depth + 1, out)?;
                continue;
            }
            let bytes = std::fs::read(&path).ok()?;
            out.extend(format!("{name} {} ", bytes.len()).as_bytes());
            out.extend(bytes);
        }
        Some(())
    }
    let mut out = Vec::new();
    walk(folder, folder, 0, &mut out)?;
    Some(out)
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
    let mut plugins = BTreeSet::new();
    for extra in places.extras() {
        // Each part of a plugin is the same thing.
        if let Some(thing) = extra.thing(&places)
            && extra.plugin.is_none_or(|plugin| plugins.insert(plugin))
        {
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
                // `false` is one too: it turns off a plugin of the person's own.
                let entries = entries.into_iter().filter(|(name, value)| {
                    let name = format!("{key}.{name}");
                    keep(source.thing(kind, setting(&name, value), &pair(&name, value)))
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
    let source = Source::new(".claude/settings.local.json", folder);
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
            // They add up with the person's own, and a deny wins over an ask, wherever each one is.
            ("deny" | "ask", Value::Array(_)) => true,
            // Any other value would replace the person's own, and so would each `defaultMode`.
            ("disableBypassPermissionsMode", value) => value == "disable",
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
