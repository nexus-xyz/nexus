//! The git state of a session's folder, and the actions on it. The workbench's own git panel does the work.

use nexus_protocol::workspace::{Commit, DiffTotal, GitAction, SessionGit, Tracking};

use super::{Found, Problem};
use crate::diff_source::commits;
use crate::turn_results::wire_time;
use crate::{Workbench, git};

/// The newest commits of a branch in its state.
const COMMITS: usize = 20;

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

impl Workbench {
    pub async fn session_git(&self, session: &str) -> Found<SessionGit> {
        self.session_folder(session)?;
        let state = self.git_state(session, None).await.map_err(Problem::failed)?;
        // `repos` is there only in a folder that is in no repository.
        let repository = state.repos.is_none();
        let commits = match repository {
            true => {
                self.in_folder(session, |root| commits(root, COMMITS).map_err(Problem::failed))
                    .await?
            }
            false => Vec::new(),
        };
        let commits = commits.into_iter().map(|commit| Commit {
            id: commit.id,
            subject: commit.subject,
            author: commit.author,
            at: wire_time(commit.time.saturating_mul(1000)),
        });
        Ok(SessionGit {
            repository,
            branch: state.branch,
            branches: state.branches,
            upstream: state.upstream.map(tracking),
            base: state.base.map(tracking),
            uncommitted: state.uncommitted.map(|stat| DiffTotal {
                files: stat.files,
                added: stat.insertions,
                removed: stat.deletions,
            }),
            commits: commits.collect(),
            // The workbench keeps the links of a session's pull requests, and not their titles or states.
            pull_requests: Vec::new(),
        })
    }

    /// Runs one action, then answers the state after it.
    pub async fn run_session_git(&self, session: &str, action: GitAction) -> Found<SessionGit> {
        let folder = self.session_folder(session)?;
        if !git::in_repo(&folder) {
            return Err(git_failed("The session's folder has no git repository."));
        }
        let done = match action {
            GitAction::Commit { message } => self.commit(session, None, &message, false).await.map(drop),
            // Not `Workbench::fetch`, which a timer calls: it may skip the fetch, and says nothing of a failed one.
            GitAction::Fetch => nexus_task::spawn_blocking(move || git::fetch(&folder))
                .await
                .map_err(|error| Problem::failed(error.to_string()))?,
            GitAction::Pull => self.pull(session, None, false).await.map(drop),
            GitAction::CreateBranch { name } => self.create_branch(session, None, &name).await.map(drop),
            GitAction::SwitchBranch { name } => self.switch_branch(session, None, &name).await.map(drop),
        };
        done.map_err(git_failed)?;
        self.session_git(session).await
    }
}
