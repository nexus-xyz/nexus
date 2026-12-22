//! The fake engine's folder for one session: files, links and a small git. It holds no real files.
//!
//! Its git has one branch at a time, no remote, and compares every `against` with the last commit. A diff is one hunk
//! from the first changed line to the last, which is what git writes for one run of changes.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::conformance::{FileGit, SetupWorkspace};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::wire::Bytes;
use nexus_protocol::workspace::{
    ChangeStatus, ChangedFile, DiffTotal, Encoding, EntryKind, FileEntry, FileMatch, GitAction, Hunk,
    ReadSessionFileAnswer, SearchBy,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

type Answer<T> = Result<T, ErrorObject>;

/// Links followed for one path, before the path counts as a loop.
const LINKS: usize = 40;
/// The unchanged lines around a hunk.
const AROUND: usize = 3;

/// Who asks. A guest is a person the session is shared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    Owner,
    Guest,
}

#[derive(Debug, Clone, Default)]
struct File {
    /// Absent: deleted.
    now: Option<Vec<u8>>,
    /// What the last commit holds. Absent: git does not track it.
    was: Option<Vec<u8>>,
    ignored: bool,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    repository: bool,
    files: BTreeMap<String, File>,
    links: BTreeMap<String, String>,
    branch: String,
    branches: Vec<String>,
    commits: Vec<Value>,
}

impl Workspace {
    pub fn new(setup: &SetupWorkspace, at: &str) -> Self {
        let files = setup.files.iter().map(|(path, file)| {
            let bytes = file.base64.as_ref().and_then(|data| STANDARD.decode(data).ok());
            let now = bytes.or_else(|| file.text.clone().map(String::into_bytes));
            let was = match (file.git, &file.was) {
                (FileGit::Tracked, Some(was)) => Some(was.clone().into_bytes()),
                (FileGit::Tracked, None) => now.clone(),
                _ => None,
            };
            let ignored = file.git == FileGit::Ignored;
            (path.clone(), File { now, was, ignored })
        });
        Workspace {
            repository: setup.repository,
            files: files.collect(),
            links: setup.links.clone(),
            branch: "main".into(),
            branches: vec!["main".into()],
            commits: vec![commit(1, "Start", at)],
        }
    }

    /// The path a request means, with its links followed. A path that leaves the folder at any point is refused.
    fn resolve(&self, path: &str) -> Answer<String> {
        let outside = || {
            refuse(
                "path_outside_session",
                format!("{path} is outside the session's folder."),
                "path",
            )
        };
        if path.starts_with('/') {
            return Err(outside());
        }
        let mut at: Vec<String> = Vec::new();
        let mut rest: Vec<String> = parts(path);
        let mut links = 0;
        while let Some(part) = rest.pop() {
            if part == ".." {
                at.pop().ok_or_else(outside)?;
                continue;
            }
            at.push(part);
            if let Some(target) = self.links.get(&at.join("/")) {
                links += 1;
                if links > LINKS || target.starts_with('/') {
                    return Err(outside());
                }
                at.pop();
                rest.extend(parts(target));
            }
        }
        Ok(at.join("/"))
    }

    /// Whether this reader may read the file at a resolved path. A guest gets tracked files, and untracked files that git does not ignore.
    fn readable(&self, path: &str, reader: Reader) -> bool {
        reader == Reader::Owner
            || (self.repository && !in_git(path) && !self.files.get(path).is_some_and(|file| file.ignored))
    }

    /// The files that exist now and that the reader may read.
    fn visible(&self, reader: Reader) -> impl Iterator<Item = (&String, &[u8], &File)> {
        self.files
            .iter()
            .filter(move |(path, _)| self.readable(path, reader))
            .filter_map(|(path, file)| Some((path, file.now.as_deref()?, file)))
    }

    fn is_folder(&self, path: &str) -> bool {
        let inside = |other: &String| within(other, path).is_some();
        path.is_empty()
            || self.links.keys().any(inside)
            || self
                .files
                .iter()
                .any(|(other, file)| file.now.is_some() && inside(other))
    }

    fn folder(&self, path: &str) -> Answer<String> {
        let folder = self.resolve(path)?;
        if self.files.get(&folder).is_some_and(|file| file.now.is_some()) {
            return Err(refuse("invalid_request", format!("{path} is a file."), "path"));
        }
        if !self.is_folder(&folder) {
            return Err(missing(path));
        }
        Ok(folder)
    }

    pub fn list(&self, path: &str, reader: Reader) -> Answer<Vec<FileEntry>> {
        let folder = match self.folder(path) {
            // With no repository a guest learns nothing, not even which folders exist.
            Err(error) if error.code == "path_outside_session" || self.repository || reader == Reader::Owner => {
                return Err(error);
            }
            Err(_) => return Ok(Vec::new()),
            Ok(folder) => folder,
        };
        let mut entries: BTreeMap<String, FileEntry> = BTreeMap::new();
        for (file, bytes, state) in self.visible(reader) {
            let Some(rest) = within(file, &folder) else { continue };
            let (name, inside) = rest.split_once('/').map_or((rest, false), |(name, _)| (name, true));
            let entry = entries.entry(name.to_owned()).or_insert_with(|| FileEntry {
                name: name.to_owned(),
                path: join(&folder, name),
                kind: if inside { EntryKind::Folder } else { EntryKind::File },
                size: (!inside).then_some(Bytes(bytes.len() as u64)),
                ignored: true,
            });
            // A folder counts as ignored when everything in it is.
            entry.ignored &= state.ignored;
        }
        if self.repository || reader == Reader::Owner {
            for link in self.links.keys() {
                let Some(name) = within(link, &folder).filter(|rest| !rest.contains('/')) else {
                    continue;
                };
                let entry = FileEntry {
                    name: name.to_owned(),
                    path: link.clone(),
                    kind: EntryKind::Link,
                    size: None,
                    ignored: false,
                };
                entries.insert(name.to_owned(), entry);
            }
        }
        Ok(entries.into_values().collect())
    }

    pub fn search(&self, query: &str, by: &SearchBy, path: &str, reader: Reader) -> Answer<Vec<FileMatch>> {
        let folder = self.resolve(path)?;
        let query = query.to_lowercase();
        let mut found = Vec::new();
        for (file, bytes, state) in self.visible(reader) {
            if within(file, &folder).is_none() {
                continue;
            }
            let hit = |line: Option<u32>, text: Option<String>| FileMatch {
                path: file.clone(),
                line,
                text,
                ignored: state.ignored,
            };
            if *by == SearchBy::Name {
                found.extend(file.to_lowercase().contains(&query).then(|| hit(None, None)));
            } else if let Ok(text) = std::str::from_utf8(bytes) {
                for (index, line) in text.lines().enumerate() {
                    if line.to_lowercase().contains(&query) {
                        found.push(hit(Some(index as u32 + 1), Some(line.to_owned())));
                    }
                }
            }
        }
        Ok(found)
    }

    pub fn read(&self, path: &str, offset: u64, length: u32, reader: Reader) -> Answer<ReadSessionFileAnswer> {
        let file = self.resolve(path)?;
        if !self.readable(&file, reader) {
            return Err(private(path));
        }
        let Some(bytes) = self.files.get(&file).and_then(|file| file.now.as_deref()) else {
            if self.is_folder(&file) {
                return Err(refuse("invalid_request", format!("{path} is a folder."), "path"));
            }
            return Err(missing(path));
        };
        let start = usize::try_from(offset).unwrap_or(usize::MAX).min(bytes.len());
        let range = &bytes[start..start.saturating_add(length as usize).min(bytes.len())];
        let (content, encoding, read) = match std::str::from_utf8(range) {
            Ok(text) => (text.to_owned(), Encoding::Utf8, range.len()),
            // Only the last character is cut: it goes to the next range.
            Err(error) if error.error_len().is_none() && error.valid_up_to() > 0 => {
                let whole = error.valid_up_to();
                let text = String::from_utf8_lossy(&range[..whole]).into_owned();
                (text, Encoding::Utf8, whole)
            }
            Err(_) => (STANDARD.encode(range), Encoding::Base64, range.len()),
        };
        let next = start + read;
        Ok(ReadSessionFileAnswer {
            content,
            encoding,
            size: Bytes(bytes.len() as u64),
            sha256: hash(bytes),
            next_offset: (next < bytes.len()).then_some(Bytes(next as u64)),
        })
    }

    /// Writes a file when it still has the hash the app read. Answers the new hash.
    pub fn write(&mut self, path: &str, bytes: Vec<u8>, base: Option<&str>, most: u32) -> Answer<String> {
        let file = self.resolve(path)?;
        if in_git(&file) {
            return Err(refuse("path_protected", format!("{path} is inside .git."), "path"));
        }
        let old = self.files.get(&file).and_then(|file| file.now.as_deref()).map(hash);
        if old.is_none() && self.is_folder(&file) {
            return Err(refuse("invalid_request", format!("{path} is a folder."), "path"));
        }
        if bytes.len() > most as usize {
            return Err(refuse(
                "file_too_large",
                format!("A write holds at most {most} bytes."),
                "content",
            ));
        }
        if old.as_deref() != base {
            return Err(refuse("file_changed", format!("{path} changed since."), "baseSha256"));
        }
        let new = hash(&bytes);
        self.files.entry(file).or_default().now = Some(bytes);
        Ok(new)
    }

    /// What an agent's tool does: it writes or deletes a file with no check.
    pub fn agent_writes(&mut self, path: &str, text: Option<&str>) {
        let file = self.files.entry(path.to_owned()).or_default();
        file.now = text.map(|text| text.as_bytes().to_vec());
    }

    /// The changed files the reader may read, by path.
    pub fn changes(&self, reader: Reader) -> Vec<ChangedFile> {
        self.files
            .iter()
            .filter(|(path, file)| !file.ignored && !in_git(path) && self.readable(path, reader))
            .filter_map(|(path, file)| Some(compare(path, file)?.0))
            .collect()
    }

    pub fn diff(&self, path: &str, reader: Reader, most: u32) -> Answer<Value> {
        let name = self.resolve(path)?;
        if !self.readable(&name, reader) {
            return Err(private(path));
        }
        let file = self.files.get(&name).ok_or_else(|| missing(path))?;
        let Some((changed, hunks)) = compare(&name, file) else {
            return Ok(json!({"file": null, "hunks": []}));
        };
        let size: usize = hunks.iter().flat_map(|hunk| &hunk.lines).map(String::len).sum();
        if size > most as usize {
            let error = ErrorObject::new("diff_too_large", format!("A diff holds at most {most} bytes."));
            return Err(error
                .with_detail("added", changed.added.into())
                .with_detail("removed", changed.removed.into()));
        }
        Ok(json!({"file": changed, "hunks": hunks}))
    }

    pub fn git(&self) -> Value {
        if !self.repository {
            return json!({"repository": false, "branches": [], "commits": [], "pullRequests": []});
        }
        json!({
            "repository": true,
            "branch": self.branch,
            "branches": self.branches,
            "uncommitted": total(&self.changes(Reader::Owner)),
            "commits": self.commits,
            "pullRequests": [],
        })
    }

    pub fn run_git(&mut self, action: &GitAction, at: &str) -> Answer<()> {
        let failed = |output: &str| {
            Err(ErrorObject::new("git_failed", "Git refused the action.").with_detail("output", output.into()))
        };
        if !self.repository {
            return failed("fatal: not a git repository (or any of the parent directories): .git");
        }
        match action {
            GitAction::Commit { message } => {
                if self.changes(Reader::Owner).is_empty() {
                    return failed("nothing to commit, working tree clean");
                }
                self.files.retain(|_, file| file.now.is_some());
                for file in self.files.values_mut().filter(|file| !file.ignored) {
                    file.was = file.now.clone();
                }
                let subject = message.lines().next().unwrap_or_default();
                self.commits.insert(0, commit(self.commits.len() + 1, subject, at));
            }
            GitAction::Fetch => {}
            GitAction::Pull => return failed("There is no tracking information for the current branch."),
            GitAction::CreateBranch { name } => {
                if self.branches.contains(name) {
                    return failed(&format!("fatal: a branch named '{name}' already exists"));
                }
                self.switch(name);
            }
            GitAction::SwitchBranch { name } => {
                if !self.branches.contains(name) {
                    return failed(&format!("fatal: invalid reference: {name}"));
                }
                self.switch(name);
            }
        }
        Ok(())
    }

    fn switch(&mut self, name: &str) {
        self.branches.retain(|branch| branch != name);
        self.branches.insert(0, name.to_owned());
        self.branch = name.to_owned();
    }
}

pub fn total(files: &[ChangedFile]) -> DiffTotal {
    DiffTotal {
        files: files.len() as u32,
        added: files.iter().map(|file| file.added).sum(),
        removed: files.iter().map(|file| file.removed).sum(),
    }
}

fn commit(number: usize, subject: &str, at: &str) -> Value {
    json!({"id": format!("{number:07x}"), "subject": subject, "author": "Nexus", "at": at})
}

/// A path's parts, last first, without empty ones and `.`.
fn parts(path: &str) -> Vec<String> {
    let parts = path.split('/').filter(|part| !part.is_empty() && *part != ".");
    parts.rev().map(str::to_owned).collect()
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// The rest of `path` below `folder`, when it is inside.
fn within<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    if folder.is_empty() {
        return Some(path);
    }
    path.strip_prefix(folder)?.strip_prefix('/')
}

/// Inside a `.git` folder, at any depth. In any letter case: some file systems do not tell them apart.
fn in_git(path: &str) -> bool {
    path.split('/').any(|part| part.eq_ignore_ascii_case(".git"))
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn refuse(code: &str, message: String, param: &str) -> ErrorObject {
    ErrorObject::new(code, message).with_param(param)
}

fn missing(path: &str) -> ErrorObject {
    refuse("file_not_found", format!("No {path} in the session's folder."), "path")
}

fn private(path: &str) -> ErrorObject {
    refuse(
        "path_private",
        format!("Only the session's owner reads {path}."),
        "path",
    )
}

/// A file's changes since the last commit: its counts and its hunk. `None` when nothing changed.
fn compare(path: &str, file: &File) -> Option<(ChangedFile, Vec<Hunk>)> {
    if file.now == file.was {
        return None;
    }
    let status = match (&file.was, &file.now) {
        (None, _) => ChangeStatus::Added,
        (_, None) => ChangeStatus::Deleted,
        _ => ChangeStatus::Modified,
    };
    let text = |bytes: &Option<Vec<u8>>| String::from_utf8(bytes.clone().unwrap_or_default()).ok();
    let (hunks, added, removed, binary) = match (text(&file.was), text(&file.now)) {
        (Some(was), Some(now)) => {
            let (hunk, added, removed) = hunk(&was, &now);
            (hunk.into_iter().collect(), added, removed, false)
        }
        _ => (Vec::new(), 0, 0, true),
    };
    let changed = ChangedFile {
        path: path.to_owned(),
        from: None,
        status,
        added,
        removed,
        binary,
    };
    Some((changed, hunks))
}

/// One hunk from the first changed line to the last, with the lines added and removed in it.
fn hunk(was: &str, now: &str) -> (Option<Hunk>, u32, u32) {
    let old: Vec<&str> = was.split_inclusive('\n').collect();
    let new: Vec<&str> = now.split_inclusive('\n').collect();
    let same = |a: &(&&str, &&str)| a.0 == a.1;
    let before = old.iter().zip(&new).take_while(same).count();
    let (old_rest, new_rest) = (&old[before..], &new[before..]);
    let after = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(same)
        .count();
    let (removed, added) = (&old_rest[..old_rest.len() - after], &new_rest[..new_rest.len() - after]);
    if removed.is_empty() && added.is_empty() {
        return (None, 0, 0);
    }
    let first = before.saturating_sub(AROUND);
    let tail = after.min(AROUND);
    let mut lines = Vec::new();
    let mut write = |sign: char, from: &[&str]| {
        for line in from {
            lines.push(format!("{sign}{}", line.trim_end_matches('\n')));
            if !line.ends_with('\n') {
                lines.push("\\ No newline at end of file".to_owned());
            }
        }
    };
    write(' ', &old[first..before]);
    write('-', removed);
    write('+', added);
    write(' ', &old[old.len() - after..old.len() - after + tail]);
    let kept = before - first + tail;
    // Git names the line before an empty side.
    let start = |count: usize| (if count == 0 { first } else { first + 1 }) as u32;
    let (old_lines, new_lines) = (kept + removed.len(), kept + added.len());
    let hunk = Hunk {
        old_start: start(old_lines),
        old_lines: old_lines as u32,
        new_start: start(new_lines),
        new_lines: new_lines as u32,
        lines,
    };
    (Some(hunk), added.len() as u32, removed.len() as u32)
}

/// One page of a list, and the cursor of the next. The cursor is the next item's place, as text.
pub fn page<T>(
    items: Vec<T>,
    cursor: Option<&str>,
    limit: Option<u32>,
    most: Option<u32>,
) -> Answer<(Vec<T>, Option<String>)> {
    let from = match cursor {
        None => 0,
        Some(cursor) => cursor.parse::<usize>().map_err(|_| {
            refuse(
                "invalid_request",
                "cursor is not from an earlier page.".into(),
                "cursor",
            )
        })?,
    };
    let most = most.unwrap_or(u32::MAX);
    let size = limit.unwrap_or(most).clamp(1, most) as usize;
    let next = from.saturating_add(size);
    let next = (next < items.len()).then(|| next.to_string());
    Ok((items.into_iter().skip(from).take(size).collect(), next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hunk_is_what_git_writes_for_one_run_of_changes() {
        let was = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let (hunk, added, removed) = hunk(was, "1\n2\n3\n4\nfive\n5b\n6\n7\n8\n9\n");
        let hunk = hunk.expect("a hunk");
        assert_eq!((added, removed), (2, 1));
        assert_eq!(
            (hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines),
            (2, 7, 2, 8)
        );
        assert_eq!(hunk.lines, [" 2", " 3", " 4", "-5", "+five", "+5b", " 6", " 7", " 8"]);
    }

    #[test]
    fn a_new_file_starts_after_line_zero() {
        let hunk = hunk("", "a").0.expect("a hunk");
        assert_eq!(
            (hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines),
            (0, 0, 1, 1)
        );
        assert_eq!(hunk.lines, ["+a", "\\ No newline at end of file"]);
    }
}
