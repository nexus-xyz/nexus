//! A Claude Code session with some of the project's settings: all but the things that are off.
//!
//! Claude Code cannot leave out one hook of a project. So Nexus turns the project's settings off as a whole
//! (`--setting-sources user`) and hands over what is left itself. Checked against `claude` 2.1.354:
//!
//! - `--settings` takes the settings, and their hooks run with the same `$CLAUDE_PROJECT_DIR`.
//! - A second `--mcp-config` adds the servers of `.mcp.json`, beside Nexus's own.
//! - `--plugin-dir` takes the skills, subagents and slash commands, as a plugin with the name `nexus-project`. `/release`
//!   runs `/nexus-project:release`. A slash command from a plugin has no short name, but a skill has, so commands go in as skills.
//! - The instructions go in with Nexus's own, as in every limited session ([`super::project_instructions`]).
//!
//! In a worktree, what the project's folder does not have goes in as Nexus's own file that points to it
//! ([`super::clean_copies`]), unless the person allowed it, and a setting that is no thing stays out.
//!
//! What is lost until the person answers: the project's output styles, a skill's path to its own files, which its copy
//! names, and the hooks and servers of a plugin among the skills.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::claude_things::{Extra, PLAIN_SETTINGS, Places, Role, kept_servers, kept_settings};
use super::things::Thing;
use super::{Place, clean_copies};

/// The settings that a launch hands over: its arguments.
pub(super) fn args(place: Place) -> std::io::Result<Vec<String>> {
    let Place { folder, kept, .. } = place;
    let places = Places::of(folder);
    let mut on = |thing: Thing| !thing.is_off(place.answers);
    let mut settings = joined(kept_settings(&places, &mut on), folder);
    if folder != place.root {
        only_known(&mut settings, place);
    }
    let mut servers = kept_servers(&places, &mut on);
    for off in settings
        .get("disabledMcpjsonServers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        servers.shift_remove(off.as_str().unwrap_or_default());
    }
    empty(kept)?;
    let mut args = super::setting_sources(None);
    if !settings.is_empty() {
        args.extend(["--settings".into(), Value::Object(settings).to_string()]);
    }
    if !servers.is_empty() {
        let file = kept.join("mcp.json");
        write(&file, &json!({ "mcpServers": servers }).to_string())?;
        args.push(format!("--mcp-config={}", file.display()));
    }
    let known: Vec<(PathBuf, Option<Vec<u8>>)> = match folder == place.root {
        true => Vec::new(),
        false => Places::of(place.root)
            .extras()
            .into_iter()
            .map(|extra| (name(&extra), extra.text))
            .collect(),
    };
    // By their name: one in a closer folder replaces one of the same name further out.
    let mut files = BTreeMap::new();
    for extra in places.extras() {
        let whole = match extra.thing(&places) {
            Some(thing) => {
                if !on(thing) {
                    continue;
                }
                true
            }
            None => {
                folder == place.root
                    || known
                        .iter()
                        .any(|(at, text)| *at == name(&extra) && *text == extra.text)
            }
        };
        let text = match (&extra.text, whole) {
            (Some(text), true) => Some(copy(&extra, &String::from_utf8_lossy(text))),
            _ => clean_copies::pointer(&extra, &places),
        };
        files.extend(text.map(|text| (name(&extra), text)));
    }
    args.extend(plugin(kept, &files)?);
    Ok(args)
}

/// Leaves out what no thing stands for and the project's folder does not have: a plain setting, and an `ask` rule.
fn only_known(settings: &mut Map<String, Value>, place: Place) {
    let known = joined(kept_settings(&Places::of(place.root), &mut |_| true), place.folder);
    settings.retain(|key, value| !PLAIN_SETTINGS.contains(&key.as_str()) || known.get(key) == Some(value));
    let rules = |settings: &Map<String, Value>| settings.get("permissions")?.get("ask")?.as_array().cloned();
    let known = rules(&known).unwrap_or_default();
    let asks = settings.get_mut("permissions").and_then(|rules| rules.get_mut("ask"));
    if let Some(asks) = asks.and_then(Value::as_array_mut) {
        asks.retain(|rule| known.contains(rule));
    }
}

/// Removes what an earlier start of this session left in `kept`.
pub(super) fn empty(kept: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(kept) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The settings of all files as one: lists add up, and for the rest the strongest file wins, as in Claude Code.
fn joined(files: Vec<Map<String, Value>>, folder: &Path) -> Map<String, Value> {
    fn join(into: &mut Map<String, Value>, from: Map<String, Value>) {
        for (key, value) in from {
            match (into.get_mut(&key), value) {
                (Some(Value::Object(into)), Value::Object(from)) => join(into, from),
                (Some(Value::Array(into)), Value::Array(from)) => into.extend(from),
                (_, value) => {
                    into.insert(key, value);
                }
            }
        }
    }
    let mut all = Map::new();
    for file in files {
        join(&mut all, file);
    }
    for kind in ["allow", "ask", "deny"] {
        let rules = all.get_mut("permissions").and_then(|rules| rules.get_mut(kind));
        for rule in rules.and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(whole) = rule.as_str().and_then(|rule| whole_path(rule, folder)) {
                *rule = whole.into();
            }
        }
    }
    all
}

/// `Read(/src/**)` counts from the folder of the settings file, which is another one now.
fn whole_path(rule: &str, folder: &Path) -> Option<String> {
    let (tool, path) = rule.split_once('(')?;
    let path = path.strip_prefix('/').filter(|path| !path.starts_with('/'))?;
    let files = ["Read", "Edit", "Write", "MultiEdit", "NotebookEdit", "Glob", "Grep"].contains(&tool);
    let folder = folder.to_string_lossy().replace('\\', "/");
    files.then(|| format!("{tool}(//{}/{path}", folder.trim_start_matches('/')))
}

/// Writes `files` as a plugin in `kept`, and answers the arguments that load it. None for no files.
pub(super) fn plugin(kept: &Path, files: &BTreeMap<PathBuf, String>) -> std::io::Result<Vec<String>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let dir = kept.join("project");
    write(
        &dir.join(".claude-plugin/plugin.json"),
        r#"{"name":"nexus-project","version":"1.0.0"}"#,
    )?;
    for (path, text) in files {
        write(&dir.join(path), text)?;
    }
    Ok(vec!["--plugin-dir".into(), dir.display().to_string()])
}

/// Where the extra goes in the plugin.
pub(super) fn name(extra: &Extra) -> PathBuf {
    let below = extra.path.strip_prefix(&extra.root).unwrap_or(&extra.path);
    let name = match extra.role {
        Role::Skill => below.parent().unwrap_or(below).to_path_buf(),
        Role::Agent | Role::Command => below.with_extension(""),
    };
    let parts: Vec<_> = name.iter().map(|part| part.to_string_lossy()).collect();
    let name = parts.join("-");
    match extra.role {
        Role::Agent => Path::new("agents").join(format!("{name}.md")),
        Role::Skill | Role::Command => Path::new("skills").join(name).join("SKILL.md"),
    }
}

fn copy(extra: &Extra, text: &str) -> String {
    let real = extra.path.parent().unwrap_or(&extra.path).display().to_string();
    if extra.role != Role::Skill {
        return text.to_string();
    }
    let text = text.replace("${CLAUDE_SKILL_DIR}", &real);
    format!(
        "{}\n\nThe other files of this skill are in `{real}`.\n",
        text.trim_end()
    )
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // `.mcp.json` can hold a secret.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

#[cfg(test)]
#[path = "partial_tests.rs"]
mod tests;
