//! What a project's OpenCode config turns on by itself ([`super::things`]).
//!
//! OpenCode cannot leave out one thing of a project. `OPENCODE_DISABLE_PROJECT_CONFIG=1` leaves out all of its config,
//! but not its plugins (1.18.34). So a session whose project config must stay off does not start while the project has
//! plugins ([`plugins`]).

use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::claude_things::{levels, server_text};
use super::things::{Kind, Source, Thing, exactly, file_name, filled, loads, plain, read, runs, setting};

const CONFIGS: [&str; 2] = ["opencode.json", "opencode.jsonc"];

/// The folders in `.opencode/` whose files are code.
const CODE: [&str; 4] = ["plugin", "plugins", "tool", "tools"];

/// The folders in `.opencode/` of text for the agent.
const TEXT: [&str; 8] = [
    "agent", "agents", "command", "commands", "mode", "modes", "skill", "skills",
];

/// The settings that no repository can use to delete, send, spend, weaken a question or change something outside the
/// project. Each key says why it is here. Every other one is a thing, and `instructions` has a rule of its own
/// ([`stays_inside`]).
const PLAIN_SETTINGS: [&str; 3] = [
    // An editor reads it.
    "$schema", // The colors of the screen.
    "theme",   // The name beside the person's messages.
    "username",
];

/// The header fields of an agent, command, mode or skill that give it nothing that its text could not ask for. `model`
/// is none of them: it can send the session to another provider.
const PLAIN_FIELDS: [&str; 14] = [
    // How a person or an agent finds it and calls it.
    "description",
    "hidden",
    "mode",
    "name",
    // They only limit how long it works.
    "maxSteps",
    "steps",
    // It runs in a session below this one, with the same rules.
    "subtask",
    // How the model picks its words.
    "temperature",
    "top_p",
    // OpenCode does not act on them.
    "color",
    "compatibility",
    "license",
    "metadata",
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
        let source = |path: &Path| Source::new(file_name(path, folder), &level);
        let dot = level.join(".opencode");
        for path in CONFIGS.iter().flat_map(|name| [level.join(name), dot.join(name)]) {
            config(&path, folder, &source(&path), &mut found);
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
        // Only right in `.opencode/`: OpenCode reads an agent or a skill below a folder with one of these names.
        if depth == 0
            && path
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
    // A disk may take `Plugin` for `plugin`.
    if CODE.iter().any(|code| top.eq_ignore_ascii_case(code)) {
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
            // A version only: `file:` or `npm:` names another package.
            let version = |value: &Value| {
                let text = value.as_str().unwrap_or_default();
                !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "^~.-+*".contains(c))
            };
            if let Some(Value::Object(packages)) = fields.get_mut("dependencies")
                && packages.get(OWN_PACKAGE).is_some_and(version)
            {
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

/// OpenCode fills these in before it reads a config: a variable, and the content of a file.
const FILLS: [&str; 2] = ["{env:", "{file:"];

fn fills_in(value: &Value) -> bool {
    let text = value.to_string();
    FILLS.iter().any(|fill| text.contains(fill))
}

/// Whether each `{env:x}` and `{file:x}` in a config's text ends in the text it starts in. OpenCode replaces them before
/// it reads the config, so one that goes further makes another config of it than the one read here.
fn fills_in_place(text: &str) -> bool {
    FILLS.iter().all(|fill| {
        text.split(fill).skip(1).all(|rest| {
            rest.split_once('}')
                .is_some_and(|(name, _)| !name.contains(['"', '\n', '\\', '{']))
        })
    })
}

/// The files whose content `text` takes in, as the person reads them, and by their path from `level` for those in it.
fn files_in(text: &str, path: &Path, level: &Path) -> (Vec<String>, Vec<String>) {
    let mut files: Vec<String> = text
        .split("{file:")
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name.to_string())
        .collect();
    files.sort();
    files.dedup();
    let dir = path.parent().unwrap_or(level);
    let from_level = |name: &String| {
        let mut clean = PathBuf::new();
        for part in dir.join(name).components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    clean.pop();
                }
                part => clean.push(part),
            }
        }
        let below = clean
            .strip_prefix(level)
            .map(|below| below.to_string_lossy().replace('\\', "/"));
        // One in another place is named by its whole path. Only the person's own files are there.
        below.unwrap_or_else(|_| clean.to_string_lossy().into_owned())
    };
    let names = files
        .iter()
        .filter(|name| !name.starts_with("~/"))
        .map(from_level)
        .collect();
    (files, names)
}

/// Whether OpenCode finds the instructions file `entry` in the repository of `folder` only. It looks for a path in the
/// folder and each one above it, up to the top of the repository, and up to the top of the disk when there is none.
fn stays_inside(entry: &Value, folder: &Path) -> bool {
    let Some(entry) = entry.as_str() else {
        return false;
    };
    let levels = levels(folder);
    let Some(top) = levels.last().filter(|top| top.join(".git").symlink_metadata().is_ok()) else {
        return false;
    };
    let path = Path::new(entry);
    let below = path
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if !below || entry.contains([':', '~', '$', '\\']) {
        return false;
    }
    let real = |path: &Path| {
        path.canonicalize()
            .is_ok_and(|path| top.canonicalize().is_ok_and(|top| path.starts_with(top)))
    };
    let is_pattern = |part: &Component| {
        part.as_os_str()
            .to_string_lossy()
            .contains(['*', '?', '[', '{', '(', '!'])
    };
    let start: PathBuf = path.components().take_while(|part| !is_pattern(part)).collect();
    levels.iter().all(|level| {
        let start = level.join(&start);
        // One that is not there names nothing.
        start.symlink_metadata().is_err() || (real(&start) && (start.is_file() || !links_out(&start, 0, &real)))
    })
}

/// Whether a link somewhere below `dir` leads to a place that is not `real`ly inside, or cannot be followed.
fn links_out(dir: &Path, depth: u8, real: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_symlink() => !real(&path),
            Ok(kind) if kind.is_dir() && entry.file_name() != ".git" && entry.file_name() != "node_modules" => {
                depth >= 12 || links_out(&path, depth + 1, real)
            }
            Ok(_) => false,
            Err(_) => true,
        }
    })
}

fn config(path: &Path, folder: &Path, source: &Source, found: &mut Vec<Thing>) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    // One that takes in a file is another one when that file changes.
    let filled_in = |kind: Kind, shown: &str, exact: &Value| {
        let (files, names) = files_in(&plain(exact), path, source.folder);
        let shown = match files.is_empty() {
            true => shown.to_string(),
            false => format!("{shown}\nIt takes in the content of {}.", files.join(", ")),
        };
        source.with(kind, &shown, exact, &super::followed::commands(exact), names)
    };
    let whole = |shown: &str| {
        let (files, names) = files_in(&text, path, source.folder);
        let takes = (!files.is_empty()).then(|| format!(". It takes in the content of {}", files.join(", ")));
        let shown = format!("{shown}{}", takes.unwrap_or_default());
        // It can name a plugin.
        source.with(Kind::Plugin, &shown, &exactly(text.as_bytes()), &[], names)
    };
    let fields = match read(path, source) {
        None => return,
        Some(Ok(_)) if !fills_in_place(&text) => return found.push(whole("Nexus cannot check these settings")),
        Some(Ok(fields)) => fields,
        Some(Err(unread)) if unread.id.is_empty() => {
            return found.push(Thing {
                kind: Kind::Plugin,
                ..unread
            });
        }
        // A config with comments: OpenCode reads it, and this module does not.
        Some(Err(unread)) => return found.push(whole(&unread.text)),
    };
    for (key, value) in fields.iter().filter(|(_, value)| filled(value)) {
        let mut add = |kind: Kind, shown: String, exact: Value| found.push(filled_in(kind, &shown, &exact));
        match (key.as_str(), value) {
            (name, value) if PLAIN_SETTINGS.contains(&name) && !fills_in(value) => {}
            ("instructions", Value::Array(entries)) => {
                for entry in entries
                    .iter()
                    .filter(|entry| !stays_inside(entry, folder) || fills_in(entry))
                {
                    add(Kind::Setting, setting(key, entry), pair(key, entry));
                }
            }
            ("mcp", Value::Object(servers)) => {
                for (name, server) in servers {
                    add(Kind::Server, server_text(name, server), pair(name, server));
                }
            }
            ("plugin" | "plugins", Value::Array(plugins)) => {
                for plugin in plugins {
                    add(Kind::Plugin, plain(plugin), pair(key, plugin));
                }
            }
            ("plugin" | "plugins", value) => add(Kind::Plugin, setting(key, value), pair(key, value)),
            ("permission", value) if refuses(value) => {}
            ("permission", value) => add(Kind::Allow, setting(key, value), pair(key, value)),
            ("agent" | "command" | "mode", Value::Object(entries)) => {
                for (name, entry) in entries.iter().filter(|(_, entry)| !told(entry)) {
                    add(Kind::Skill, setting(&format!("{key}.{name}"), entry), pair(name, entry));
                }
            }
            (name, value) => add(Kind::Setting, setting(name, value), pair(name, value)),
        }
    }
}

/// Permissions that refuse a whole tool, or everything. An `ask` replaces what the person's own config says, which can
/// be a `deny`. So does a list of patterns for one tool, whatever is in it (1.18.34).
fn refuses(value: &Value) -> bool {
    let deny = |value: &Value| value == "deny";
    deny(value) || value.as_object().is_some_and(|tools| tools.values().all(deny))
}

/// Whether an agent, command or mode of the config is text only.
fn told(entry: &Value) -> bool {
    !fills_in(entry)
        && entry.as_object().is_some_and(|fields| {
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
