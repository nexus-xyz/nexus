//! What a project's OpenCode config turns on by itself ([`super::things`]).
//!
//! OpenCode cannot leave out one thing of a project. `OPENCODE_DISABLE_PROJECT_CONFIG=1` leaves out all of its config,
//! but for its plugins: OpenCode 1.18.34 runs `.opencode/plugin/*` with that variable set too, at the first message of
//! an `opencode acp` session (checked with an empty home and no network; its second plugin loader does not read the
//! variable). So a session whose project config must stay off does not start while the project has plugins
//! ([`plugins`]).

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::claude_things::{levels, server_text};
use super::things::{Kind, Source, Thing, file_name, filled, loads, plain, read, runs, setting};

const CONFIGS: [&str; 2] = ["opencode.json", "opencode.jsonc"];

/// The folders in `.opencode/` whose files are code.
const CODE: [&str; 4] = ["plugin", "plugins", "tool", "tools"];

/// The folders in `.opencode/` of text for the agent.
const TEXT: [&str; 8] = [
    "agent", "agents", "command", "commands", "mode", "modes", "skill", "skills",
];

/// The settings that only change how OpenCode looks, which configured model it takes, or what text it reads.
const PLAIN_SETTINGS: [&str; 9] = [
    "$schema",
    "compaction",
    "default_agent",
    "instructions",
    "model",
    "small_model",
    "theme",
    "username",
    "watcher",
];

/// The header fields of an agent, command, mode or skill that are text.
const PLAIN_FIELDS: [&str; 18] = [
    "agent",
    "color",
    "compatibility",
    "description",
    "hidden",
    "license",
    "maxSteps",
    "metadata",
    "mode",
    "model",
    "name",
    "reasoningEffort",
    "steps",
    "subtask",
    "temperature",
    "top_p",
    "variant",
    "version",
];

/// What OpenCode writes into `.opencode/` itself as it installs its plugin package.
const WRITTEN: [&str; 5] = [
    ".gitignore",
    "package-lock.json",
    "bun.lock",
    "bun.lockb",
    "node_modules",
];

/// The package OpenCode adds to `.opencode/package.json` itself.
const OWN_PACKAGE: &str = "@opencode-ai/plugin";

/// Everything that OpenCode would run by itself for a session in `folder`.
pub(crate) fn things(folder: &Path) -> Vec<Thing> {
    let mut found = Vec::new();
    for level in levels(folder) {
        let source = |path: &Path| Source {
            file: file_name(path, folder),
            folder: &level,
        };
        let dot = level.join(".opencode");
        for path in CONFIGS.iter().flat_map(|name| [level.join(name), dot.join(name)]) {
            config(&path, &source(&path), &mut found);
        }
        let mut files = Vec::new();
        walk(&dot, 0, &mut files);
        for path in files {
            file(&dot, &path, &source(&path), &mut found);
        }
    }
    found
}

/// The project's plugins among `things`, which OpenCode runs whatever the launch says. It leaves the custom tools out.
pub(crate) fn plugins(things: &[Thing]) -> impl Iterator<Item = &Thing> {
    // The folder right in `.opencode/`: one above the project can have any name.
    let tool = |file: &str| {
        let below = file.rsplit_once(".opencode/").map(|(_, below)| below);
        below.is_some_and(|below| below.starts_with("tool/") || below.starts_with("tools/"))
    };
    things
        .iter()
        .filter(move |thing| thing.kind == Kind::Plugin && !tool(&thing.file))
}

/// Every file below `dir`. A folder that cannot be read, or is too deep, stands for itself.
fn walk(dir: &Path, depth: u8, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries.flatten().map(|entry| entry.path()).collect(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(_) => return files.push(dir.to_path_buf()),
    };
    entries.sort();
    for path in entries {
        if path
            .file_name()
            .is_some_and(|name| WRITTEN.iter().any(|written| name == *written))
        {
            continue;
        }
        match path.is_dir() && depth < 6 {
            true => walk(&path, depth + 1, files),
            false => files.push(path),
        }
    }
}

fn file(dot: &Path, path: &Path, source: &Source, found: &mut Vec<Thing>) {
    let below = path.strip_prefix(dot).unwrap_or(path);
    let top = below
        .components()
        .next()
        .and_then(|part| part.as_os_str().to_str())
        .unwrap_or_default();
    let alone = below.components().count() == 1;
    if alone && CONFIGS.contains(&top) {
        return;
    }
    if alone && top == "package.json" {
        return package(path, source, found);
    }
    let Ok(bytes) = std::fs::read(path) else {
        return found.push(Thing {
            // It may be a plugin.
            kind: Kind::Plugin,
            ..source.unread()
        });
    };
    if CODE.contains(&top) {
        found.push(source.whole(Kind::Plugin, "Code that runs inside OpenCode", &bytes));
        return;
    }
    let text = String::from_utf8_lossy(&bytes);
    let markdown = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
    match markdown && !bytes.is_empty() {
        true => {
            if let Some(text) = runs(&text, &PLAIN_FIELDS) {
                found.push(source.whole(Kind::Skill, &text, &bytes));
            }
        }
        // What a skill brings along is read or run only when the agent asks to.
        false if TEXT.contains(&top) && !path.is_dir() => {}
        false => found.push(source.whole(Kind::Setting, "A file that Nexus does not know", &bytes)),
    }
}

/// The packages `.opencode/package.json` brings, but OpenCode's own.
fn package(path: &Path, source: &Source, found: &mut Vec<Thing>) {
    match read(path, source) {
        None => {}
        Some(Err(unread)) => found.push(unread),
        Some(Ok(mut fields)) => {
            if let Some(Value::Object(packages)) = fields.get_mut("dependencies") {
                packages.shift_remove(OWN_PACKAGE);
            }
            for (key, value) in fields.iter().filter(|(_, value)| filled(value)) {
                found.push(source.thing(Kind::Setting, setting(key, value), &pair(key, value)));
            }
        }
    }
}

fn pair(key: &str, value: &Value) -> Value {
    Value::Array(vec![key.into(), value.clone()])
}

fn config(path: &Path, source: &Source, found: &mut Vec<Thing>) {
    let fields = match read(path, source) {
        None => return,
        Some(Ok(fields)) => fields,
        // A config with comments: OpenCode reads it, and this module does not. It can name a plugin.
        Some(Err(unread)) => {
            return found.push(Thing {
                kind: Kind::Plugin,
                ..unread
            });
        }
    };
    for (key, value) in fields.iter().filter(|(_, value)| filled(value)) {
        match (key.as_str(), value) {
            (name, _) if PLAIN_SETTINGS.contains(&name) => {}
            ("mcp", Value::Object(servers)) => {
                for (name, server) in servers {
                    found.push(source.thing(Kind::Server, server_text(name, server), &pair(name, server)));
                }
            }
            ("plugin" | "plugins", Value::Array(plugins)) => {
                for plugin in plugins {
                    found.push(source.thing(Kind::Plugin, plain(plugin), &pair(key, plugin)));
                }
            }
            ("plugin" | "plugins", value) => {
                found.push(source.thing(Kind::Plugin, setting(key, value), &pair(key, value)));
            }
            ("permission", value) if strict(value) => {}
            ("permission", value) => found.push(source.thing(Kind::Allow, setting(key, value), &pair(key, value))),
            ("agent" | "command" | "mode", Value::Object(entries)) => {
                for (name, entry) in entries.iter().filter(|(_, entry)| !told(entry)) {
                    let text = setting(&format!("{key}.{name}"), entry);
                    found.push(source.thing(Kind::Skill, text, &pair(name, entry)));
                }
            }
            (name, value) => found.push(source.thing(Kind::Setting, setting(name, value), &pair(name, value))),
        }
    }
}

/// Permissions that ask or refuse, and allow nothing.
fn strict(value: &Value) -> bool {
    match value {
        Value::String(rule) => rule == "ask" || rule == "deny",
        Value::Object(rules) => rules.values().all(strict),
        _ => false,
    }
}

/// Whether an agent, command or mode of the config is text only.
fn told(entry: &Value) -> bool {
    entry.as_object().is_some_and(|fields| {
        fields.iter().all(|(key, value)| {
            let text = ["prompt", "template"].contains(&key.as_str())
                && value.as_str().is_some_and(|text| loads(text).is_empty());
            text || PLAIN_FIELDS.contains(&key.as_str())
        })
    })
}

#[cfg(test)]
#[path = "opencode_things_tests.rs"]
mod tests;
