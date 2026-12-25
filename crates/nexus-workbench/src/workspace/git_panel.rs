//! The git state of a session's folder, and the actions on it. The workbench's own git panel does the work.

use std::path::PathBuf;

use nexus_protocol::git_setup::{DraftKind, DraftSessionTextAnswer, DraftSessionTextArgs, GitIdentity, GitRemote};
use nexus_protocol::wire::Seq;
use nexus_protocol::workspace::{
    Commit, DiffTotal, GitAction, OpenSessionPullRequestAnswer, OpenSessionPullRequestArgs, Repository, SessionGit,
    Tracking,
};

use super::changes::repo_folder;
use super::{Found, Problem};
use crate::attribution::PrFooter;
use crate::changes_source::changed_turns;
use crate::diff_source::{base_branch, commits};
use crate::pushed_branches::repository_of;
use crate::turn_results::wire_time;
use crate::{GitState, REVIEW_NO_PUSH, ThreadStatus, Workbench, draft, draft_write, git, read_git};

/// The newest commits of a branch in its state.
const COMMITS: usize = 100;

/// What git, or the workbench before it, would not do. The person reads why.
fn git_failed(output: impl Into<String>) -> Problem {
    let mut problem = Problem::new("git_failed", "Git did not do this.");
    let output = output.into();
    let nobody = output == git::NO_IDENTITY;
    problem.details = vec![("output", output.into())];
    if nobody {
        problem.details.push(("reason", "noIdentity".into()));
    }
    problem
}

/// A remote as the protocol names it. A URL is never told: it can hold a password.
fn remote((name, url): (String, String)) -> GitRemote {
    let (host, repository) = repository_of(&url).unzip();
    GitRemote { name, host, repository }
}

fn tracking(other: git::Tracking) -> Tracking {
    Tracking {
        name: other.name,
        ahead: other.ahead,
        behind: other.behind,
    }
}

fn total(stat: git::Stat) -> DiffTotal {
    DiffTotal {
        files: stat.files,
        added: stat.insertions,
        removed: stat.deletions,
    }
}

/// The number at the end of a pull request's address, or of a merge request's.
fn number(url: &str) -> Option<u32> {
    let (_, rest) = url
        .rsplit_once("/pull/")
        .or_else(|| url.rsplit_once("/merge_requests/"))?;
    let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

impl Workbench {
    /// Commits everything that changed in the session's folder (or `repo` inside it) as `message` (the person's own git
    /// identity, so their hooks run), then pushes its branch when `push`. An empty message with `push` only pushes.
    /// Fails mid-turn.
    pub async fn commit(
        &self,
        thread_id: &str,
        repo: Option<&str>,
        message: &str,
        push: bool,
    ) -> crate::Result<GitState> {
        self.commit_files(thread_id, repo, message, push, None).await
    }

    /// [`commit`](Self::commit), of only `files` when there are some: paths in the folder that it commits
    /// ([`crate::commit_files`]).
    pub async fn commit_files(
        &self,
        thread_id: &str,
        repo: Option<&str>,
        message: &str,
        push: bool,
        files: Option<Vec<String>>,
    ) -> crate::Result<GitState> {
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
    ) -> crate::Result<draft::Context> {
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
    ) -> crate::Result<draft::Context> {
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
        nexus_task::spawn_blocking(move || crate::commits::draft_context_in(&dir, kind, made_from, files))
            .await
            .map_err(|error| error.to_string())?
    }

    /// The state of the session's folder, or of the repository `repo` right inside it.
    pub async fn session_git(&self, session: &str, repo: Option<&str>) -> Found<SessionGit> {
        let folder = repo_folder(&self.session_folder(session)?, repo)?;
        let state = self.git_state(session, repo).await.map_err(Problem::failed)?;
        // `repos` is there only in a folder that is in no repository.
        let repository = state.repos.is_none();
        let remotes = repository.then(|| git::named_remotes(&folder).into_iter().map(remote).collect());
        let (commits, base_branch, recorded_turns) = match repository {
            true => {
                let record = self.record(session).map_err(Problem::failed)?;
                let worktree = record.summary.worktree.filter(|_| repo.is_none());
                let id = session.to_owned();
                self.in_folder(session, move |_| {
                    let commits = commits(&folder, COMMITS).map_err(Problem::failed)?;
                    let recorded = worktree.map(|worktree| worktree.base);
                    let turns = changed_turns(&folder, &id).into_iter();
                    Ok((
                        commits,
                        base_branch(&folder, recorded.as_deref()),
                        turns.map(|end| Seq(end.unsigned_abs())).collect(),
                    ))
                })
                .await?
            }
            false => (Vec::new(), None, Vec::new()),
        };
        let commits = commits.into_iter().map(|commit| Commit {
            id: commit.id,
            subject: commit.subject,
            author: commit.author,
            at: wire_time(commit.time.saturating_mul(1000)),
        });
        let repositories = state.repos.unwrap_or_default().into_iter().map(|repo| Repository {
            path: repo.name,
            branch: repo.branch,
            uncommitted: repo.uncommitted.map(total),
        });
        Ok(SessionGit {
            repository,
            branch: state.branch,
            branches: state.branches,
            upstream: state.upstream.map(tracking),
            base: state.base.map(tracking),
            base_branch,
            recorded_turns,
            uncommitted: state.uncommitted.map(total),
            commits: commits.collect(),
            // The workbench keeps the links of a session's pull requests, and not their titles or states.
            pull_requests: Vec::new(),
            repositories: repositories.collect(),
            remotes,
            folder: Some(state.path),
        })
    }

    /// Runs one action, in the repository `repo` when there is one, then answers the state after it.
    pub async fn run_session_git(&self, session: &str, repo: Option<&str>, action: GitAction) -> Found<SessionGit> {
        let folder = repo_folder(&self.session_folder(session)?, repo)?;
        if action == GitAction::Init {
            let made = self.in_folder(session, move |_| git::init(&folder).map_err(git_failed));
            made.await?;
            return self.session_git(session, repo).await;
        }
        let within = folder.clone();
        let in_repo = nexus_task::spawn_blocking(move || git::in_repo(&within));
        if !in_repo.await.map_err(|error| Problem::failed(error.to_string()))? {
            return Err(git_failed("The session's folder has no git repository."));
        }
        let done = match action {
            GitAction::Commit { message, files } => {
                if message.trim().is_empty() {
                    return Err(git_failed("Write a commit message."));
                }
                let done = self.commit_files(session, repo, &message, false, files);
                done.await.map(drop)
            }
            // With no message this commits nothing.
            GitAction::Push => self.commit(session, repo, "", true).await.map(drop),
            // Not `Workbench::fetch`, which a timer calls: it may skip the fetch, and says nothing of a failed one.
            GitAction::Fetch => nexus_task::spawn_blocking(move || git::fetch(&folder))
                .await
                .map_err(|error| Problem::failed(error.to_string()))?,
            GitAction::Pull { rebase } => match self.pull(session, repo, rebase).await {
                Ok(pulled) => match pulled.conflict {
                    None => Ok(()),
                    Some(files) => {
                        let mut problem = git_failed("The rebase stopped on a conflict, so nothing changed.");
                        problem.details.push(("conflicts", files.into()));
                        return Err(problem);
                    }
                },
                Err(error) => Err(error),
            },
            // Done above.
            GitAction::Init => Ok(()),
            GitAction::CreateBranch { name } => self.create_branch(session, repo, &name).await.map(drop),
            GitAction::SwitchBranch { name } => self.switch_branch(session, repo, &name).await.map(drop),
        };
        done.map_err(git_failed)?;
        self.session_git(session, repo).await
    }

    /// The name and email that a commit in the session's folder has, or in the repository `repo` right inside it.
    pub async fn git_identity(&self, session: &str, repo: Option<&str>) -> Found<GitIdentity> {
        let folder = repo_folder(&self.session_folder(session)?, repo)?;
        let settings = self.git_settings();
        self.in_folder(session, move |_| {
            let (name, email) = git::identity_with(&folder, &settings_env(settings.as_deref())).unzip();
            Ok(GitIdentity { name, email })
        })
        .await
    }

    /// Saves the person's name and email for every repository on this computer. It waits for git: call it off the
    /// async threads.
    pub fn set_git_identity(&self, name: &str, email: &str) -> Result<(), String> {
        git::set_identity_with(name, email, &settings_env(self.git_settings().as_deref()))
    }

    /// See [`crate::Config::git_settings`].
    pub fn git_settings(&self) -> Option<String> {
        let settings = self.config().git_settings;
        settings.map(|path| path.to_string_lossy().into_owned())
    }

    /// A model's words for a commit or a pull request, through Gateway with the sign-in of `client`.
    pub async fn draft_session_text(
        &self,
        client: &nexus_client::Client,
        args: DraftSessionTextArgs,
    ) -> Found<DraftSessionTextAnswer> {
        let DraftSessionTextArgs {
            session,
            kind,
            repo,
            files,
        } = args;
        repo_folder(&self.session_folder(&session)?, repo.as_deref())?;
        let kind = match kind {
            DraftKind::Commit => draft::Kind::Commit,
            DraftKind::PullRequest => draft::Kind::PullRequest,
            DraftKind::Other(kind) => return Err(Problem::argument("kind", format!("There is no draft of {kind}."))),
        };
        let context = self.draft_context_of(&session, repo.as_deref(), kind, files).await;
        let context = context.map_err(git_failed)?;
        let of = self.record(&session).map_err(Problem::failed)?.summary;
        let asked = draft_write::asked(of.via, of.model.as_deref());
        let draft = draft_write::write(client, &context, asked).await;
        let draft = draft.map_err(|reason| Problem::new("draft_failed", reason))?;
        Ok(DraftSessionTextAnswer {
            title: draft.title,
            body: draft.body,
        })
    }

    /// Commits every change, or only the named files, pushes the session's own branch and opens its pull request. `path` finds the CLI of the
    /// code's host.
    pub async fn open_session_pull_request(
        &self,
        args: OpenSessionPullRequestArgs,
        path: &str,
    ) -> Found<OpenSessionPullRequestAnswer> {
        self.session_folder(&args.session)?;
        let footer = args.footer.map(|footer| PrFooter {
            text: footer.text,
            own_repos_only: footer.own_repos_only,
        });
        let (title, body) = (&args.title, &args.body);
        let url = self.pull_request_url(&args.session, title, body, path, footer.as_ref(), args.files);
        let url = url.await.map_err(git_failed)?;
        Ok(OpenSessionPullRequestAnswer {
            number: number(&url),
            url,
        })
    }
}

/// With `GIT_CONFIG_GLOBAL`, git reads and writes that file only, and neither `HOME` nor `XDG_CONFIG_HOME` counts.
fn settings_env(settings: Option<&str>) -> Vec<(&'static str, &str)> {
    settings.map(|path| ("GIT_CONFIG_GLOBAL", path)).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::{git_failed, number, remote};
    use crate::git;

    #[test]
    fn a_commit_with_nobody_to_make_it_says_so_in_a_word() {
        let details = git_failed(git::NO_IDENTITY).details;
        assert!(details.contains(&("reason", "noIdentity".into())));
        assert_eq!(git_failed("fatal: something else").details.len(), 1);
    }

    #[test]
    fn a_remote_that_is_a_folder_has_only_its_name() {
        let named = remote(("backup".into(), "/srv/a.git".into()));
        assert_eq!((named.host, named.repository), (None, None));
        let named = remote(("origin".into(), "git@github.com:owner/name.git".into()));
        assert_eq!(named.host.as_deref(), Some("github.com"));
        assert_eq!(named.repository.as_deref(), Some("owner/name"));
    }

    #[test]
    fn a_pull_request_has_the_number_of_its_address() {
        assert_eq!(number("https://github.com/a/pull/pull/12#issuecomment-3"), Some(12));
        assert_eq!(number("https://gitlab.com/a/b/-/merge_requests/7"), Some(7));
        assert_eq!(number("https://example.com/a/b"), None);
    }
}
