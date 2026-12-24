//! What a project's settings turn on by itself, one [`Thing`] each: a hook, a server, a rule that lets something run
//! unasked. Text is no thing: skills, subagents, slash commands, instructions, ask and deny rules only tell the agent
//! something or hold it back.
//!
//! One walk serves two readers, so that they cannot disagree: the list of things, and a copy of the settings that leaves
//! some of them out. The walk shows each thing to `keep`; a thing it refuses is left out.
//!
//! What this module does not know, cannot read or cannot parse is a thing too. So a settings key that a new version of
//! an agent adds waits for the person, until it is on one of the lists of plain keys here.
//!
//! A thing's id says exactly what runs: its kind, its text, and the content of each file of the project that the text
//! names (`./setup.sh`). It does not follow such a file further: a script that calls another one, or `npm run x`, keeps
//! its id when that other file changes.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// What kind of thing it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A command that runs at a moment of the session.
    Hook,
    /// An MCP server, which starts with the session.
    Server,
    /// A rule that lets a tool or command run unasked, or a freer start mode.
    Allow,
    /// Code that runs inside the agent.
    Plugin,
    /// A skill, subagent or slash command that runs something as it loads, or lets something run unasked.
    Skill,
    /// Another setting: a variable, a command helper, or one that this version of Nexus does not know.
    Setting,
}

/// One thing that a project's settings turn on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thing {
    /// The digest of exactly what it runs. Empty for what cannot be read: nothing can allow that.
    pub id: String,
    pub kind: Kind,
    /// What the person reads: the command, the rule, or the setting with its value.
    pub text: String,
    /// The file it is in, from the session's folder.
    pub file: String,
    /// The files of the project that `text` names, from the folder it runs in.
    pub names: Vec<String>,
}

impl Thing {
    /// Whether it stays off with these `answers`.
    pub(crate) fn is_off(&self, answers: &BTreeMap<String, bool>) -> bool {
        self.id.is_empty() || answers.get(&self.id) != Some(&true)
    }

    /// Whether the person was not asked about it yet.
    pub(crate) fn is_new(&self, answers: &BTreeMap<String, bool>) -> bool {
        !answers.contains_key(&self.id)
    }
}

/// Decides about one thing. False leaves it out.
pub(crate) type Keep<'a> = dyn FnMut(Thing) -> bool + 'a;

/// Where a thing is found.
pub(crate) struct Source<'a> {
    /// The file's name for the person.
    pub file: String,
    /// The folder its commands run in.
    pub folder: &'a Path,
}

/// The name of the file at `path` for the person: from `folder`, else the whole path. With `/` on every system.
pub(crate) fn file_name(path: &Path, folder: &Path) -> String {
    let name = path.strip_prefix(folder).unwrap_or(path).display().to_string();
    if cfg!(windows) { name.replace('\\', "/") } else { name }
}

/// More of a text than this is no command to read in a question.
const SHOWN: usize = 2000;

/// `text` as the person can judge it. It says when it is cut, and it shows the characters that a screen hides or that
/// turn the order of the text: a command must not look like another one.
fn readable(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control() && !matches!(c, '\n' | '\t')
            || matches!(
                c,
                '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}'
            )
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{e0000}'..='\u{e0fff}')
    };
    let mut shown = String::new();
    for c in text.chars().take(SHOWN) {
        match hidden(c) {
            true => shown.extend(c.escape_unicode()),
            false => shown.push(c),
        }
    }
    let more = text.chars().skip(SHOWN).count();
    if more > 0 {
        shown.push_str(&format!(
            "\n… {more} more characters. Read the file before you allow it."
        ));
    }
    shown
}

impl Source<'_> {
    pub(crate) fn thing(&self, kind: Kind, text: impl Into<String>, exact: &Value) -> Thing {
        let mut names = Vec::new();
        named(exact, self.folder, &mut names);
        names.sort();
        names.dedup();
        let mut digest = Sha256::new();
        let mut part = |bytes: &[u8]| {
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        };
        part(format!("{kind:?}").as_bytes());
        part(exact.to_string().as_bytes());
        for name in &names {
            part(name.as_bytes());
            // One that cannot be read has an id of its own, which is not that of any content.
            match content(&self.folder.join(name)) {
                Some(content) => part(&content),
                None => part(b"unreadable"),
            }
        }
        Thing {
            id: digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect(),
            kind,
            text: readable(&text.into()),
            file: readable(&self.file),
            names,
        }
    }

    /// A file or folder that cannot be looked at.
    pub(crate) fn unread(&self) -> Thing {
        Thing {
            id: String::new(),
            kind: Kind::Setting,
            text: "Nexus cannot read this file or folder".into(),
            file: readable(&self.file),
            names: Vec::new(),
        }
    }

    /// The whole file as one thing: it does not read as settings.
    pub(crate) fn whole(&self, kind: Kind, text: &str, bytes: &[u8]) -> Thing {
        self.thing(kind, text, &Value::String(String::from_utf8_lossy(bytes).into_owned()))
    }
}

fn content(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 16 * 1024];
    loop {
        match file.read(&mut buffer).ok()? {
            0 => return Some(digest.finalize().to_vec()),
            count => digest.update(&buffer[..count]),
        }
    }
}

/// The files in `folder` that the texts of `value` name, as a shell would split them.
fn named(value: &Value, folder: &Path, names: &mut Vec<String>) {
    match value {
        Value::String(text) => names.extend(words(text).filter_map(|word| inside(&word, folder))),
        Value::Array(items) => items.iter().for_each(|item| named(item, folder, names)),
        Value::Object(fields) => fields.values().for_each(|field| named(field, folder, names)),
        _ => {}
    }
}

/// The words of `text`. Quotes join what they touch (`"$DIR"/x.sh`), and what is between two of them is a word too
/// (`"my hook.sh"`).
fn words(text: &str) -> impl Iterator<Item = String> {
    const QUOTES: [char; 2] = ['"', '\''];
    let plain = text.split(|c: char| c.is_whitespace() || "`;&|()<>=,".contains(c));
    plain
        .map(|word| word.replace(QUOTES, ""))
        .chain(text.split(QUOTES).map(String::from))
        .filter(|word| !word.is_empty())
}

/// `word` as a file of `folder`, by its path from there: `./x.sh`, `$CLAUDE_PROJECT_DIR/x.sh` and `x.sh` are one file.
fn inside(word: &str, folder: &Path) -> Option<String> {
    let word = [
        "$CLAUDE_PROJECT_DIR",
        "${CLAUDE_PROJECT_DIR}",
        "${CLAUDE_PROJECT_DIR:-.}",
    ]
    .iter()
    .find_map(|name| word.strip_prefix(name))
    .map_or(word, |rest| rest.trim_start_matches('/'));
    let path = Path::new(word);
    let path = path.strip_prefix(folder).unwrap_or(path);
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::Normal(part) => clean.push(part),
            Component::ParentDir if clean.pop() => {}
            _ => return None,
        }
    }
    (!clean.as_os_str().is_empty() && folder.join(&clean).is_file()).then(|| clean.to_string_lossy().into_owned())
}

/// A value that sets something: not null, and not an empty list, object or text.
pub(crate) fn filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
        Value::String(text) => !text.is_empty(),
        _ => true,
    }
}

/// A settings file: its fields, or the one thing it is when it does not read. None: there is no such file, or it is
/// blank.
pub(crate) fn read(path: &Path, source: &Source) -> Option<Result<Map<String, Value>, Thing>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        // The folder of the file is a file.
        Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => return None,
        Err(_) => return Some(Err(source.unread())),
    };
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return None;
    }
    Some(match serde_json::from_slice(&bytes) {
        Ok(Value::Object(fields)) => Ok(fields),
        _ => Err(source.whole(Kind::Setting, "Nexus cannot read these settings", &bytes)),
    })
}

/// One setting as the person reads it: `env.PATH: "/x"`.
pub(crate) fn setting(name: &str, value: &Value) -> String {
    format!("{name}: {value}")
}

/// A permission rule or a hook without its wrapping, where it is a plain text.
pub(crate) fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), String::from)
}

/// The Markdown files of `dir` that the agent loads, some folders deep, and what in it could not be looked at: each
/// path with its content, or None.
pub(crate) fn markdown(dir: &Path, only: Option<&str>) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    const DEPTH: u8 = 6;
    fn walk(dir: &Path, only: Option<&str>, depth: u8, found: &mut Vec<(PathBuf, Option<Vec<u8>>)>) {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => return found.push((dir.to_path_buf(), None)),
        };
        for entry in entries {
            let Ok(entry) = entry else {
                found.push((dir.to_path_buf(), None));
                continue;
            };
            let path = entry.path();
            if path.is_dir() {
                match depth < DEPTH {
                    true => walk(&path, only, depth + 1, found),
                    false => found.push((path, None)),
                }
                continue;
            }
            let wanted = match only {
                Some(name) => path.file_name().is_some_and(|file| file.eq_ignore_ascii_case(name)),
                None => path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md")),
            };
            if wanted {
                let text = std::fs::read(&path).ok();
                found.push((path, text));
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, only, 0, &mut found);
    found.sort();
    found
}

/// What makes a skill, subagent or slash command more than text, all of it: each field above its text that is not on
/// `plain_keys`, and each command that runs as it loads ([`loads`]). None: it is text.
pub(crate) fn runs(text: &str, plain_keys: &[&str]) -> Option<String> {
    let mut found = header(text, plain_keys);
    found.extend(loads(text));
    (!found.is_empty()).then(|| found.join("\n"))
}

/// The fields above `text` that are not on `plain_keys`.
fn header(text: &str, plain_keys: &[&str]) -> Vec<String> {
    let body = text.trim_start_matches('\u{feff}').trim_start();
    let mut lines = body.split(['\n', '\r']);
    let mut found = Vec::new();
    if !lines.next().is_some_and(|line| line.trim_end().starts_with("---")) {
        return found;
    }
    let mut keyed = false;
    for line in lines {
        if line.trim_end() == "---" {
            return found;
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        // A deeper line belongs to the key above it.
        if keyed && (line.starts_with([' ', '\t']) || line.starts_with("- ")) {
            continue;
        }
        let key = line.split_once(':').map(|(key, _)| key.trim_end());
        keyed = true;
        if !key.is_some_and(|key| plain_keys.contains(&key)) {
            found.push(field(line, body));
        }
    }
    // Nobody can say what the agent makes of it.
    found.push("a header that does not end".into());
    found
}

/// The commands in `text` that run as it loads, whole. Claude Code and OpenCode both write one with an exclamation mark
/// before a backtick, and Claude Code also as a code block that starts with one.
pub(crate) fn loads(text: &str) -> Vec<String> {
    const BLOCK: &str = "```!";
    let mut found = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let bare = without_variables(line);
        let block = bare.contains(BLOCK);
        if !block && !bare.contains("!`") {
            continue;
        }
        let (start, end) = if block { (BLOCK, "```") } else { ("!`", "`") };
        // Whether the last command that starts on the line, or an earlier line's, also ends on it.
        let ends = |line: &str| line.rsplit_once(start).map_or(line, |(_, rest)| rest).contains(end);
        let mut whole = vec![line.trim()];
        if !ends(&bare) {
            for line in lines.by_ref() {
                whole.push(line);
                if ends(&without_variables(line)) {
                    break;
                }
            }
        }
        found.push(whole.join("\n"));
    }
    found
}

/// `line` without what the agent fills in before it looks for commands: `!$ARGUMENTS`x`` runs `x` when there are none.
fn without_variables(line: &str) -> String {
    let mut parts = line.split('$');
    let mut bare = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let rest = part.strip_prefix('{').unwrap_or(part);
        let rest = rest.trim_start_matches(|c: char| c.is_alphanumeric() || "_-".contains(c));
        let rest = rest.strip_prefix('}').unwrap_or(rest);
        let index = rest.strip_prefix('[').and_then(|rest| rest.split_once(']'));
        bare.push_str(match index {
            Some((index, rest)) if index.chars().all(|c| c.is_ascii_digit()) => rest,
            _ => rest,
        });
    }
    bare
}

/// The field that starts at `line` of `text`, with the lines below it that belong to it.
fn field(line: &str, text: &str) -> String {
    let mut lines = text.split(['\n', '\r']).skip_while(|other| *other != line);
    let first = lines.next().unwrap_or(line);
    let rest = lines.take_while(|line| line.starts_with([' ', '\t']) || line.starts_with("- "));
    std::iter::once(first).chain(rest).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
#[path = "things_tests.rs"]
mod tests;
