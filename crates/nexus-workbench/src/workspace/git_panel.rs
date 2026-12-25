//! The git state of a session's folder, and the actions on it. The workbench's own git panel does the work.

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
use crate::turn_results::wire_time;
use crate::{Workbench, git};

/// The newest commits of a branch in its state.
const COMMITS: usize = 100;

/// What git, or the workbench before it, would not do. The person reads why.
fn git_failed(output: impl Into<String>) -> Problem {
    let mut problem = Problem::new("git_failed", "Git did not do this.");
    problem.details = vec![("output", output.into().into())];
    problem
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
    /// The state of the session's folder, or of the repository `repo` right inside it.
    pub async fn session_git(&self, session: &str, repo: Option<&str>) -> Found<SessionGit> {
        let folder = repo_folder(&self.session_folder(session)?, repo)?;
        let state = self.git_state(session, repo).await.map_err(Problem::failed)?;
        // `repos` is there only in a folder that is in no repository.
        let repository = state.repos.is_none();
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
            folder: Some(state.path),
        })
    }

    /// Runs one action, in the repository `repo` when there is one, then answers the state after it.
    pub async fn run_session_git(&self, session: &str, repo: Option<&str>, action: GitAction) -> Found<SessionGit> {
        let folder = repo_folder(&self.session_folder(session)?, repo)?;
        let within = folder.clone();
        let in_repo = nexus_task::spawn_blocking(move || git::in_repo(&within));
        if !in_repo.await.map_err(|error| Problem::failed(error.to_string()))? {
            return Err(git_failed("The session's folder has no git repository."));
        }
        let done = match action {
            GitAction::Commit { message } => {
                if message.trim().is_empty() {
                    return Err(git_failed("Write a commit message."));
                }
                self.commit(session, repo, &message, false).await.map(drop)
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
            GitAction::CreateBranch { name } => self.create_branch(session, repo, &name).await.map(drop),
            GitAction::SwitchBranch { name } => self.switch_branch(session, repo, &name).await.map(drop),
        };
        done.map_err(git_failed)?;
        self.session_git(session, repo).await
    }

    /// Commits every change, pushes the session's own branch and opens its pull request. `path` finds the CLI of the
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
        let url = self.pull_request_url(&args.session, &args.title, &args.body, path, footer.as_ref());
        let url = url.await.map_err(git_failed)?;
        Ok(OpenSessionPullRequestAnswer {
            number: number(&url),
            url,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn a_pull_request_has_the_number_of_its_address() {
        assert_eq!(number("https://github.com/a/pull/pull/12#issuecomment-3"), Some(12));
        assert_eq!(number("https://gitlab.com/a/b/-/merge_requests/7"), Some(7));
        assert_eq!(number("https://example.com/a/b"), None);
    }
}
