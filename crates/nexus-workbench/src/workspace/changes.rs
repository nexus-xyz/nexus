//! What changed in a session's folder: against its last commit, against the base of its branch, in one turn, in the
//! whole session or in one commit. Git compares two trees, and a tree of the files as they are now is a snapshot
//! ([`git::snapshot`]), as for a checkpoint: new files are in it, and what git ignores is not.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nexus_protocol::workspace::{
    Against, ChangeStatus, ChangedFile, DiffTotal, FileDiff, GetSessionChangesAnswer, GetSessionChangesArgs,
    GetSessionDiffAnswer, Hunk, ListSessionDiffsAnswer, ListSessionDiffsArgs, WatchSessionChangesArgs,
};

use super::git_moves::GitMoves;
use super::path::resolve_link;
use super::{Found, Problem, page, page_size};
use crate::changes_source::{checkpoint_prefix, session_refs, turn_refs};
use crate::diff_source::{base_branch, empty_tree, head};
use crate::event::ThreadStatus;
use crate::turn_results::{Span, TurnError, span};
use crate::{Workbench, git};

/// One git command for a page of patches takes at most this many files, and about this many bytes of names and of
/// patch. A line of a patch counts as [`LINE_BYTES`].
const FILES_AT_ONCE: usize = 100;
const NAME_BYTES_AT_ONCE: usize = 16 * 1024;
const LINE_BYTES: usize = 40;

/// Two states of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Compared {
    dir: PathBuf,
    /// What goes before each of git's paths: the repository inside the session's folder, with a `/`. Empty: the folder.
    prefix: String,
    /// A commit or a tree.
    from: String,
    /// None: the files as they are now.
    to: Option<String>,
}

fn git_said(error: String) -> Problem {
    Problem::failed(format!("Git could not compare the files: {error}"))
}

impl Compared {
    /// The two trees, with the files as they are now in one of git's own.
    fn trees(&self) -> Found<(String, String)> {
        let to = match &self.to {
            Some(to) => to.clone(),
            None => git::snapshot(&self.dir).map_err(git_said)?,
        };
        Ok((self.from.clone(), to))
    }

    /// The ids of the files' contents in two of [`Self::trees`]. A snapshot is a commit, and its own id differs each time.
    fn contents(&self, (from, to): &(String, String)) -> Found<String> {
        let trees = [format!("{from}^{{tree}}"), format!("{to}^{{tree}}")];
        git::git(&self.dir, &["rev-parse", &trees[0], &trees[1]]).map_err(git_said)
    }

    /// A text that differs when the list of changes may differ. It costs less than the list, and writes nothing.
    fn state(&self) -> Found<String> {
        use std::fmt::Write as _;
        let mut state = format!("{}\n{}\n", self.from, self.to.as_deref().unwrap_or_default());
        if self.to.is_some() {
            return Ok(state);
        }
        // `status` compares with `HEAD`, so it says the same of other files once `HEAD` moved.
        state.push_str(&head(&self.dir).unwrap_or_default());
        let status = [
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--",
            ".",
        ];
        let status = git::git(&self.dir, &status).map_err(git_said)?;
        let top = git::git(&self.dir, &["rev-parse", "--show-toplevel"]).map_err(git_said)?;
        for entry in status.split('\0').filter(|entry| entry.len() > 3) {
            // Two letters and a space, then the path from the repository's top.
            let file = entry.get(3..).map(|path| Path::new(&top).join(path));
            let file = file.and_then(|file| file.symlink_metadata().ok());
            let modified = file.as_ref().and_then(|file| file.modified().ok());
            let _ = write!(state, "\n{entry}\t{:?}\t{modified:?}", file.map(|file| file.len()));
        }
        Ok(state)
    }

    /// A file with its paths from the session's folder. Git's are from [`Self::dir`].
    fn placed(&self, mut file: ChangedFile) -> ChangedFile {
        file.path.insert_str(0, &self.prefix);
        if let Some(from) = &mut file.from {
            from.insert_str(0, &self.prefix);
        }
        file
    }

    /// The changed files, by path, as git names them.
    fn files(&self, from: &str, to: &str) -> Found<Vec<ChangedFile>> {
        let args = [
            "diff",
            "--raw",
            "--numstat",
            "-z",
            "--no-abbrev",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--relative",
            from,
            to,
            "--",
        ];
        let listed = git::git_untrimmed(&self.dir, &args, &[]).map_err(git_said)?;
        Ok(changed_files(&listed))
    }

    /// The patch of these files.
    fn patch<'a>(&self, from: &str, to: &str, files: impl IntoIterator<Item = &'a ChangedFile>) -> Found<String> {
        let mut args = vec![
            "--literal-pathspecs",
            "-c",
            git::KEEP_BLANK_CONTEXT,
            "-c",
            "core.quotePath=false",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--relative",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--unified=3",
            "--inter-hunk-context=0",
            from,
            to,
            "--",
        ];
        for file in files {
            args.push(&file.path);
            args.extend(file.from.as_deref());
        }
        git::git_untrimmed(&self.dir, &args, &[]).map_err(git_said)
    }

    /// One file's hunks.
    fn hunks(&self, from: &str, to: &str, file: &ChangedFile) -> Found<Vec<Hunk>> {
        Ok(hunks(&self.patch(from, to, [file])?))
    }

    /// A page of `files` with their hunks. It ends before the file whose lines would take it over `most` bytes.
    fn page_of_diffs(
        &self,
        (from, to): &(String, String),
        files: Vec<ChangedFile>,
        size: usize,
        most: usize,
    ) -> Found<Vec<FileDiff>> {
        let mut diffs = Vec::new();
        let mut bytes = 0;
        let mut left = files.into_iter().take(size).peekable();
        while left.peek().is_some() {
            let (mut batch, mut names, mut patch) = (Vec::new(), 0, 0);
            while let Some(file) = left.next_if(|_| {
                batch.is_empty() || (batch.len() < FILES_AT_ONCE && names < NAME_BYTES_AT_ONCE && patch < most)
            }) {
                names += file.path.len() + file.from.as_ref().map_or(0, String::len);
                if !over(&file, most) {
                    patch += lines(&file).saturating_mul(LINE_BYTES);
                }
                batch.push(file);
            }
            let asked: Vec<&ChangedFile> = batch.iter().filter(|file| !file.binary && !over(file, most)).collect();
            let mut read = match asked.is_empty() {
                true => HashMap::new(),
                false => sections(&self.patch(from, to, asked)?),
            };
            for file in batch {
                let hunks = match file.binary || over(&file, most) {
                    true => Vec::new(),
                    false => match read.remove(&section_of(&file)) {
                        Some(hunks) => hunks,
                        // Such as a name that git puts in quotes.
                        None => self.hunks(from, to, &file)?,
                    },
                };
                let this = size_of(&hunks);
                let too_large = over(&file, most) || this > most;
                if !too_large {
                    bytes += this;
                    if bytes > most {
                        return Ok(diffs);
                    }
                }
                diffs.push(FileDiff {
                    file: self.placed(file),
                    hunks: if too_large { Vec::new() } else { hunks },
                    too_large,
                });
            }
        }
        Ok(diffs)
    }
}

fn lines(file: &ChangedFile) -> usize {
    file.added.saturating_add(file.removed) as usize
}

/// Whether the file's lines are over `most` bytes, however short they are: each has a sign and an end.
fn over(file: &ChangedFile, most: usize) -> bool {
    lines(file).saturating_mul(2) > most
}

fn size_of(hunks: &[Hunk]) -> usize {
    let lines = hunks.iter().flat_map(|hunk| &hunk.lines);
    lines.map(|line| line.len() + 1).sum()
}

/// The line that starts a file's part of a patch.
fn section_of(file: &ChangedFile) -> String {
    let from = file.from.as_ref().unwrap_or(&file.path);
    format!("diff --git a/{from} b/{}", file.path)
}

/// The hunks of each file in a patch, by the line its part starts with. A file that became a link has two parts.
fn sections(patch: &str) -> HashMap<String, Vec<Hunk>> {
    let mut sections: Vec<(&str, Reading)> = Vec::new();
    for line in patch.split_terminator('\n') {
        match sections.last_mut() {
            Some((_, reading)) if reading.inside() || !line.starts_with("diff --git ") => reading.line(line),
            _ => sections.push((line, Reading::default())),
        }
    }
    if patch.len() >= git::GIT_LISTING_CAP {
        // Git's words were cut inside this one.
        sections.pop();
    }
    let mut files: HashMap<String, Vec<Hunk>> = HashMap::new();
    for (name, reading) in sections {
        files.entry(name.to_owned()).or_default().extend(reading.hunks);
    }
    files
}

/// Reads `git diff --raw --numstat -z`: every file's status, then every file's line counts.
fn changed_files(listed: &str) -> Vec<ChangedFile> {
    let mut files: HashMap<String, ChangedFile> = HashMap::new();
    let mut parts = listed.split('\0');
    while let Some(part) = parts.next() {
        if let Some(raw) = part.strip_prefix(':') {
            let status = raw.rsplit(' ').next().unwrap_or_default();
            let Some(mut path) = parts.next() else { break };
            let mut from = None;
            let status = match status.chars().next() {
                Some('A') => ChangeStatus::Added,
                Some('D') => ChangeStatus::Deleted,
                Some('R') => {
                    from = Some(path.to_owned());
                    let Some(new) = parts.next() else { break };
                    path = new;
                    ChangeStatus::Renamed
                }
                _ => ChangeStatus::Modified,
            };
            let file = ChangedFile {
                path: path.to_owned(),
                from,
                status,
                added: 0,
                removed: 0,
                binary: false,
            };
            files.insert(path.to_owned(), file);
            continue;
        }
        let mut counts = part.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (counts.next(), counts.next(), counts.next()) else {
            continue;
        };
        // A renamed file has its two paths in parts of their own.
        let path = match path {
            "" => parts.nth(1).unwrap_or_default(),
            path => path,
        };
        if let Some(file) = files.get_mut(path) {
            file.binary = added == "-";
            file.added = added.parse().unwrap_or_default();
            file.removed = removed.parse().unwrap_or_default();
        }
    }
    let mut files: Vec<ChangedFile> = files.into_values().collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// Where a hunk starts and how many lines it has: `12,3`, or `12` for one line.
fn hunk_range(text: &str) -> Option<(u32, u32)> {
    match text.split_once(',') {
        Some((start, lines)) => Some((start.parse().ok()?, lines.parse().ok()?)),
        None => Some((text.parse().ok()?, 1)),
    }
}

/// `@@ -1,2 +3,4 @@ fn a()`, with no lines yet.
fn hunk_header(line: &str) -> Option<Hunk> {
    let (ranges, heading) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let ((old_start, old_lines), (new_start, new_lines)) = (hunk_range(old)?, hunk_range(new)?);
    Some(Hunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        heading: Some(heading.trim().to_owned()).filter(|heading| !heading.is_empty()),
        lines: Vec::new(),
    })
}

/// Reads the hunks of a patch, line by line. A hunk's own header says how many lines it has, so a line that looks like a
/// header is none.
#[derive(Default)]
struct Reading {
    hunks: Vec<Hunk>,
    /// The lines the last hunk still has, on each side.
    old: u32,
    new: u32,
}

impl Reading {
    fn inside(&self) -> bool {
        self.old > 0 || self.new > 0
    }

    fn line(&mut self, line: &str) {
        let inside = self.inside();
        match self.hunks.last_mut() {
            Some(hunk) if inside || line.starts_with('\\') => {
                let (old, new) = match line.as_bytes().first() {
                    Some(b'-') => (1, 0),
                    Some(b'+') => (0, 1),
                    Some(b'\\') => (0, 0),
                    _ => (1, 1),
                };
                self.old = self.old.saturating_sub(old);
                self.new = self.new.saturating_sub(new);
                hunk.lines.push(line.to_owned());
            }
            _ => {
                if let Some(hunk) = hunk_header(line) {
                    (self.old, self.new) = (hunk.old_lines, hunk.new_lines);
                    self.hunks.push(hunk);
                }
            }
        }
    }
}

/// The hunks of one file's patch.
fn hunks(patch: &str) -> Vec<Hunk> {
    let mut reading = Reading::default();
    patch.split_terminator('\n').for_each(|line| reading.line(line));
    reading.hunks
}

pub fn total(files: &[ChangedFile]) -> DiffTotal {
    files.iter().fold(DiffTotal::default(), |total, file| DiffTotal {
        files: total.files + 1,
        added: total.added.saturating_add(file.added),
        removed: total.removed.saturating_add(file.removed),
    })
}

/// The changes of the file `path`. `compared`: None in a folder with no repository.
pub(super) fn diff(root: &Path, compared: Option<&Compared>, path: &str, most: u32) -> Found<GetSessionDiffAnswer> {
    let place = resolve_link(root, path)?;
    let unchanged = GetSessionDiffAnswer {
        file: None,
        hunks: Vec::new(),
    };
    let on_disk = || match place.full.symlink_metadata() {
        Ok(found) if found.is_dir() => Err(Problem::argument("path", format!("{path} is not a file."))),
        Ok(_) => Ok(unchanged.clone()),
        Err(_) => Err(Problem::no_file(path)),
    };
    let Some(compared) = compared else {
        return on_disk();
    };
    // The path as git names it. One outside the repository did not change in it.
    let Some(path) = place.relative.strip_prefix(&compared.prefix) else {
        return on_disk();
    };
    let (from, to) = compared.trees()?;
    let files = compared.files(&from, &to)?;
    let named = |file: &&ChangedFile| file.path == path;
    let renamed = |file: &&ChangedFile| file.from.as_deref() == Some(path);
    let Some(file) = files.iter().find(named).or_else(|| files.iter().find(renamed)) else {
        // A file that both sides have may be gone from the disk by now.
        let object = format!("{to}:./{path}");
        let in_both = git::git(&compared.dir, &["cat-file", "-t", &object]).is_ok_and(|kind| kind == "blob");
        return if in_both { Ok(unchanged) } else { on_disk() };
    };
    let hunks = match file.binary {
        true => Vec::new(),
        false => compared.hunks(&from, &to, file)?,
    };
    if size_of(&hunks) > most as usize {
        let mut problem = Problem::new("diff_too_large", format!("The changes are over {most} bytes."));
        problem.details = vec![("added", file.added.into()), ("removed", file.removed.into())];
        return Err(problem);
    }
    Ok(GetSessionDiffAnswer {
        file: Some(compared.placed(file.clone())),
        hunks,
    })
}

/// The session's folder, or the repository right inside it.
pub(super) fn repo_folder(root: &Path, repo: Option<&str>) -> Found<PathBuf> {
    match repo {
        None => Ok(root.to_path_buf()),
        Some(repo) => crate::child_repo(root, repo).map_err(|reason| Problem::argument("repo", reason)),
    }
}

/// The first parent of a commit, or the empty tree, and the commit.
fn commit(dir: &Path, id: &str) -> Found<(String, String)> {
    let none = || Problem::argument("against", format!("There is no commit {id}."));
    // More than an id, such as `HEAD` or a range, is none.
    if !(4..=64).contains(&id.len()) || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(none());
    }
    let find = |name: String| git::git(dir, &["rev-parse", "--verify", "--quiet", &name]).ok();
    let commit = find(format!("{id}^{{commit}}")).ok_or_else(none)?;
    let parent = find(format!("{commit}^1^{{commit}}")).map_or_else(|| empty_tree(dir), Ok);
    Ok((parent.map_err(git_said)?, commit))
}

impl Workbench {
    /// What `against` compares in the session's folder `root`, or in the repository `repo` inside it. None: nothing,
    /// such as with no repository.
    pub(super) fn compared(
        &self,
        session: &str,
        root: &Path,
        against: &Against,
        repo: Option<&str>,
    ) -> Found<Option<Compared>> {
        // Before the folder counts, so a turn the session does not have is never "no changes".
        let turn = match against {
            Against::Turn { turn } => Some(span(self.reader(), session, turn).map_err(|error| match error {
                TurnError::NotFound => Problem::of("turn_not_found", "against", "The session has no such turn."),
                _ => Problem::failed("This computer could not read the session."),
            })?),
            Against::Session | Against::Commit { .. } | Against::Base | Against::Head => None,
        };
        let dir = &repo_folder(root, repo)?;
        if !git::in_repo(dir) {
            return Ok(None);
        }
        let compared = |from: String, to: Option<String>| {
            Ok(Some(Compared {
                dir: dir.clone(),
                prefix: repo.map(|repo| format!("{repo}/")).unwrap_or_default(),
                from,
                to,
            }))
        };
        let last_commit = || head(dir).map_or_else(|| empty_tree(dir), Ok).map_err(git_said);
        let record = || self.record(session).map_err(Problem::failed);
        // Only the session's own folder has a worktree's base.
        let recorded = |record: &crate::store::ThreadRecord| {
            let worktree = record.summary.worktree.as_ref().filter(|_| repo.is_none());
            worktree.map(|worktree| worktree.base.clone())
        };
        let names = || git::refs(dir, &checkpoint_prefix(session)).map_err(git_said);
        let Some(turn) = turn else {
            return match against {
                Against::Head => compared(last_commit()?, None),
                Against::Commit { id } => {
                    let (from, to) = commit(dir, id)?;
                    compared(from, Some(to))
                }
                Against::Session => {
                    let (names, record) = (names()?, record()?);
                    if names.is_empty() {
                        return Ok(None);
                    }
                    let (from, last) = session_refs(dir, &names, recorded(&record).as_deref()).map_err(git_said)?;
                    // The checkpoint of a turn comes a moment after its end.
                    let working = self.is_live(session) && record.summary.status != ThreadStatus::Idle;
                    let behind = working || self.pending_checkpoint(session).is_some();
                    compared(from, (!behind).then_some(last))
                }
                // A branch with no other to compare with is its own base: what is not committed is what changed.
                _ => match base_branch(dir, recorded(&record()?).as_deref()).zip(head(dir)) {
                    Some((base, head)) => compared(git::merge_base(dir, &base, &head).map_err(git_said)?, None),
                    None => compared(last_commit()?, None),
                },
            };
        };
        let names = names()?;
        let unrecorded = || Problem::argument("against", "That turn's changes were not recorded.");
        match turn {
            Span::Nothing => Ok(None),
            Span::Running => compared(names.last().ok_or_else(unrecorded)?.clone(), None),
            Span::Ended { end, last } => match turn_refs(&names, end) {
                Ok((from, to)) => compared(from, Some(to)),
                // Its checkpoint comes in a moment: every other one is from before it.
                Err(_) if last => compared(names.last().ok_or_else(unrecorded)?.clone(), None),
                Err(_) => Err(unrecorded()),
            },
        }
    }

    /// The changed files. `most`: the most in a page.
    pub async fn session_changes(&self, args: GetSessionChangesArgs, most: u32) -> Found<GetSessionChangesAnswer> {
        let (workbench, session) = (self.clone(), args.session.clone());
        let size = page_size(args.limit, most);
        self.in_folder(&session, move |root| {
            let files = match workbench.compared(&args.session, root, &args.against, args.repo.as_deref())? {
                Some(compared) => {
                    let (from, to) = compared.trees()?;
                    let files = compared.files(&from, &to)?.into_iter();
                    files.map(|file| compared.placed(file)).collect()
                }
                None => Vec::new(),
            };
            let total = total(&files);
            let (files, next) = page(files, args.cursor.as_deref(), size, |file| &file.path);
            Ok(GetSessionChangesAnswer { files, total, next })
        })
        .await
    }

    /// The changed files with their hunks. `most_files` and `most_bytes`: the most in a page.
    pub async fn session_diffs(
        &self,
        args: ListSessionDiffsArgs,
        most_files: u32,
        most_bytes: u32,
    ) -> Found<ListSessionDiffsAnswer> {
        let (workbench, session) = (self.clone(), args.session.clone());
        let size = page_size(args.limit, most_files);
        self.in_folder(&session, move |root| {
            let compared = workbench.compared(&args.session, root, &args.against, args.repo.as_deref())?;
            let Some(compared) = compared else {
                return Ok(ListSessionDiffsAnswer {
                    diffs: Vec::new(),
                    next: None,
                });
            };
            let trees = compared.trees()?;
            let mut files = compared.files(&trees.0, &trees.1)?;
            if let Some(cursor) = &args.cursor {
                files.retain(|file| format!("{}{}", compared.prefix, file.path) > *cursor);
            }
            let left = files.len();
            let diffs = compared.page_of_diffs(&trees, files, size, most_bytes as usize)?;
            let next = diffs.last().filter(|_| diffs.len() < left);
            Ok(ListSessionDiffsAnswer {
                next: next.map(|last| last.file.path.clone()),
                diffs,
            })
        })
        .await
    }
}

/// The changed files of a session, for a watch: the whole list, again after each change of it and after each move of
/// git's own state, such as a push.
pub struct ChangesFeed {
    args: WatchSessionChangesArgs,
    /// The state of the last look, when it was read whole.
    state: Option<String>,
    /// What the list this gave last compared ([`Compared::contents`]). An edit can keep every count, so equal lists can
    /// hide a change.
    shown: Option<String>,
    git: GitMoves,
    /// Git's state moved since the last list this gave.
    git_moved: bool,
}

impl ChangesFeed {
    pub fn new(args: WatchSessionChangesArgs) -> ChangesFeed {
        ChangesFeed {
            args,
            state: None,
            shown: None,
            git: GitMoves::default(),
            git_moved: false,
        }
    }

    /// The list, when some file or git's own state changed since this gave the last one. It reads files and runs git,
    /// so it blocks.
    pub fn next(&mut self, workbench: &Workbench) -> Found<Option<Vec<ChangedFile>>> {
        let WatchSessionChangesArgs { session, against, repo } = &self.args;
        let root = workbench.session_folder(session)?;
        self.git_moved |= self.git.moved(&repo_folder(&root, repo.as_deref())?, || {
            let record = workbench.record(session).ok().filter(|_| repo.is_none());
            record?.summary.worktree.map(|worktree| worktree.base)
        });
        let compared = workbench.compared(session, &root, against, repo.as_deref())?;
        let state = match &compared {
            Some(compared) => compared.state()?,
            None => String::new(),
        };
        if self.state.as_ref() == Some(&state) && !self.git_moved {
            return Ok(None);
        }
        let (contents, files) = match &compared {
            Some(compared) => {
                let trees = compared.trees()?;
                let contents = compared.contents(&trees)?;
                let files = match self.shown.as_ref() == Some(&contents) && !self.git_moved {
                    true => Vec::new(),
                    false => {
                        let files = compared.files(&trees.0, &trees.1)?.into_iter();
                        files.map(|file| compared.placed(file)).collect()
                    }
                };
                (contents, files)
            }
            None => Default::default(),
        };
        // Read before the list, so a change meanwhile makes the next state another one.
        self.state = Some(state);
        if self.shown.as_ref() == Some(&contents) && !self.git_moved {
            return Ok(None);
        }
        self.git_moved = false;
        self.shown = Some(contents);
        Ok(Some(files))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_removed_line_that_looks_like_a_header_stays_in_its_hunk() {
        let patch = "diff --git a/a.sql b/a.sql\n--- a/a.sql\n+++ b/a.sql\n@@ -1,2 +1 @@ x\n--- a comment\n \r\n\
                     @@ -9 +8 @@\n-old\n\\ No newline at end of file\n+new\n\\ No newline at end of file\n";
        let read = hunks(patch);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].lines, ["--- a comment", " \r"]);
        assert_eq!((read[0].heading.as_deref(), &read[1].heading), (Some("x"), &None));
        assert_eq!((read[1].old_start, read[1].new_start, read[1].new_lines), (9, 8, 1));
        assert_eq!(read[1].lines.len(), 4);

        // The same in a patch of two files, where the first one became a link.
        let link = "diff --git a/a.sql b/a.sql\nnew file mode 120000\n--- /dev/null\n+++ b/a.sql\n@@ -0,0 +1 @@\n\
                    +diff --git a/b b/b\ndiff --git a/b b/b\nold mode 100644\nnew mode 100755\n";
        let read = sections(&format!("{patch}{link}"));
        assert_eq!(read.len(), 2);
        assert_eq!(read["diff --git a/a.sql b/a.sql"].len(), 3);
        assert!(read["diff --git a/b b/b"].is_empty());
    }
}
