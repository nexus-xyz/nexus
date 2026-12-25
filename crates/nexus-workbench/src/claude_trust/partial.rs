//! A Claude Code session with some of the project's settings: all but the things that are off.
//!
//! Claude Code cannot leave out one hook of a project. So Nexus turns the project's settings off as a whole
//! (`--setting-sources user`) and hands over what is left itself. Checked against `claude` 2.1.354:
//!
//! - `--settings` takes the settings, and their hooks run with the same `$CLAUDE_PROJECT_DIR`.
//! - A second `--mcp-config` adds the servers of `.mcp.json`, beside Nexus's own.
//! - `--plugin-dir` takes the skills, subagents and slash commands, as a plugin with the name `project`. `/release` runs
//!   `/project:release`. A slash command from a plugin has no short name, but a skill has, so commands go in as skills.
//! - The instructions go in with Nexus's own, as in every limited session ([`super::project_instructions`]).
//!
//! What is lost until the person answers: the project's output styles, a skill's path to its own files, which its copy
//! names, and the hooks and servers of a plugin among the skills.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::claude_things::{Extra, Places, Role, kept_servers, kept_settings};
use super::things::Thing;

/// The settings that a launch hands over: its arguments.
pub(super) fn args(folder: &Path, kept: &Path, answers: &BTreeMap<String, bool>) -> std::io::Result<Vec<String>> {
    let places = Places::of(folder);
    let mut on = |thing: Thing| !thing.is_off(answers);
    let settings = joined(kept_settings(&places, &mut on), folder);
    let mut servers = kept_servers(&places, &mut on);
    for off in settings
        .get("disabledMcpjsonServers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        servers.shift_remove(off.as_str().unwrap_or_default());
    }
    // An earlier start of this session made it.
    match std::fs::remove_dir_all(kept) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut args = super::setting_sources(None);
    if !settings.is_empty() {
        args.extend(["--settings".into(), Value::Object(settings).to_string()]);
    }
    if !servers.is_empty() {
        let file = kept.join("mcp.json");
        write(&file, &json!({ "mcpServers": servers }).to_string())?;
        args.push(format!("--mcp-config={}", file.display()));
    }
    let extras = places.extras();
    let extras = extras.iter().filter(|extra| extra.thing(&places).is_none_or(&mut on));
    if plugin(&kept.join("project"), extras)? {
        args.extend(["--plugin-dir".into(), kept.join("project").display().to_string()]);
    }
    Ok(args)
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

/// Writes the plugin with `extras`. Whether there is anything in it.
fn plugin<'a>(dir: &Path, extras: impl Iterator<Item = &'a Extra>) -> std::io::Result<bool> {
    // By their name: one in a closer folder replaces one of the same name further out.
    let mut files = BTreeMap::new();
    for extra in extras {
        if let Some(text) = &extra.text {
            files.insert(place(extra), copy(extra, &String::from_utf8_lossy(text)));
        }
    }
    if files.is_empty() {
        return Ok(false);
    }
    write(
        &dir.join(".claude-plugin/plugin.json"),
        r#"{"name":"project","version":"1.0.0"}"#,
    )?;
    for (path, text) in &files {
        write(&dir.join(path), text)?;
    }
    Ok(true)
}

/// Where the extra goes in the plugin.
fn place(extra: &Extra) -> PathBuf {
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
