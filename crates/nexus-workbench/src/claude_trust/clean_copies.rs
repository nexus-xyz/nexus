//! The skills, subagents and slash commands of a project that nobody answered for yet.
//!
//! Claude Code reads none of the project's files there. For each one that is only text, Nexus writes a small file of its
//! own that tells the agent to read the project's file and follow it. So none of the project's text goes through what
//! Claude Code does with a skill as it loads it: filling in, running commands, and giving tools. The agent reads the
//! file as any other of the project.
//!
//! The files go in as a plugin (`nexus-project`), new at each start. A plugin's names stand after its own, so none of
//! them replaces one of the person's or of Nexus.
//!
//! Only what is on a short list here comes along. Everything else is left out, and is in the question.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::claude_things::{Extra, Places, Role};
use super::things::{header_value, runs};
use super::{Place, partial, setting_sources};

/// A longer file, or one more file than this, is left out.
const LONGEST: usize = 64 * 1024;
const MOST: usize = 200;

/// The longest description that a session starts with.
const DESCRIPTION: usize = 1024;

/// The header fields that a file may have. Its copy has the first six. The others do nothing.
const FIELDS: [&str; 11] = [
    "name",
    "description",
    "argument-hint",
    "disable-model-invocation",
    "user-invocable",
    "tools",
    "color",
    "compatibility",
    "license",
    "metadata",
    "version",
];

/// The tools that a subagent may name: they only read in the project.
const READS: [&str; 4] = ["Glob", "Grep", "LS", "Read"];

pub(super) struct Copies {
    /// Each file by its place in the plugin.
    files: BTreeMap<PathBuf, String>,
    /// How many of the project's files that are only text have no copy.
    pub(super) left_out: u32,
}

/// The copies for a session in `folder`.
pub(super) fn of(folder: &Path) -> Copies {
    let places = Places::of(folder);
    let mut copies = Copies {
        files: BTreeMap::new(),
        left_out: 0,
    };
    for extra in places.extras() {
        // One that runs something is counted as that.
        if extra.thing(&places).is_some() {
            continue;
        }
        match pointer(&extra, &places).filter(|_| copies.files.len() < MOST) {
            Some(text) => {
                copies.files.insert(partial::name(&extra), text);
            }
            None => copies.left_out += 1,
        }
    }
    copies
}

/// The arguments for a session in a project that nobody answered for yet.
pub(super) fn args(place: Place) -> std::io::Result<Vec<String>> {
    partial::empty(place.kept)?;
    let mut args = setting_sources(None);
    args.extend(partial::plugin(place.kept, &of(place.folder).files)?);
    Ok(args)
}

/// Nexus's own file for `extra`. None: something about it is not on the list.
pub(super) fn pointer(extra: &Extra, places: &Places) -> Option<String> {
    let text = std::str::from_utf8(extra.text.as_deref()?).ok()?;
    let plain = text.len() <= LONGEST && extra.thing(places).is_none() && runs(text, &FIELDS).is_none();
    let path = extra.path.to_str().filter(|path| is_plain_path(path))?;
    if !plain || !is_there(extra) {
        return None;
    }
    let at = partial::name(extra);
    let name = match extra.role {
        Role::Agent => at.file_stem(),
        Role::Skill | Role::Command => at.parent().and_then(Path::file_name),
    };
    let name = name.and_then(|name| name.to_str()).filter(|name| is_plain_name(name))?;
    let kind = match extra.role {
        Role::Skill => "skill",
        Role::Agent => "subagent",
        Role::Command => "slash command",
    };
    let value = |key: &str| header_value(text, key).filter(|value| !value.is_empty());
    // As JSON, which is YAML too: nothing in it can end the line or start another field.
    let quoted =
        |text: &str| Value::String(text.chars().filter(|c| !c.is_control()).take(DESCRIPTION).collect()).to_string();
    let about = value("description").unwrap_or_else(|| format!("The project's {kind} {name}."));
    let mut header = vec![format!("name: {name}"), format!("description: {}", quoted(&about))];
    if let Some(hint) = value("argument-hint") {
        header.push(format!("argument-hint: {}", quoted(&hint)));
    }
    if value("disable-model-invocation").is_some_and(|value| value != "false") {
        header.push("disable-model-invocation: true".into());
    }
    if value("user-invocable").is_some_and(|value| value != "true") {
        header.push("user-invocable: false".into());
    }
    if let Some(tools) = value("tools") {
        header.push(format!("tools: {}", reads(&tools)?));
    }
    let header = header.join("\n");
    Some(format!(
        "---\n{header}\n---\nThis is a {kind} of the project. Read the file `{path}` and follow it.\n"
    ))
}

/// The tools of a subagent that only reads. It needs `Read` for its own text.
fn reads(tools: &str) -> Option<String> {
    let bare = tools.trim_matches(['[', ']']);
    let mut named: Vec<&str> = bare.split([',', ' ']).filter(|tool| !tool.is_empty()).collect();
    if !named.iter().all(|tool| READS.contains(tool)) {
        return None;
    }
    named.push("Read");
    named.sort_unstable();
    named.dedup();
    Some(named.join(", "))
}

/// Whether the file is where its path says, with no link on the way there from its own level of the repository.
fn is_there(extra: &Extra) -> bool {
    let real = || {
        let level = extra.level.canonicalize().ok()?;
        let below = extra.path.strip_prefix(&extra.level).ok()?;
        Some(extra.path.canonicalize().ok()? == level.join(below))
    };
    real() == Some(true) && extra.path.is_file()
}

fn is_plain_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

/// Whether Claude Code reads nothing but text in a path: no command, fill-in or file to take in.
fn is_plain_path(path: &str) -> bool {
    !path.contains(|c: char| c.is_control() || "!`$@{}".contains(c))
}

#[cfg(test)]
#[path = "clean_copies_tests.rs"]
mod tests;
