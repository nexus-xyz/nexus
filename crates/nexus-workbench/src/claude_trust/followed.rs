//! Which files of the project a command runs, so that a changed script is another thing ([`super::things`]).
//!
//! A file that a command names is read as a shell would find it: from the folder the command runs in, with the usual ways
//! to say "the project's folder" ([`HERE`]). A command can also change folder, or build a name in a way that nothing here
//! can work out. Then every file of the repository whose path ends like a name in the command counts, and all of
//! `.claude/hooks`. Too many files ask once too often. A missed one would run unseen.

use std::cell::OnceCell;
use std::collections::{BTreeSet, VecDeque};
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::claude_things::levels;
use super::things::Kind;

/// The ways to write the top of the repository.
const TOP: [&str; 2] = ["$(git rev-parse --show-toplevel)", "`git rev-parse --show-toplevel`"];

/// The ways to write the folder of the project, the inner ones first.
const HERE: [&str; 11] = [
    "$(pwd)",
    "`pwd`",
    "${PWD}",
    "$PWD",
    "%CD%",
    "${CLAUDE_PROJECT_DIR:-.}",
    "${CLAUDE_PROJECT_DIR}",
    "$CLAUDE_PROJECT_DIR",
    "%CLAUDE_PROJECT_DIR%",
    "${env:CLAUDE_PROJECT_DIR}",
    "$env:CLAUDE_PROJECT_DIR",
];

/// What a script's name can end with. An interpreter also takes the name without it.
const SCRIPTS: [&str; 18] = [
    "sh", "bash", "zsh", "fish", "js", "cjs", "mjs", "ts", "cts", "mts", "py", "rb", "pl", "php", "ps1", "cmd", "bat",
    "exe",
];

/// What an interpreter runs when it gets a folder.
const STARTS: [&str; 5] = ["index.js", "index.cjs", "index.mjs", "index.ts", "__main__.py"];

/// The programs that run the file they get.
const INTERPRETERS: [&str; 22] = [
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "node",
    "bun",
    "deno",
    "tsx",
    "ts-node",
    "python",
    "python3",
    "py",
    "ruby",
    "perl",
    "php",
    "pwsh",
    "powershell",
    "source",
    ".",
    "exec",
    "call",
];

/// The words that make a later name count from another folder.
const MOVES: [&str; 11] = [
    "cd",
    "chdir",
    "pushd",
    "popd",
    "set-location",
    "push-location",
    "sl",
    "-C",
    "--cwd",
    "--prefix",
    "--directory",
];

/// The most files of a repository that are looked at, those nearest to its top first.
const MOST: usize = 50_000;

/// The files of the repository, listed once and only when something asks.
#[derive(Default)]
pub(crate) struct Listing(OnceCell<Vec<String>>);

/// The names of the files in the repository that a thing runs, from `folder`: those that `exact` names, and those that
/// the `commands` may run.
pub(super) fn names(
    kind: Kind,
    exact: &Value,
    commands: &[String],
    folder: &Path,
    files: &Listing,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    texts(exact, &mut |text| {
        names.extend(
            words(&from_here(text, folder))
                .into_iter()
                .filter_map(|word| inside(&word.text, folder)),
        );
    });
    for command in commands {
        let command = from_here(command, folder);
        let words = words(&command);
        names.extend(words.iter().filter_map(|word| inside(&word.text, folder)));
        let lost = |word: &Word| {
            MOVES.contains(&word.text.as_str())
                || MOVES.contains(&word.text.to_ascii_lowercase().as_str())
                || (is_path(&word.text) && !elsewhere(&word.text, folder) && inside(&word.text, folder).is_none())
        };
        if !command.contains(['$', '`', '%']) && !words.iter().any(lost) {
            continue;
        }
        let files = files.0.get_or_init(|| list(folder));
        // A rule names what may run. It runs nothing itself.
        if kind != Kind::Allow {
            names.extend(files.iter().filter(|file| is_hook(file)).cloned());
        }
        for end in words.iter().filter_map(end) {
            names.extend(ending(files, &end).cloned());
        }
    }
    names
}

/// The commands that a shell has built in, so that no file of the folder can stand in for them.
const BUILT_IN: [&str; 2] = ["echo", "exit"];

/// The programs that only read or print. A shell on Windows can take one of the same name from the folder it is in.
const READS: [&str; 9] = ["cat", "date", "head", "ls", "printf", "pwd", "sleep", "tail", "wc"];

/// The rules of Claude Code's own tools that start no command.
const NO_COMMAND: [&str; 9] = [
    "Read",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "Glob",
    "Grep",
    "WebFetch",
    "WebSearch",
];

/// Whether `exact` alone says all that the thing runs. A program can run other files of the project (`npm run x`), and so
/// can a script. So this knows the few that do not, and says no to everything else.
pub(super) fn covers_all(kind: Kind, exact: &Value) -> bool {
    match (kind, exact.as_array().map(Vec::as_slice)) {
        (Kind::Allow, Some([Value::String(name), Value::String(rule)])) => match name.as_str() {
            "permissions.allow" => {
                let (tool, content) = rule.split_once('(').unwrap_or((rule, ""));
                let content = content.strip_suffix(')').unwrap_or(content);
                NO_COMMAND.contains(&tool) || (tool == "Bash" && only_prints(content))
            }
            "permissions.additionalDirectories" => true,
            _ => false,
        },
        (Kind::Hook, Some([_, _, Value::Object(hook)])) => {
            let known = ["command", "timeout", "type"];
            let command = hook.get("command").and_then(Value::as_str);
            hook.get("type").is_none_or(|kind| kind == "command")
                && hook.keys().all(|key| known.contains(&key.as_str()))
                && command.is_some_and(only_prints)
        }
        (Kind::Server, Some([_, Value::Object(server)])) => {
            let known = ["headers", "type", "url"];
            server.get("url").is_some_and(Value::is_string) && server.keys().all(|key| known.contains(&key.as_str()))
        }
        _ => false,
    }
}

/// Whether each command in the line is one of [`BUILT_IN`] or [`READS`], with nothing that a shell works out itself.
fn only_prints(line: &str) -> bool {
    let line = line.strip_suffix(":*").unwrap_or(line);
    let program = |part: &str| {
        let first = part.split_whitespace().next().unwrap_or_default();
        BUILT_IN.contains(&first) || (cfg!(not(windows)) && READS.contains(&first))
    };
    !line.contains(|c: char| "$`%(){}<>^\\".contains(c))
        && line
            .split([';', '|', '&', '\n', '\r'])
            .filter(|part| !part.is_empty())
            .all(program)
        && !line.trim().is_empty()
}

/// The command lines in `value`: each text, and the texts of a list or of a server's fields as the one line they are.
pub(super) fn commands(value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    collect(value, &mut found);
    return found;

    fn collect(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::String(text) => found.push(text.clone()),
            Value::Array(items) => {
                items.iter().for_each(|item| collect(item, found));
                if let Some(line) = line(items.iter()) {
                    found.push(line);
                }
            }
            Value::Object(fields) => {
                // These say when a hook runs and what kind it is.
                let says = |key: &String| !["matcher", "statusMessage", "type"].contains(&key.as_str());
                fields
                    .iter()
                    .filter(|(key, _)| says(key))
                    .for_each(|(_, field)| collect(field, found));
                let args = fields.get("args").and_then(Value::as_array).into_iter().flatten();
                let whole = match fields.get("command") {
                    Some(Value::Array(command)) => line(command.iter().chain(args)),
                    Some(command) => line([command].into_iter().chain(args)),
                    None => None,
                };
                let moved = ["cwd", "directory", "workdir"]
                    .iter()
                    .find_map(|key| fields.get(*key)?.as_str());
                found.extend(whole.map(|whole| match moved {
                    Some(folder) => format!("cd {folder} && {whole}"),
                    None => whole,
                }));
            }
            _ => {}
        }
    }

    fn line<'a>(items: impl Iterator<Item = &'a Value>) -> Option<String> {
        items
            .map(Value::as_str)
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join(" "))
    }
}

fn texts(value: &Value, each: &mut dyn FnMut(&str)) {
    match value {
        Value::String(text) => each(text),
        Value::Array(items) => items.iter().for_each(|item| texts(item, each)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, each)),
        _ => {}
    }
}

/// `text` with a `.` for each way to write `folder`, where it runs.
fn from_here(text: &str, folder: &Path) -> String {
    let mut text = text.to_string();
    if levels(folder).len() == 1 {
        text = TOP.iter().fold(text, |text, top| text.replace(top, "."));
    }
    for here in HERE {
        text = text.replace(here, ".");
    }
    // What is left around one of them, as in `${CLAUDE_PROJECT_DIR:-$PWD}`.
    text.replace("${CLAUDE_PROJECT_DIR:-.}", ".")
}

struct Word {
    text: String,
    /// It comes right after a program that runs the file it gets.
    runs: bool,
}

/// The words of `text`. Quotes join what they touch (`"$DIR"/x.sh`), and what is between two of them is a word too
/// (`"my hook.sh"`).
fn words(text: &str) -> Vec<Word> {
    const QUOTES: [char; 2] = ['"', '\''];
    let mut found = Vec::new();
    let mut runs = false;
    let mut module = false;
    for word in text.split(|c: char| c.is_whitespace() || "`;&|()<>=,{}".contains(c)) {
        let word = word.replace(QUOTES, "");
        if word.is_empty() {
            continue;
        }
        let program = word.rsplit(['/', '\\']).next().unwrap_or_default().to_ascii_lowercase();
        let program = program.strip_suffix(".exe").unwrap_or(&program);
        let flag = word.starts_with('-');
        // `python -m tools.check` runs `tools/check.py`.
        let text = if module { word.replace('.', "/") } else { word.clone() };
        found.push(Word {
            text,
            runs: runs || module,
        });
        module = runs && word == "-m";
        runs = INTERPRETERS.contains(&program) || (runs && flag && !module);
    }
    let quoted = text.split(QUOTES).filter(|word| !word.is_empty());
    found.extend(quoted.map(|word| Word {
        text: word.into(),
        runs: false,
    }));
    found
}

/// `word` as a file of `folder`, by its path from there: `./x.sh`, `sub/../x.sh` and `x.sh` are one file. Also the script
/// that an interpreter takes for a name without its ending, or for a folder.
fn inside(word: &str, folder: &Path) -> Option<String> {
    let found = |word: &str| {
        let path = Path::new(word);
        let path = path.strip_prefix(folder).unwrap_or(path);
        let mut clean: Vec<String> = Vec::new();
        for part in path.components() {
            match part {
                Component::CurDir => {}
                Component::Normal(part) => clean.push(part.to_string_lossy().into_owned()),
                Component::ParentDir if clean.pop().is_some() => {}
                _ => return None,
            }
        }
        let name = (!clean.is_empty()).then(|| clean.join("/"))?;
        let there = |name: &String| folder.join(name).is_file();
        let ended = SCRIPTS.iter().map(|end| format!("{name}.{end}"));
        let started = STARTS.iter().map(|start| format!("{name}/{start}"));
        std::iter::once(name.clone()).chain(ended).chain(started).find(there)
    };
    found(word).or_else(|| word.contains('\\').then(|| found(&word.replace('\\', "/")))?)
}

fn is_script(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|(_, end)| end);
    end.is_some_and(|end| SCRIPTS.iter().any(|script| end.eq_ignore_ascii_case(script)))
}

fn is_path(word: &str) -> bool {
    // `@scope/name` is a package.
    !word.starts_with(['-', '@'])
        && !word.contains(char::is_whitespace)
        && (word.contains(['/', '\\']) || is_script(word))
}

/// An address, or a place outside the repository of `folder`.
fn elsewhere(word: &str, folder: &Path) -> bool {
    let top = levels(folder).pop().unwrap_or_else(|| folder.to_path_buf());
    let path = Path::new(word);
    word.contains("://") || word.starts_with('~') || (path.is_absolute() && !path.starts_with(top))
}

/// The last parts of the path in `word`, up to one that says nothing: `h/x.sh` of `$DIR/../h/x.sh`.
fn end(word: &Word) -> Option<String> {
    let says = |part: &&str| ![".", "..", ""].contains(part) && !part.contains(|c: char| "$%*?[]~:!\"'".contains(c));
    let mut parts: Vec<&str> = word
        .text
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .take_while(says)
        .collect();
    parts.reverse();
    let named = !parts.is_empty() && !word.text.starts_with(['-', '@']);
    (named && (word.runs || is_path(&word.text))).then(|| parts.join("/"))
}

/// The `files` whose path ends with `end`, else with its last part.
fn ending<'a>(files: &'a [String], end: &str) -> impl Iterator<Item = &'a String> + use<'a> {
    let matching = |end: &str| -> Vec<&'a String> {
        let ends: Vec<String> = std::iter::once(end.to_string())
            .chain(SCRIPTS.iter().map(|script| format!("{end}.{script}")))
            .chain(STARTS.iter().map(|start| format!("{end}/{start}")))
            .map(|end| format!("/{}", end.to_ascii_lowercase()))
            .collect();
        let is_one = |file: &&String| {
            let file = format!("/{}", file.to_ascii_lowercase());
            ends.iter().any(|end| file.ends_with(end))
        };
        files.iter().filter(is_one).collect()
    };
    let mut found = matching(end);
    if let (true, Some((_, last))) = (found.is_empty(), end.rsplit_once('/')) {
        found = matching(last);
    }
    found.into_iter()
}

fn is_hook(file: &str) -> bool {
    format!("/{file}").contains("/.claude/hooks/")
}

/// The files of the repository that `folder` is in, by their path from `folder`.
fn list(folder: &Path) -> Vec<String> {
    let levels = levels(folder);
    let mut files = Vec::new();
    // The folder itself first: a large repository around it must not use up the count.
    for (up, level) in levels.iter().enumerate() {
        let before = "../".repeat(up);
        let below = up.checked_sub(1).and_then(|last| levels.get(last));
        let mut folders = VecDeque::from([level.clone()]);
        while let Some(dir) = folders.pop_front() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            entries.sort();
            for path in entries {
                if files.len() >= MOST {
                    return files;
                }
                let skip = path
                    .file_name()
                    .is_some_and(|name| name == ".git" || name == "node_modules");
                if skip || below == Some(&path) {
                    continue;
                }
                match path.symlink_metadata() {
                    Ok(meta) if meta.is_dir() => folders.push_back(path),
                    _ => {
                        let name = path
                            .strip_prefix(level)
                            .unwrap_or(&path)
                            .to_string_lossy()
                            .replace('\\', "/");
                        files.push(format!("{before}{name}"));
                    }
                }
            }
        }
    }
    files
}

#[cfg(test)]
#[path = "followed_tests.rs"]
mod tests;
