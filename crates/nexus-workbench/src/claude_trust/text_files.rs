//! The skills, subagents and slash commands of a project whose settings are off, when they are only text.
//!
//! Claude Code cannot load a project's skills without its hooks and servers. So Nexus writes a small file of its own for
//! each one, which tells the agent to read the project's file and follow it. None of the project's text goes through what
//! Claude Code does with a skill as it loads it: filling in, running commands, and giving tools. The agent reads the file
//! as any other of the project, and each tool asks as it does in the rest of the session.
//!
//! The files go in as a plugin (`nexus-project`), new at each start. `/release` runs `/nexus-project:release`, and a name
//! of the person's own wins. A slash command goes in as a skill, as only a plugin's skills have the short name.
//!
//! What this module does not know is not text: a header field that is on no list here, a command that runs as the file
//! loads, a link that leads out of the project. Such a file is left out, and is in the question.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{EXTRAS, extra_files};

/// A longer file, or one more file than this, is left out.
const LONGEST: u64 = 64 * 1024;
const MOST: usize = 200;

/// The longest text of a header field that a session starts with.
const LONGEST_FIELD: usize = 1024;

/// Fields that Claude Code does nothing with, and `name`: Nexus names its file after the project's.
const NO_EFFECT: [&str; 6] = ["name", "color", "compatibility", "license", "metadata", "version"];

/// Fields with a text for the person or the agent.
const TEXTS: [&str; 3] = ["description", "argument-hint", "when_to_use"];

/// Fields with plain words. They choose a model or an agent, or take something away. `tools` is the most that a subagent
/// has, and gives it nothing unasked.
const WORDS: [&str; 9] = [
    "agent",
    "context",
    "disable-model-invocation",
    "disallowedTools",
    "effort",
    "maxTurns",
    "model",
    "tools",
    "user-invocable",
];

/// Nexus's own files for a project's text.
#[derive(Default)]
pub(super) struct TextFiles {
    /// Each file by its place in the plugin.
    files: BTreeMap<PathBuf, String>,
    /// How many of the project's skills, subagents and slash commands have none.
    pub(super) left_out: u32,
}

impl TextFiles {
    /// The files for a session in `folder`.
    pub(super) fn of(folder: &Path) -> Self {
        let mut all = Self::default();
        // Sorted: a skill comes after a slash command of the same name and wins, as in Claude Code.
        for path in extra_files(folder) {
            match pointer(folder, &path).filter(|_| all.files.len() < MOST) {
                Some((place, text)) => {
                    all.files.insert(place, text);
                }
                None => all.left_out += 1,
            }
        }
        all
    }

    /// Writes the files in `dir` in place of what an earlier start left there, and answers the arguments that load them.
    pub(super) fn write(&self, dir: &Path) -> std::io::Result<Vec<String>> {
        match std::fs::remove_dir_all(dir) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        if self.files.is_empty() {
            return Ok(Vec::new());
        }
        let manifest = (
            Path::new(".claude-plugin/plugin.json"),
            r#"{"name":"nexus-project","version":"1.0.0"}"#,
        );
        let files = self.files.iter().map(|(path, text)| (path.as_path(), text.as_str()));
        for (path, text) in files.chain([manifest]) {
            let path = dir.join(path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            // Never through something that came there meanwhile.
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            file.write_all(text.as_bytes())?;
        }
        Ok(vec!["--plugin-dir".into(), dir.display().to_string()])
    }
}

/// Whether the skill, subagent or slash command at `path` in `folder` only tells the agent something.
pub(super) fn is_text(folder: &Path, path: &Path) -> bool {
    pointer(folder, path).is_some()
}

/// Nexus's own file for the one at `path`: its place in the plugin, and its text. None: it is not only text.
fn pointer(folder: &Path, path: &Path) -> Option<(PathBuf, String)> {
    let dot = folder.join(".claude");
    let (kind, _) = EXTRAS.iter().find(|(kind, _)| path.starts_with(dot.join(kind)))?;
    let below = path.strip_prefix(dot.join(kind)).ok()?;
    let (named, what) = match *kind {
        "skills" => (below.parent()?.to_path_buf(), "skill"),
        "agents" => (below.with_extension(""), "subagent"),
        _ => (below.with_extension(""), "slash command"),
    };
    let parts: Vec<&str> = named.iter().map(|part| part.to_str()).collect::<Option<_>>()?;
    let name = parts.join("-");
    let shown = path.to_str().filter(|path| is_plain_path(path))?;
    if !is_plain_name(&name) || in_a_plugin(&dot.join(kind), path) || leads_out(folder, path) {
        return None;
    }
    if path.metadata().ok()?.len() > LONGEST {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    if runs_a_command(&text) {
        return None;
    }
    let fields = header(&text)?;
    let about = fields
        .iter()
        .find(|(key, value)| key == "description" && !value.is_empty());
    let about = about.map_or_else(|| format!("The project's {what} {name}."), |(_, about)| about.clone());
    let mut lines = vec![format!("name: {name}"), format!("description: {}", quoted(&about))];
    for (key, value) in &fields {
        if key == "description" || NO_EFFECT.contains(&key.as_str()) || value.is_empty() {
            continue;
        }
        let value = if TEXTS.contains(&key.as_str()) {
            quoted(value)
        } else {
            words(value)?
        };
        lines.push(format!("{key}: {value}"));
    }
    let place = match *kind {
        "agents" => Path::new("agents").join(format!("{name}.md")),
        _ => Path::new("skills").join(&name).join("SKILL.md"),
    };
    let lines = lines.join("\n");
    let text = format!("---\n{lines}\n---\nThis is a {what} of the project. Read the file `{shown}` and follow it.\n");
    Some((place, text))
}

/// A folder of skills can be a whole plugin, with hooks and servers of its own.
fn in_a_plugin(root: &Path, path: &Path) -> bool {
    let folders = path.ancestors().skip(1).take_while(|folder| folder.starts_with(root));
    folders.into_iter().any(|folder| folder.join(".claude-plugin").exists())
}

/// Whether a link on the way to `path` leads out of the project's `folder`.
fn leads_out(folder: &Path, path: &Path) -> bool {
    match (folder.canonicalize(), path.canonicalize()) {
        (Ok(folder), Ok(path)) => !path.starts_with(folder),
        _ => true,
    }
}

/// Whether Claude Code would run a command as it loads `text`: one in backticks after an exclamation mark, or a code
/// block that starts with one. It fills in variables first, so one between the two counts too.
fn runs_a_command(text: &str) -> bool {
    ["!`", "!$", "```!"].iter().any(|start| text.contains(start))
}

/// The fields above `text`, each value on one line. None: a field that is on no list here, or a header that does not read.
fn header(text: &str) -> Option<Vec<(String, String)>> {
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut lines = text.trim_start_matches('\u{feff}').trim_start().split(['\n', '\r']);
    match lines.next() {
        // A language after the dashes (`---js`) makes the header code.
        Some(first) if first.starts_with("---") => (first.trim_end() == "---").then_some(())?,
        _ => return Some(fields),
    }
    for line in lines {
        if line.trim_end() == "---" {
            for (_, value) in &mut fields {
                *value = one_line(value);
            }
            return Some(fields);
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        // A deeper line belongs to the field above it.
        if line.starts_with([' ', '\t']) || line.starts_with("- ") {
            let (_, value) = fields.last_mut()?;
            value.push(' ');
            value.push_str(line.trim());
            continue;
        }
        let (key, value) = line.split_once(':')?;
        let key = key.trim_end();
        let known = NO_EFFECT.contains(&key) || TEXTS.contains(&key) || WORDS.contains(&key);
        if !known || fields.iter().any(|(other, _)| other == key) {
            return None;
        }
        fields.push((key.into(), value.trim().into()));
    }
    None
}

/// A field's value without YAML's marks for a longer text, and without its quotes.
fn one_line(value: &str) -> String {
    let value = [">-", ">+", "|-", "|+", ">", "|"]
        .iter()
        .find_map(|mark| value.strip_prefix(mark).filter(|rest| rest.starts_with(' ')))
        .unwrap_or(value)
        .trim();
    let bare = ['"', '\'']
        .iter()
        .find_map(|quote| value.strip_prefix(*quote)?.strip_suffix(*quote));
    bare.unwrap_or(value).to_string()
}

/// `text` as JSON, which is YAML too: nothing in it can end the line or start another field.
fn quoted(text: &str) -> String {
    let plain = text.chars().filter(|c| !c.is_control());
    Value::String(plain.take(LONGEST_FIELD).collect()).to_string()
}

/// The words of a value or of a YAML list. None: one of them has more than letters, as the rule `Bash(rm:*)` has.
fn words(value: &str) -> Option<String> {
    let words: Vec<&str> = value
        .split([',', ' ', '[', ']'])
        .map(|word| word.trim_matches(['"', '\'']))
        .filter(|word| !word.is_empty() && *word != "-")
        .collect();
    let plain = |word: &&str| word.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (!words.is_empty() && words.iter().all(plain)).then(|| words.join(", "))
}

fn is_plain_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

/// Whether Claude Code reads nothing but text in a path: no command, fill-in or file to take in.
fn is_plain_path(path: &str) -> bool {
    !path.contains(|c: char| c.is_control() || "!`$@{}".contains(c))
}

#[cfg(test)]
#[path = "text_files_tests.rs"]
mod tests;
