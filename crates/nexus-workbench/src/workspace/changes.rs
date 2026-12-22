//! What changed in a session's folder: against its last commit, against the base of its branch, or in one turn. Git
//! compares two trees, and a tree of the files as they are now is a snapshot ([`git::snapshot`]), as for a checkpoint:
//! new files are in it, and what git ignores is not.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nexus_protocol::workspace::{
    Against, ChangeStatus, ChangedFile, DiffTotal, GetSessionChangesAnswer, GetSessionChangesArgs,
    GetSessionDiffAnswer, Hunk,
};

use super::path::resolve_link;
use super::{Found, Problem, page, page_size};
use crate::changes_source::{checkpoint_prefix, turn_refs};
use crate::diff_source::{base_branch, empty_tree, head};
use crate::turn_results::{Span, TurnError, span};
use crate::{Workbench, git};

/// Two states of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Compared {
    dir: PathBuf,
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

    /// The changed files, by path.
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

    /// One file's hunks.
    fn hunks(&self, from: &str, to: &str, file: &ChangedFile) -> Found<Vec<Hunk>> {
        let mut args = vec![
            "--literal-pathspecs",
            "-c",
            git::KEEP_BLANK_CONTEXT,
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--relative",
            "--unified=3",
            "--inter-hunk-context=0",
            from,
            to,
            "--",
            &file.path,
        ];
        args.extend(file.from.as_deref());
        let patch = git::git_untrimmed(&self.dir, &args, &[]).map_err(git_said)?;
        Ok(hunks(&patch))
    }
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
    let (ranges, _) = line.strip_prefix("@@ -")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let ((old_start, old_lines), (new_start, new_lines)) = (hunk_range(old)?, hunk_range(new)?);
    Some(Hunk {
        old_start,
        old_lines,
        new_start,
        new_lines,
        lines: Vec::new(),
    })
}

/// The hunks of a patch. A hunk's own header says how many lines it has, so a line that looks like a header is none.
fn hunks(patch: &str) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let (mut old, mut new) = (0, 0);
    for line in patch.split_terminator('\n') {
        let inside = old > 0 || new > 0;
        match hunks.last_mut() {
            Some(hunk) if inside || line.starts_with('\\') => {
                match line.as_bytes().first() {
                    Some(b'-') => old -= u32::from(old > 0),
                    Some(b'+') => new -= u32::from(new > 0),
                    Some(b'\\') => {}
                    _ => {
                        old -= u32::from(old > 0);
                        new -= u32::from(new > 0);
                    }
                }
                hunk.lines.push(line.to_owned());
            }
            _ => {
                if let Some(hunk) = hunk_header(line) {
                    (old, new) = (hunk.old_lines, hunk.new_lines);
                    hunks.push(hunk);
                }
            }
        }
    }
    hunks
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
    let (from, to) = compared.trees()?;
    let files = compared.files(&from, &to)?;
    let named = |file: &&ChangedFile| file.path == place.relative;
    let renamed = |file: &&ChangedFile| file.from.as_ref() == Some(&place.relative);
    let Some(file) = files.iter().find(named).or_else(|| files.iter().find(renamed)) else {
        // A file that both sides have may be gone from the disk by now.
        let object = format!("{to}:./{}", place.relative);
        let in_both = git::git(&compared.dir, &["cat-file", "-t", &object]).is_ok_and(|kind| kind == "blob");
        return if in_both { Ok(unchanged) } else { on_disk() };
    };
    let hunks = match file.binary {
        true => Vec::new(),
        false => compared.hunks(&from, &to, file)?,
    };
    let size: usize = hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .map(|line| line.len() + 1)
        .sum();
    if size > most as usize {
        let mut problem = Problem::new("diff_too_large", format!("The changes are over {most} bytes."));
        problem.details = vec![("added", file.added.into()), ("removed", file.removed.into())];
        return Err(problem);
    }
    Ok(GetSessionDiffAnswer {
        file: Some(file.clone()),
        hunks,
    })
}

impl Workbench {
    /// What `against` compares in the session's folder `root`. None: nothing, such as with no repository.
    pub(super) fn compared(&self, session: &str, root: &Path, against: &Against) -> Found<Option<Compared>> {
        // Before the folder counts, so a turn the session does not have is never "no changes".
        let turn = match against {
            Against::Turn { turn } => Some(span(self.reader(), session, turn).map_err(|error| match error {
                TurnError::NotFound => Problem::of("turn_not_found", "against", "The session has no such turn."),
                _ => Problem::failed("This computer could not read the session."),
            })?),
            Against::Base | Against::Head => None,
        };
        if !git::in_repo(root) {
            return Ok(None);
        }
        let compared = |from: String, to: Option<String>| {
            Ok(Some(Compared {
                dir: root.to_path_buf(),
                from,
                to,
            }))
        };
        let last_commit = || head(root).map_or_else(|| empty_tree(root), Ok).map_err(git_said);
        let Some(turn) = turn else {
            if *against == Against::Head {
                return compared(last_commit()?, None);
            }
            let record = self.record(session).map_err(Problem::failed)?;
            let recorded = record.summary.worktree.map(|worktree| worktree.base);
            // A branch with no other to compare with is its own base: what is not committed is what changed.
            let base = base_branch(root, recorded.as_deref()).zip(head(root));
            return match base {
                Some((base, head)) => compared(git::merge_base(root, &base, &head).map_err(git_said)?, None),
                None => compared(last_commit()?, None),
            };
        };
        let names = git::refs(root, &checkpoint_prefix(session)).map_err(git_said)?;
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
            let files = match workbench.compared(&args.session, root, &args.against)? {
                Some(compared) => {
                    let (from, to) = compared.trees()?;
                    compared.files(&from, &to)?
                }
                None => Vec::new(),
            };
            let total = total(&files);
            let (files, next) = page(files, args.cursor.as_deref(), size, |file| &file.path);
            Ok(GetSessionChangesAnswer { files, total, next })
        })
        .await
    }
}

/// The changed files of a session, for a watch: the whole list, again after each change of it.
pub struct ChangesFeed {
    session: String,
    against: Against,
    /// The state of the last look, when it was read whole.
    state: Option<String>,
    /// What the list this gave last compared ([`Compared::contents`]). An edit can keep every count, so equal lists can
    /// hide a change.
    shown: Option<String>,
}

impl ChangesFeed {
    pub fn new(session: String, against: Against) -> ChangesFeed {
        ChangesFeed {
            session,
            against,
            state: None,
            shown: None,
        }
    }

    /// The list, when some file changed since this gave the last one. It reads files and runs git, so it blocks.
    pub fn next(&mut self, workbench: &Workbench) -> Found<Option<Vec<ChangedFile>>> {
        let root = workbench.session_folder(&self.session)?;
        let compared = workbench.compared(&self.session, &root, &self.against)?;
        let state = match &compared {
            Some(compared) => compared.state()?,
            None => String::new(),
        };
        if self.state.as_ref() == Some(&state) {
            return Ok(None);
        }
        let (contents, files) = match &compared {
            Some(compared) => {
                let trees = compared.trees()?;
                let contents = compared.contents(&trees)?;
                let files = match self.shown.as_ref() == Some(&contents) {
                    true => Vec::new(),
                    false => compared.files(&trees.0, &trees.1)?,
                };
                (contents, files)
            }
            None => Default::default(),
        };
        // Read before the list, so a change meanwhile makes the next state another one.
        self.state = Some(state);
        if self.shown.as_ref() == Some(&contents) {
            return Ok(None);
        }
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
        assert_eq!((read[1].old_start, read[1].new_start, read[1].new_lines), (9, 8, 1));
        assert_eq!(read[1].lines.len(), 4);
    }
}
