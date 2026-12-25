//! The fake engine's folder for one session: files, links and a small git. It holds no real files.
//!
//! Its git has one branch at a time and no remote. It compares every `against` with the last commit, except a commit
//! with the one before it. A diff is one hunk from the first changed line to the last, which is what git writes for one
//! run of changes.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nexus_protocol::conformance::{FileGit, SetupWorkspace};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::wire::Bytes;
use nexus_protocol::workspace::{
    Against, ChangeStatus, ChangedFile, DiffTotal, Encoding, EntryKind, FileDiff, FileEntry, FileMatch, GitAction,
    Hunk, ReadSessionFileAnswer, SearchBy, TextRange,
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

/// A repository's branches and commits. Its files are the folder's.
#[derive(Debug, Clone)]
struct Repo {
    branch: String,
    branches: Vec<String>,
    /// Newest first.
    commits: Vec<Commit>,
    /// In a worktree of the session's own.
    own: Option<Own>,
}

/// The branch that a session's own was made from, and how many of the commits it has.
#[derive(Debug, Clone)]
struct Own {
    base: String,
    has: usize,
}

#[derive(Debug, Clone)]
struct Commit {
    id: String,
    view: Value,
    changed: Vec<Change>,
}

type Change = (ChangedFile, Vec<Hunk>);

#[derive(Debug, Clone)]
pub struct Workspace {
    files: BTreeMap<String, File>,
    links: BTreeMap<String, String>,
    outside: BTreeMap<String, String>,
    /// By folder: the empty path is the session's own.
    repos: BTreeMap<String, Repo>,
}

/// Which changes an app asks for.
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    pub against: &'a Against,
    pub repo: Option<&'a str>,
    pub reader: Reader,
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
        let files: BTreeMap<String, File> = files.collect();
        let own = setup.repository.then(String::new);
        let repos = own.into_iter().chain(setup.repositories.iter().cloned()).map(|folder| {
            let changed = files
                .iter()
                .filter(|(path, _)| within(path, &folder).is_some())
                .filter_map(|(path, file)| {
                    let first = File {
                        now: file.was.clone(),
                        ..File::default()
                    };
                    compare(path, &first)
                });
            let repo = Repo {
                branch: "main".into(),
                branches: vec!["main".into()],
                commits: vec![commit(1, "Start", at, changed.collect())],
                own: None,
            };
            (folder, repo)
        });
        Workspace {
            repos: repos.collect(),
            files,
            links: setup.links.clone(),
            outside: setup.outside.clone(),
        }
    }

    fn repository(&self) -> bool {
        self.repos.contains_key("")
    }

    /// The folder of the repository that a call names. `None`: there is none.
    fn repo(&self, repo: Option<&str>, reader: Reader) -> Answer<Option<String>> {
        let Some(name) = repo else {
            return Ok(self.repository().then(String::new));
        };
        if reader == Reader::Guest {
            return Err(refuse(
                "path_private",
                format!("Only the session's owner reads {name}."),
                "repo",
            ));
        }
        match name.is_empty() || !self.repos.contains_key(name) {
            true => Err(refuse(
                "invalid_request",
                format!("{name} is not a repository in the session's folder."),
                "repo",
            )),
            false => Ok(Some(name.to_owned())),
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
            || (self.repository() && !in_git(path) && !self.files.get(path).is_some_and(|file| file.ignored))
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
            Err(error) if error.code == "path_outside_session" || self.repository() || reader == Reader::Owner => {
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
        if self.repository() || reader == Reader::Owner {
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

    /// Every file below a folder. A folder with ignored files alone is one entry.
    pub fn list_all(&self, path: &str, reader: Reader) -> Answer<Vec<FileEntry>> {
        let folder = self.folder(path)?;
        let ignored = |dir: &str| {
            let mut inside = self.visible(reader).filter(|(file, ..)| within(file, dir).is_some());
            inside.all(|(.., file)| file.ignored)
        };
        let mut entries: Vec<FileEntry> = Vec::new();
        for (file, _, state) in self.visible(reader) {
            let Some(rest) = within(file, &folder) else { continue };
            let folders = rest.match_indices('/').map(|(at, _)| join(&folder, &rest[..at]));
            let whole = folders.into_iter().find(|dir| state.ignored && ignored(dir));
            let (path, kind) = match whole {
                Some(dir) => (dir, EntryKind::Folder),
                None => (file.clone(), EntryKind::File),
            };
            if entries.last().is_some_and(|last| last.path == path) {
                continue;
            }
            entries.push(FileEntry {
                name: path.rsplit('/').next().unwrap_or_default().to_owned(),
                path,
                kind,
                size: None,
                ignored: state.ignored,
            });
        }
        Ok(entries)
    }

    pub fn search(
        &self,
        query: &str,
        by: &SearchBy,
        path: &str,
        case_sensitive: bool,
        reader: Reader,
    ) -> Answer<Vec<FileMatch>> {
        let folder = self.resolve(path)?;
        let folded = |text: &str| match case_sensitive {
            true => text.to_owned(),
            false => text.to_lowercase(),
        };
        let query = folded(query);
        let mut found = Vec::new();
        for (file, bytes, state) in self.visible(reader) {
            if within(file, &folder).is_none() {
                continue;
            }
            let named = FileMatch {
                path: file.clone(),
                line: None,
                text: None,
                column: None,
                mark: None,
                ignored: state.ignored,
            };
            if *by == SearchBy::Name {
                found.extend(folded(file).contains(&query).then_some(named));
            } else if let Ok(text) = std::str::from_utf8(bytes) {
                for (index, line) in text.lines().enumerate() {
                    let folded = folded(line);
                    let Some(at) = folded.find(&query) else { continue };
                    let start = units(&folded[..at]);
                    found.push(FileMatch {
                        line: Some(index as u32 + 1),
                        text: Some(line.to_owned()),
                        column: Some(start + 1),
                        mark: Some(TextRange {
                            start,
                            length: units(&query),
                        }),
                        ..named.clone()
                    });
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
        Ok(ranged(bytes, &file, offset, length))
    }

    /// Reads a file that an answer names, also one outside the folder.
    pub fn read_output(&self, path: &str, offset: u64, length: u32) -> Answer<ReadSessionFileAnswer> {
        match self.outside.get(path) {
            Some(text) => Ok(ranged(text.as_bytes(), path, offset, length)),
            None if path.starts_with("../") => Err(missing(path)),
            None => self.read(path, offset, length, Reader::Owner),
        }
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

    /// Deletes a file when it still has the hash the app read.
    pub fn delete(&mut self, path: &str, base: &str) -> Answer<()> {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = self.resolve(folder)?;
        let itself = if folder.is_empty() {
            name.to_owned()
        } else {
            format!("{folder}/{name}")
        };
        if self.links.contains_key(&itself) {
            return Err(refuse("invalid_request", format!("{path} is not a file."), "path"));
        }
        let file = self.resolve(path)?;
        if in_git(&file) {
            return Err(refuse("path_protected", format!("{path} is inside .git."), "path"));
        }
        let folder = self.is_folder(&file);
        let there = self.files.get_mut(&file).filter(|file| file.now.is_some());
        let there = there.ok_or_else(|| match folder {
            true => refuse("invalid_request", format!("{path} is not a file."), "path"),
            false => missing(path),
        })?;
        if there.now.as_deref().map(hash).as_deref() != Some(base) {
            return Err(refuse("file_changed", format!("{path} changed since."), "baseSha256"));
        }
        there.now = None;
        Ok(())
    }

    /// What an agent's tool does: it writes or deletes a file with no check.
    pub fn agent_writes(&mut self, path: &str, text: Option<&str>) {
        let file = self.files.entry(path.to_owned()).or_default();
        file.now = text.map(|text| text.as_bytes().to_vec());
    }

    /// The changes the reader may read, by path.
    fn compared(&self, ask: Ask<'_>) -> Answer<Vec<Change>> {
        let Some(folder) = self.repo(ask.repo, ask.reader)? else {
            return Ok(Vec::new());
        };
        let mine = |path: &str| within(path, &folder).is_some() && self.readable(path, ask.reader);
        if let Against::Commit { id } = ask.against {
            let commit = self.repos[&folder].commits.iter().find(|commit| commit.id == *id);
            let commit =
                commit.ok_or_else(|| refuse("invalid_request", format!("There is no commit {id} here."), "against"))?;
            let changed = commit.changed.iter().filter(|(file, _)| mine(&file.path));
            return Ok(changed.cloned().collect());
        }
        let changed = self
            .files
            .iter()
            .filter(|(path, file)| !file.ignored && !in_git(path) && mine(path));
        Ok(changed.filter_map(|(path, file)| compare(path, file)).collect())
    }

    /// The changed files the reader may read, by path.
    pub fn changes(&self, ask: Ask<'_>) -> Answer<Vec<ChangedFile>> {
        Ok(self.compared(ask)?.into_iter().map(|(file, _)| file).collect())
    }

    pub fn diff(&self, path: &str, ask: Ask<'_>, most: u32) -> Answer<Value> {
        let name = self.resolve(path)?;
        if !self.readable(&name, ask.reader) {
            return Err(private(path));
        }
        let mut changes = self.compared(ask)?.into_iter();
        let Some((changed, hunks)) = changes.find(|(file, _)| file.path == name) else {
            return match self.files.contains_key(&name) {
                true => Ok(json!({"file": null, "hunks": []})),
                false => Err(missing(path)),
            };
        };
        if size(&hunks) > most as usize {
            let error = ErrorObject::new("diff_too_large", format!("A diff holds at most {most} bytes."));
            return Err(error
                .with_detail("added", changed.added.into())
                .with_detail("removed", changed.removed.into()));
        }
        Ok(json!({"file": changed, "hunks": hunks}))
    }

    /// The changed files with their hunks, each page of at most `limit` files and about `most` bytes.
    pub fn diffs(
        &self,
        ask: Ask<'_>,
        cursor: Option<&str>,
        limit: (Option<u32>, Option<u32>),
        most: u32,
    ) -> Answer<(Vec<FileDiff>, Option<String>)> {
        let (all, next) = page(self.compared(ask)?, cursor, limit.0, limit.1)?;
        let first: usize = cursor.and_then(|cursor| cursor.parse().ok()).unwrap_or(0);
        let mut diffs: Vec<FileDiff> = Vec::new();
        let mut bytes = 0;
        for (file, hunks) in all {
            let this = size(&hunks);
            let too_large = this > most as usize;
            bytes += if too_large { 0 } else { this };
            if bytes > most as usize {
                let next = Some((first + diffs.len()).to_string());
                return Ok((diffs, next));
            }
            diffs.push(FileDiff {
                file,
                hunks: if too_large { Vec::new() } else { hunks },
                too_large,
            });
        }
        Ok((diffs, next))
    }

    pub fn git(&self, repo: Option<&str>, reader: Reader) -> Answer<Value> {
        let ask = |repo| Ask {
            against: &Against::Head,
            repo,
            reader: Reader::Owner,
        };
        let Some(folder) = self.repo(repo, reader)? else {
            let mut git = json!({"repository": false, "branches": [], "commits": [], "pullRequests": []});
            if reader == Reader::Owner && !self.repos.is_empty() {
                let mut repositories = Vec::new();
                for (path, repo) in &self.repos {
                    let uncommitted = total(&self.changes(ask(Some(path)))?);
                    let view = json!({"path": path, "branch": repo.branch, "uncommitted": uncommitted});
                    repositories.push((uncommitted.files == 0, view));
                }
                repositories.sort_by_key(|(clean, _)| *clean);
                git["repositories"] = repositories.into_iter().map(|(_, view)| view).collect();
            }
            return Ok(git);
        };
        let state = &self.repos[&folder];
        let commits: Vec<&Value> = state.commits.iter().map(|commit| &commit.view).collect();
        let mut git = json!({
            "repository": true,
            "branch": state.branch,
            "branches": state.branches,
            "uncommitted": total(&self.changes(ask(repo))?),
            "commits": commits,
            "pullRequests": [],
        });
        if reader == Reader::Owner {
            // The fake's git has no remote.
            git["remotes"] = json!([]);
        }
        if state.branch != "main" {
            git["baseBranch"] = "main".into();
        }
        if let Some(Own { base, has }) = &state.own {
            git["branches"] = json!([]);
            git["base"] = json!({"name": base, "ahead": state.commits.len() - has, "behind": 0});
        }
        Ok(git)
    }

    pub(crate) fn has_own_branch(&self) -> bool {
        self.repos.get("").is_some_and(|repo| repo.own.is_some())
    }

    /// The session's folder is a worktree from now on, on a branch of its own.
    pub(crate) fn move_to_own_branch(&mut self, branch: &str) -> Answer<()> {
        let Some(repo) = self.repos.get_mut("") else {
            let message = "Only a project at the top of a git repository can move a session into a worktree.";
            return Err(ErrorObject::new("invalid_request", message));
        };
        repo.own = Some(Own {
            base: repo.branch.clone(),
            has: repo.commits.len(),
        });
        repo.switch(branch);
        Ok(())
    }

    /// `finishSession` `merge` for a session with a branch of its own. The branch it was made from never changes in the
    /// fake, so nothing conflicts.
    pub(crate) fn merge_back(&mut self) -> Answer<Value> {
        let refused = |message: String| Err(ErrorObject::new("invalid_request", message));
        if !self.has_own_branch() {
            return refused("This session has no branch of its own to merge: it works in its project's folder.".into());
        }
        let left = self.compared(Ask {
            against: &Against::Head,
            repo: None,
            reader: Reader::Owner,
        })?;
        if !left.is_empty() {
            return refused(format!(
                "The session left work it did not commit in {} files.",
                left.len()
            ));
        }
        let Some(repo) = self.repos.get_mut("") else {
            return Ok(Value::Null);
        };
        let (branch, commit) = (
            repo.branch.as_str(),
            repo.commits.first().map(|commit| commit.id.as_str()),
        );
        let Some(Own { base, has }) = &mut repo.own else {
            return Ok(Value::Null);
        };
        if *has == repo.commits.len() {
            return Ok(json!({"kind": "upToDate", "branch": branch, "into": base}));
        }
        *has = repo.commits.len();
        Ok(json!({"kind": "merged", "branch": branch, "into": base, "commit": commit}))
    }

    pub fn run_git(&mut self, action: &GitAction, repo: Option<&str>, at: &str) -> Answer<()> {
        let failed = |output: &str| {
            Err(ErrorObject::new("git_failed", "Git refused the action.").with_detail("output", output.into()))
        };
        let here = self.repo(repo, Reader::Owner)?;
        if *action == GitAction::Init {
            if here.is_some() {
                return failed("The folder is in a git repository already.");
            }
            self.repos.insert(String::new(), Repo::new());
            return Ok(());
        }
        let Some(folder) = here else {
            return failed("fatal: not a git repository (or any of the parent directories): .git");
        };
        let changed = self.compared(Ask {
            against: &Against::Head,
            repo,
            reader: Reader::Owner,
        })?;
        let Some(state) = self.repos.get_mut(&folder) else {
            return Ok(());
        };
        match action {
            GitAction::Commit { message, files } => {
                if changed.is_empty() {
                    return failed("nothing to commit, working tree clean");
                }
                let asked = |path: &str| files.as_ref().is_none_or(|files| files.iter().any(|file| file == path));
                let same = files
                    .iter()
                    .flatten()
                    .find(|file| !changed.iter().any(|(one, _)| one.path == **file));
                if let Some(file) = same {
                    return failed(&format!("No change to commit in {file}."));
                }
                if files.as_ref().is_some_and(Vec::is_empty) {
                    return failed("Pick at least one file to commit.");
                }
                let changed = changed.into_iter().filter(|(file, _)| asked(&file.path)).collect();
                let mine = |path: &String| within(path, &folder).is_some_and(asked);
                self.files.retain(|path, file| !mine(path) || file.now.is_some());
                let files = self.files.iter_mut().filter(|(path, file)| mine(path) && !file.ignored);
                for (_, file) in files {
                    file.was = file.now.clone();
                }
                let subject = message.lines().next().unwrap_or_default();
                let number = state.commits.len() + 1;
                state.commits.insert(0, commit(number, subject, at, changed));
            }
            GitAction::Fetch | GitAction::Init => {}
            GitAction::Pull { .. } => return failed("There is no tracking information for the current branch."),
            GitAction::Push => return failed("fatal: 'origin' does not appear to be a git repository"),
            GitAction::CreateBranch { name } => {
                if state.branches.contains(name) {
                    return failed(&format!("fatal: a branch named '{name}' already exists"));
                }
                state.switch(name);
            }
            GitAction::SwitchBranch { name } => {
                if !state.branches.contains(name) {
                    return failed(&format!("fatal: invalid reference: {name}"));
                }
                state.switch(name);
            }
        }
        Ok(())
    }
}

impl Repo {
    /// As `git init` makes one.
    fn new() -> Repo {
        Repo {
            branch: "main".into(),
            branches: Vec::new(),
            commits: Vec::new(),
            own: None,
        }
    }

    fn switch(&mut self, name: &str) {
        self.branches.retain(|branch| branch != name);
        self.branches.insert(0, name.to_owned());
        self.branch = name.to_owned();
    }
}

fn size(hunks: &[Hunk]) -> usize {
    hunks.iter().flat_map(|hunk| &hunk.lines).map(String::len).sum()
}

fn units(text: &str) -> u32 {
    text.encode_utf16().count() as u32
}

/// What a file is by its name. The fake knows a few.
fn media_type(path: &str) -> Option<String> {
    let kind = match path.rsplit_once('.')?.1 {
        "md" => "text/markdown",
        "png" => "image/png",
        "mp4" => "video/mp4",
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        _ => return None,
    };
    Some(kind.to_owned())
}

/// At most `length` bytes of a file from byte `offset`.
fn ranged(bytes: &[u8], path: &str, offset: u64, length: u32) -> ReadSessionFileAnswer {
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
    ReadSessionFileAnswer {
        content,
        encoding,
        size: Bytes(bytes.len() as u64),
        sha256: hash(bytes),
        next_offset: (next < bytes.len()).then_some(Bytes(next as u64)),
        media_type: media_type(path),
    }
}

pub fn total(files: &[ChangedFile]) -> DiffTotal {
    DiffTotal {
        files: files.len() as u32,
        added: files.iter().map(|file| file.added).sum(),
        removed: files.iter().map(|file| file.removed).sum(),
    }
}

fn commit(number: usize, subject: &str, at: &str, changed: Vec<Change>) -> Commit {
    let id = format!("{number:07x}");
    Commit {
        view: json!({"id": id, "subject": subject, "author": "Nexus", "at": at}),
        id,
        changed,
    }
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
fn compare(path: &str, file: &File) -> Option<Change> {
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
        heading: None,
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
