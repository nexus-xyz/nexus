//! The git state of a session's folder, and the actions on it.

use nexus_protocol::ops::{GetSessionGit, OpenSessionPullRequest, RunSessionGit};
use nexus_protocol::workspace::{
    DiffTotal, GetSessionGitArgs, GitAction, OpenSessionPullRequestArgs, PullRequestFooter, RunSessionGitArgs,
    SessionGit, Tracking,
};
use nexus_protocol_client::Client;
use nexus_workbench::attribution::PrFooter;
use nexus_workbench::diff_source::{COMMIT_LIMIT, Commit, DiffTargets};
use nexus_workbench::sync::Pull;
use nexus_workbench::{GitState, Repo, git};
use serde_json::{Value, json};

use super::{CoreWorkspace, Got, Miss, json, picked, text};

/// What git says when a commit has nothing to take.
const NOTHING_TO_COMMIT: &str = "Nothing to commit.";
/// The commit went through, and nothing took the push.
const NOT_PUSHED: &str = "The commit is made, and the push did not start. Push again.";
/// How many letters of a commit's id people read.
const SHORT_ID: usize = 7;

fn stat(total: DiffTotal) -> git::Stat {
    git::Stat {
        files: total.files,
        insertions: total.added,
        deletions: total.removed,
    }
}

fn tracking(other: Tracking) -> git::Tracking {
    git::Tracking {
        name: other.name,
        ahead: other.ahead,
        behind: other.behind,
    }
}

/// The state as the git views read it. An answer without the folder is not for the session's owner.
fn state(git: SessionGit) -> Got<GitState> {
    let repos = git.repositories.into_iter().map(|repo| Repo {
        name: repo.path,
        branch: repo.branch,
        uncommitted: repo.uncommitted.map(stat),
    });
    let repos: Vec<Repo> = repos.collect();
    Ok(GitState {
        path: git.folder.ok_or(Miss::Elsewhere)?,
        branch: git.branch,
        branches: git.branches,
        uncommitted: git.uncommitted.map(stat),
        repos: (!git.repository).then_some(repos),
        upstream: git.upstream.map(tracking),
        base: git.base.map(tracking),
    })
}

/// When a commit was made, in seconds since 1970.
fn seconds(at: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(at).map_or(0, |at| at.timestamp())
}

/// The branch and the commits that the picker offers.
fn targets(git: SessionGit) -> DiffTargets {
    let commits = git.commits.into_iter().take(COMMIT_LIMIT).map(|commit| Commit {
        short: commit.id.chars().take(SHORT_ID).collect(),
        id: commit.id,
        subject: commit.subject,
        author: commit.author,
        time: seconds(&commit.at.0),
    });
    DiffTargets {
        base: git.base_branch,
        commits: commits.collect(),
    }
}

/// What the Changes view shows beside a diff.
#[derive(Debug)]
pub struct GitFacts {
    pub uncommitted: Option<git::Stat>,
    /// The turns whose changes were recorded, by their end events' numbers.
    pub turns: Vec<i64>,
    pub targets: DiffTargets,
}

impl CoreWorkspace {
    /// [`GitFacts`] from one read. None: the server gave none.
    pub(crate) async fn git_facts(&self) -> Option<GitFacts> {
        let mut git = self.git(None).await.ok()?;
        let turns = std::mem::take(&mut git.recorded_turns);
        Some(GitFacts {
            uncommitted: git.uncommitted.map(stat),
            turns: turns
                .into_iter()
                .filter_map(|turn| i64::try_from(turn.0).ok())
                .collect(),
            targets: targets(git),
        })
    }

    pub(super) async fn git(&self, repo: Option<&str>) -> Got<SessionGit> {
        let args = GetSessionGitArgs {
            session: self.session.clone(),
            repo: repo.map(str::to_owned),
        };
        self.read::<GetSessionGit>(&args).await
    }

    async fn act(&self, repo: Option<&str>, action: GitAction) -> Got<SessionGit> {
        let args = RunSessionGitArgs {
            session: self.session.clone(),
            action,
            repo: repo.map(str::to_owned),
            idempotency_key: Client::new_key(),
        };
        self.change::<RunSessionGit>(&args).await
    }

    pub(super) async fn git_state(&self, repo: Option<&str>) -> Got<Value> {
        json(state(self.git(repo).await?)?)
    }

    /// The view asks for this by itself, so a fetch that fails, such as with no network, is no error: the state is as
    /// it was.
    pub(super) async fn fetch(&self, repo: Option<&str>) -> Got<Value> {
        match self.act(repo, GitAction::Fetch).await {
            Ok(git) => json(state(git)?),
            Err(Miss::Elsewhere) => Err(Miss::Elsewhere),
            Err(_) => self.git_state(repo).await,
        }
    }

    /// Commits when there is a message, then pushes when `push`.
    pub(super) async fn commit(&self, repo: Option<&str>, args: &Value) -> Got<Value> {
        let (message, push) = (text(args, "message")?.trim(), args["push"].as_bool().unwrap_or(false));
        let files = picked(args)?;
        if files.is_some() && !self.picks_files() {
            return Err(Miss::Elsewhere);
        }
        let mut committed = false;
        if !message.is_empty() || !push {
            let message = message.to_owned();
            match self.act(repo, GitAction::Commit { message, files }).await {
                Ok(git) if !push => return json(state(git)?),
                Ok(_) => committed = true,
                // There can be older commits to push.
                Err(miss) if push && miss.detail("output").and_then(Value::as_str) == Some(NOTHING_TO_COMMIT) => {}
                Err(miss) => return Err(miss),
            }
        }
        match self.act(repo, GitAction::Push).await {
            Ok(git) => json(state(git)?),
            // The other way would try to commit again.
            Err(Miss::Elsewhere) if committed => Err(Miss::Said(NOT_PUSHED.into())),
            Err(miss) => Err(miss),
        }
    }

    pub(super) async fn switch_branch(&self, repo: Option<&str>, args: &Value) -> Got<Value> {
        let name = text(args, "branch")?.to_owned();
        json(state(self.act(repo, GitAction::SwitchBranch { name }).await?)?)
    }

    pub(super) async fn create_branch(&self, repo: Option<&str>, args: &Value) -> Got<Value> {
        let name = text(args, "branch")?.to_owned();
        json(state(self.act(repo, GitAction::CreateBranch { name }).await?)?)
    }

    pub(super) async fn pull(&self, repo: Option<&str>, args: &Value) -> Got<Value> {
        let rebase = args["rebase"].as_bool().unwrap_or(false);
        let (git, conflict) = match self.act(repo, GitAction::Pull { rebase }).await {
            Ok(git) => (git, None),
            Err(miss) => match miss.detail("conflicts").cloned() {
                // The rebase was undone, so the folder is as it was.
                Some(files) => {
                    let files: Vec<String> = serde_json::from_value(files).unwrap_or_default();
                    (self.git(repo).await?, Some(files))
                }
                None => return Err(miss),
            },
        };
        json(Pull {
            git: state(git)?,
            conflict,
        })
    }

    /// Commits what is there, or only the named files, pushes, and opens the pull request. Answers its address.
    pub(super) async fn open_pull_request(&self, args: &Value) -> Got<Value> {
        let files = picked(args)?;
        if files.is_some() && !self.picks_files() {
            return Err(Miss::Elsewhere);
        }
        let footer: Option<PrFooter> = serde_json::from_value(args["footer"].clone()).map_err(|_| Miss::Elsewhere)?;
        let open = OpenSessionPullRequestArgs {
            session: self.session.clone(),
            title: text(args, "title")?.to_owned(),
            body: args["body"].as_str().unwrap_or_default().to_owned(),
            footer: footer.map(|footer| PullRequestFooter {
                text: footer.text,
                own_repos_only: footer.own_repos_only,
            }),
            files,
            idempotency_key: Client::new_key(),
        };
        let opened = self.change::<OpenSessionPullRequest>(&open).await?;
        Ok(json!({ "url": opened.url }))
    }

    /// `wb_changed_turns`: the turns whose changes were recorded, by their end events' numbers.
    pub(super) async fn changed_turns(&self) -> Got<Value> {
        json(self.git(None).await?.recorded_turns)
    }

    /// `wb_diff_targets`: the branch and the commits that the picker offers.
    pub(super) async fn diff_targets(&self) -> Got<Value> {
        json(targets(self.git(None).await?))
    }
}
