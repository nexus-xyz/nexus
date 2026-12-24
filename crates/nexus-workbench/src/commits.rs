//! The commits of a session's folder, and what the words of a commit or a pull request are drafted from.

use std::path::{Path, PathBuf};

use crate::{GitState, REVIEW_NO_PUSH, Result, ThreadStatus, Workbench, commit_files, draft, git, read_git};

impl Workbench {
    /// Commits everything that changed in the session's folder (or `repo` inside it) as `message` (the person's own git
    /// identity, so their hooks run), then pushes its branch when `push`. An empty message with `push` only pushes.
    /// Fails mid-turn.
    pub async fn commit(&self, thread_id: &str, repo: Option<&str>, message: &str, push: bool) -> Result<GitState> {
        self.commit_files(thread_id, repo, message, push, None).await
    }

    /// [`commit`](Self::commit), of only `files` when there are some: paths in the folder that it commits
    /// ([`commit_files`]).
    pub async fn commit_files(
        &self,
        thread_id: &str,
        repo: Option<&str>,
        message: &str,
        push: bool,
        files: Option<Vec<String>>,
    ) -> Result<GitState> {
        let record = self.record(thread_id)?;
        let dir = self.git_folder(thread_id, repo)?;
        if self.is_live(thread_id) && record.summary.status != ThreadStatus::Idle {
            return Err("Wait for the agent to finish its turn.".into());
        }
        let message = message.trim().to_string();
        if message.is_empty() && !push {
            return Err("Write a commit message.".into());
        }
        let own = repo.is_none() && record.summary.worktree.is_some();
        if push && repo.is_none() && record.summary.worktree.as_ref().is_some_and(|w| w.review.is_some()) {
            return Err(REVIEW_NO_PUSH.into());
        }
        let marked = self.inner.host.marks_commits().await;
        nexus_task::spawn_blocking(move || {
            match files {
                _ if message.is_empty() => {}
                Some(files) => git::commit_some(&dir, &message, &files, marked)?,
                None => {
                    if !git::commit_all(&dir, &message, marked)? && !push {
                        return Err("Nothing to commit.".to_string());
                    }
                }
            }
            if push {
                let branch = git::checked_out(&dir).ok_or_else(|| "Check out a branch to push.".to_string())?;
                git::push(&dir, &branch)?;
            }
            Ok(read_git(&dir, own))
        })
        .await
        .map_err(|error| error.to_string())?
    }

    /// What a draft of the commit message (`kind` Commit: the session's folder, or `repo` inside it) or of the pull
    /// request's title and description (the session's own worktree) is written from: the change, the repository's
    /// recent subjects and its pull request template. An error when there is nothing to describe.
    pub async fn draft_context(
        &self,
        thread_id: &str,
        repo: Option<&str>,
        kind: draft::Kind,
    ) -> Result<draft::Context> {
        self.draft_context_of(thread_id, repo, kind, None).await
    }

    /// [`draft_context`](Self::draft_context), for a commit of only `files` when there are some, or a pull request that
    /// commits only these.
    pub async fn draft_context_of(
        &self,
        thread_id: &str,
        repo: Option<&str>,
        kind: draft::Kind,
        files: Option<Vec<String>>,
    ) -> Result<draft::Context> {
        let record = self.record(thread_id)?;
        let dir = match kind {
            draft::Kind::Commit => self.git_folder(thread_id, repo)?,
            draft::Kind::PullRequest => {
                let worktree = record
                    .summary
                    .worktree
                    .as_ref()
                    .filter(|worktree| !worktree.removed)
                    .ok_or_else(|| "Only a session with its own worktree opens a pull request.".to_string())?;
                PathBuf::from(&worktree.path)
            }
        };
        // What the worktree was made from, for a pull request whose base was never recorded (`open_pull_request`).
        let made_from = record.summary.worktree.as_ref().map(|worktree| worktree.base.clone());
        nexus_task::spawn_blocking(move || draft_context_in(&dir, kind, made_from, files))
            .await
            .map_err(|error| error.to_string())?
    }
}

/// [`Workbench::draft_context`]'s reading, in `dir`.
pub(crate) fn draft_context_in(
    dir: &Path,
    kind: draft::Kind,
    made_from: Option<String>,
    files: Option<Vec<String>>,
) -> Result<draft::Context> {
    let branch = git::checked_out(dir);
    let (picked, mut untracked) = match (&files, kind) {
        (Some(files), draft::Kind::Commit) => {
            let (diff, cut, untracked) = commit_files::patch(dir, files, draft::DIFF_CAP)?;
            (Some((diff, cut)), untracked)
        }
        // The new ones among them are in the diff.
        (Some(_), draft::Kind::PullRequest) => (None, vec![]),
        (None, _) => (None, git::untracked_files(dir)?),
    };
    untracked.truncate(draft::UNTRACKED_NAMES);
    let mut context = draft::Context {
        kind,
        branch: branch.clone(),
        base: None,
        subjects: vec![],
        commits: vec![],
        template: None,
        diff: String::new(),
        cut: false,
        untracked,
    };
    match kind {
        draft::Kind::Commit => {
            context.subjects = git::subjects(dir, "HEAD", draft::STYLE_SUBJECTS);
            // A repository with no commit yet has no HEAD to compare with: its files are all untracked.
            if let Some(picked) = picked {
                (context.diff, context.cut) = picked;
            } else if !context.subjects.is_empty() {
                (context.diff, context.cut) = git::patch_since(dir, "HEAD", draft::DIFF_CAP)?;
            }
            if context.diff.is_empty() && context.untracked.is_empty() {
                return Err("Nothing to commit.".into());
            }
        }
        draft::Kind::PullRequest => {
            let base = branch
                .as_deref()
                .and_then(|branch| git::base_ref(dir, branch))
                .or(made_from)
                .ok_or_else(|| "This branch has no base to compare with.".to_string())?;
            let start = git::merge_base(dir, &base, "HEAD")?;
            context.commits = git::subjects(dir, &format!("{start}..HEAD"), draft::BRANCH_COMMITS);
            context.commits.reverse();
            context.subjects = git::subjects(dir, &base, draft::STYLE_SUBJECTS);
            (context.diff, context.cut) = match files {
                Some(files) => commit_files::branch_patch(dir, &start, &files, draft::DIFF_CAP)?,
                None => git::patch_since(dir, &start, draft::DIFF_CAP)?,
            };
            context.template = git::pull_request_template(dir, draft::TEMPLATE_CAP);
            if context.diff.is_empty() && context.untracked.is_empty() && context.commits.is_empty() {
                return Err(format!(
                    "Nothing to describe yet: this branch has no changes against {base}."
                ));
            }
            context.base = Some(base);
        }
    }
    Ok(context)
}
