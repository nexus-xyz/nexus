//! What a worktree's settings turn on more than those of its project's folder: all of a file counts here, its text too.
//! The person answered for the folder. So an agent reads nothing by itself in a worktree with something else in it, and
//! gets from Nexus what is allowed there ([`super::partial`]), or nothing at all.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::things::Thing;
use super::{Place, walk};

/// Whether Claude Code would load something in the session's folder that the project's folder does not have.
pub(super) fn claude_differs(place: Place, _: &[Thing]) -> bool {
    place.folder != place.root && !turned_on(place.folder).is_subset(&turned_on(place.root))
}

/// The same for OpenCode, which takes all of a project or nothing. A file with one of the `things` was asked about.
pub(super) fn opencode_differs(place: Place, things: &[Thing]) -> bool {
    if place.folder == place.root {
        return false;
    }
    let known = opencode_turned_on(place.root);
    let asked = |file: &str| things.iter().any(|thing| thing.file == file);
    let mut items = opencode_turned_on(place.folder).into_iter();
    items.any(|item| !known.contains(&item) && !asked(&item.0))
}

/// What OpenCode leaves out with the project's config off, whether it runs something or not: the number of agents,
/// commands, modes and skills, and whether there is any other setting.
pub(super) fn opencode_left_out(folder: &Path) -> (u32, bool) {
    let (mut extras, mut other) = (0, false);
    for (_, item, _) in opencode_items(folder) {
        match item {
            OpencodeItem::Extra => extras += 1,
            OpencodeItem::Setting(key, value) => {
                other |= !value.is_null() && !OPENCODE_COSMETIC.contains(&key.as_str())
            }
            OpencodeItem::Code | OpencodeItem::Other => other = true,
        }
    }
    (extras, other)
}

/// The folders of runnable instructions Claude Code loads from the project: skills, subagents, slash commands. A skill
/// is its `SKILL.md`; a subagent or a command is any Markdown file, also in a subfolder.
const EXTRAS: [(&str, Option<&str>); 3] = [("skills", Some("SKILL.md")), ("agents", None), ("commands", None)];

fn read_json(path: &Path) -> Option<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
}

/// The `.mcp.json` servers in `folder`, by name.
fn mcp_servers(folder: &Path) -> serde_json::Map<String, Value> {
    match read_json(&folder.join(".mcp.json")).and_then(|mcp| mcp.get("mcpServers").cloned()) {
        Some(Value::Object(servers)) => servers,
        _ => serde_json::Map::new(),
    }
}

/// The project's skill, subagent and command files in `folder` ([`EXTRAS`]).
fn extra_files(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for (dir, name) in EXTRAS {
        walk(&folder.join(".claude").join(dir), name, 0, &mut files);
    }
    files.sort();
    files
}

/// Each thing the settings in `folder` would turn on, with its full text: a hook, a permission rule, a server, any
/// other top-level setting, a skill, subagent or command file. What a worktree adds or changes is an entry its project's folder lacks.
pub(super) fn turned_on(folder: &Path) -> BTreeSet<String> {
    let mut items = BTreeSet::new();
    let mut add = |kind: &str, value: &Value| match value {
        Value::Array(list) => items.extend(list.iter().map(|item| format!("{kind} {item}"))),
        Value::Object(fields) => items.extend(fields.iter().map(|(key, item)| format!("{kind} {key} {item}"))),
        Value::Null => {}
        other => {
            items.insert(format!("{kind} {other}"));
        }
    };
    for name in ["settings.json", "settings.local.json"] {
        let Some(settings) = read_json(&folder.join(".claude").join(name)) else {
            continue;
        };
        if let Some(Value::Object(events)) = settings.get("hooks") {
            for (event, matchers) in events {
                add(&format!("hooks.{event}"), matchers);
            }
        }
        if let Some(Value::Object(rules)) = settings.get("permissions") {
            for (key, rule) in rules {
                add(&format!("permissions.{key}"), rule);
            }
        }
        // Every other top-level key, whatever it is, so a key nobody listed fails closed.
        if let Value::Object(fields) = &settings {
            for (key, value) in fields {
                if key != "hooks" && key != "permissions" {
                    add(key, value);
                }
            }
        }
    }
    add("mcpServers", &Value::Object(mcp_servers(folder)));
    for path in extra_files(folder) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let name = path.strip_prefix(folder).unwrap_or(&path).display().to_string();
        items.insert(format!("file {name} {text}"));
    }
    items
}

/// The config files OpenCode reads from a project folder, and from its `.opencode/` folder.
const OPENCODE_FILES: [&str; 2] = ["opencode.json", "opencode.jsonc"];

/// The `.opencode/` folders whose files OpenCode runs as code: plugins and custom tools.
const OPENCODE_CODE: [&str; 4] = ["plugin", "plugins", "tool", "tools"];

/// The `.opencode/` folders of agents, commands, modes and skills.
const OPENCODE_EXTRAS: [&str; 8] = [
    "agent", "agents", "command", "commands", "mode", "modes", "skill", "skills",
];

/// Config keys that only change how OpenCode looks or which configured model it picks.
const OPENCODE_COSMETIC: [&str; 5] = ["$schema", "theme", "username", "model", "small_model"];

/// What OpenCode writes into a `.opencode/` folder itself as it installs its plugin package: not the project's.
const OPENCODE_WRITTEN: [&str; 5] = [
    ".gitignore",
    "package-lock.json",
    "bun.lock",
    "bun.lockb",
    "node_modules",
];

/// The package OpenCode adds to `.opencode/package.json` itself.
const OPENCODE_PLUGIN_PACKAGE: &str = "@opencode-ai/plugin";

/// OpenCode's project config in `folder`: its config files, then every file under `.opencode/` but what OpenCode
/// writes there itself ([`OPENCODE_WRITTEN`]), a few folders deep at most. Sorted.
fn opencode_files(folder: &Path) -> Vec<PathBuf> {
    fn walk_all(dir: &Path, depth: u8, files: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .file_name()
                .is_some_and(|name| OPENCODE_WRITTEN.iter().any(|written| name == *written))
            {
                continue;
            }
            if path.is_dir() {
                if depth < 4 {
                    walk_all(&path, depth + 1, files);
                }
            } else {
                files.push(path);
            }
        }
    }
    let mut files: Vec<PathBuf> = OPENCODE_FILES
        .iter()
        .map(|name| folder.join(name))
        .filter(|path| path.is_file())
        .collect();
    walk_all(&folder.join(".opencode"), 0, &mut files);
    files.sort();
    files
}

/// What one of OpenCode's project files turns on.
enum OpencodeItem {
    /// A config key, or a `.opencode/package.json` entry, with its value.
    Setting(String, Value),
    /// A plugin or a custom tool.
    Code,
    /// An agent, command, mode or skill.
    Extra,
    /// A config file that does not read as JSON (JSONC with comments), which OpenCode may still load, or any other
    /// file in `.opencode/`.
    Other,
}

/// What each of OpenCode's project files in `folder` turns on, with the file's name relative to `folder` and its text.
fn opencode_items(folder: &Path) -> Vec<(String, OpencodeItem, String)> {
    let dot = folder.join(".opencode");
    let mut items = Vec::new();
    for path in opencode_files(folder) {
        let name = path.strip_prefix(folder).unwrap_or(&path).display().to_string();
        let text = std::fs::read(&path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        let inside = path.strip_prefix(&dot).ok();
        let top = inside
            .and_then(|rel| rel.components().next())
            .and_then(|part| part.as_os_str().to_str());
        let file = path.file_name().and_then(|file| file.to_str()).unwrap_or_default();
        let at_top = inside.is_none_or(|rel| rel.components().count() == 1);
        if at_top && (OPENCODE_FILES.contains(&file) || file == "package.json") {
            let Ok(Value::Object(mut fields)) = serde_json::from_str::<Value>(&text) else {
                items.push((name, OpencodeItem::Other, text));
                continue;
            };
            if file == "package.json"
                && let Some(Value::Object(dependencies)) = fields.get_mut("dependencies")
            {
                dependencies.remove(OPENCODE_PLUGIN_PACKAGE);
                if dependencies.is_empty() {
                    fields.remove("dependencies");
                }
            }
            for (key, value) in fields {
                items.push((name.clone(), OpencodeItem::Setting(key, value), String::new()));
            }
        } else if top.is_some_and(|top| OPENCODE_CODE.contains(&top)) {
            items.push((name, OpencodeItem::Code, text));
        } else if top.is_some_and(|top| OPENCODE_EXTRAS.contains(&top)) {
            items.push((name, OpencodeItem::Extra, text));
        } else {
            items.push((name, OpencodeItem::Other, text));
        }
    }
    items
}

/// Each thing OpenCode's project config in `folder` would turn on, with its full text, by the file it is in.
fn opencode_turned_on(folder: &Path) -> BTreeSet<(String, String)> {
    opencode_items(folder)
        .into_iter()
        .map(|(name, item, text)| match item {
            OpencodeItem::Setting(key, value) => (name, format!("{key} {value}")),
            OpencodeItem::Code | OpencodeItem::Extra | OpencodeItem::Other => (name, text),
        })
        .collect()
}
