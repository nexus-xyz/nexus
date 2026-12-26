//! A session's pull requests as their code host has them now, under the `pullRequests` feature: checks, reviews,
//! comments and the merge. The server asks the host with the sign-in of its computer. Under `pullRequestWatch` it also
//! looks by itself, and tells what changed. Only the owner calls these.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Time;
use crate::workspace::PullRequestState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GetPullRequestArgs {
    pub session: String,
    /// One that is linked to the session. Absent: its latest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// One pull request, or a merge request of GitLab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestFacts {
    pub url: String,
    pub code_host: CodeHost,
    pub number: u32,
    pub title: String,
    /// `draft` is an open one that is not ready for review.
    pub state: PullRequestState,
    /// The branch it merges from. Absent: the host did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The branch it merges into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// What its reviews say together. Absent: the repository asks for no review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewDecision>,
    /// Whether it has conflicts with its base branch. Absent: the host still works it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflicts: Option<bool>,
    /// The latest run of each check.
    pub checks: Vec<PullRequestCheck>,
    /// The latest review of each reviewer.
    pub reviews: Vec<PullRequestReview>,
}

open_enum! {
    /// Where a repository's code is.
    pub enum CodeHost {
        Github = "github",
        Gitlab = "gitlab",
    }
}

open_enum! {
    pub enum ReviewDecision {
        Approved = "approved",
        ChangesRequested = "changesRequested",
        /// It still needs an approval.
        Required = "required",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestCheck {
    pub name: String,
    pub state: CheckState,
    /// Its page on the web.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A merge needs it. Only `getPullRequest` says so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
}

open_enum! {
    pub enum CheckState {
        /// It waits or runs.
        Pending = "pending",
        Passed = "passed",
        /// It failed, or somebody stopped it.
        Failed = "failed",
        Skipped = "skipped",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestReview {
    /// The next review of the same person has another id.
    pub id: String,
    pub author: String,
    pub state: ReviewState,
    /// Markdown. Empty for a review with no words.
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Time>,
}

open_enum! {
    pub enum ReviewState {
        Approved = "approved",
        ChangesRequested = "changesRequested",
        Commented = "commented",
        /// It counts no more.
        Dismissed = "dismissed",
        /// The reviewer did not send it yet.
        Pending = "pending",
    }
}

/// A pull request with its talk and its merge, read from the host for this call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestPage {
    pub pull_request: PullRequestFacts,
    /// The id of its last commit. `mergePullRequest` takes it.
    pub head: String,
    /// The comments on the whole pull request, oldest first: the last 100.
    pub comments: Vec<PullRequestComment>,
    /// The comments on places in its diff: the first 100 threads.
    pub threads: Vec<ReviewThread>,
    pub merge: MergeOffer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestComment {
    pub id: String,
    pub author: String,
    /// Markdown.
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewThread {
    pub id: String,
    /// The file, from the top of the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    pub resolved: bool,
    /// Its lines changed since.
    pub outdated: bool,
    /// The person may answer it.
    pub can_reply: bool,
    /// The person may resolve it, or open it again when it is resolved.
    pub can_resolve: bool,
    /// Oldest first: the first 50.
    pub comments: Vec<PullRequestComment>,
}

/// What a merge does now, or why there is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MergeOffer {
    /// What `mergePullRequest` takes as `how`. Absent: nothing can merge now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<MergeHow>,
    /// Why nothing can merge, in sentences for the person. Empty also for one that is merged or closed, waits in the
    /// queue, or merges by itself.
    pub blocked: Vec<String>,
    /// The methods the repository allows.
    pub methods: Vec<MergeMethod>,
    /// The one to offer first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<MergeMethod>,
    /// Somebody chose that it merges by itself once its checks pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic: Option<AutomaticMerge>,
    /// It waits in the base branch's merge queue.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub queued: bool,
    /// Its place in that queue, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
}

open_enum! {
    pub enum MergeHow {
        Now = "now",
        /// By itself, once the checks that it needs pass.
        Automatic = "automatic",
        /// Through the base branch's merge queue.
        Queue = "queue",
    }
}

open_enum! {
    pub enum MergeMethod {
        Merge = "merge",
        Squash = "squash",
        Rebase = "rebase",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AutomaticMerge {
    pub method: MergeMethod,
    /// Who chose it.
    pub by: String,
}

/// A merge, as the person saw and confirmed it. Any difference by now refuses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MergePullRequestArgs {
    pub session: String,
    pub url: String,
    /// The `head` of the page that the person saw.
    pub head: String,
    pub how: MergeHow,
    pub method: MergeMethod,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangePullRequestArgs {
    pub session: String,
    pub url: String,
    pub change: PullRequestChange,
    pub idempotency_key: String,
}

/// What the person does on a pull request, under their own name on the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PullRequestChange {
    /// Comments on the whole pull request.
    Comment { body: String },
    /// Answers a review thread.
    Reply { thread: String, body: String },
    /// The thread is settled.
    Resolve { thread: String },
    /// The thread is open again.
    Reopen { thread: String },
    /// It does not merge by itself any more.
    StopAutomaticMerge,
}

/// `pullRequestsChanged`: the first pushes carry `reset` and every session with a pull request, in pages, with `more`
/// until the last page. Later pushes carry `sessions` to add or replace, and `removed` ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PullRequestsChanged {
    #[serde(default)]
    pub reset: bool,
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub sessions: Vec<WatchedPullRequests>,
    #[serde(default)]
    pub removed: Vec<String>,
}

/// A session's pull requests, as the server read them last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WatchedPullRequests {
    pub session: String,
    /// The latest first.
    pub pull_requests: Vec<PullRequestFacts>,
    /// The URL of the one to show: the one that most needs the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// Absent: not read yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<Time>,
    /// Why the last read failed, for the person. The facts are from the read before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The server reads them again and again, and pushes what changes.
    pub watching: bool,
    /// Something is there to fix, and nobody took it: neither the agent, nor the person with `seen`.
    pub needs_you: bool,
    pub asked: WatchAsked,
}

/// Who asked for what, beside the setting for every session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WatchAsked {
    /// The agent asked to be told of every change.
    pub by_agent: bool,
    /// The person asked for this session, whatever the setting is.
    pub by_person: bool,
    /// The agent is told by itself when there is something to fix.
    pub tells_agent: bool,
}

/// `pullRequestNews`: what changed for the better or the worse, once, for a notification. The first read is no news.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestNews {
    pub session: String,
    pub url: String,
    /// One for each thing that is new, in no order.
    pub news: Vec<NewsItem>,
    /// The agent got it as a message, so the person has nothing to do.
    pub agent_told: bool,
}

/// One new thing on a pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NewsItem {
    CheckFailed {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        url: Option<String>,
    },
    /// Every check is done and none failed, after some had not passed.
    ChecksPassed,
    /// `state` is `approved`, `changesRequested` or `commented`.
    Reviewed {
        author: String,
        state: ReviewState,
        body: String,
    },
    /// A comment on the whole pull request.
    Commented {
        author: String,
        body: String,
    },
    /// It has conflicts with its base branch now.
    Conflicts,
    Merged,
    /// Closed without a merge.
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangePullRequestWatchArgs {
    pub session: String,
    pub change: WatchChange,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum WatchChange {
    /// The person wants this session watched, whatever the setting is, or no more.
    Person { on: bool },
    /// The watch that the agent asked for ends.
    StopAgent,
    /// Whether the agent is told by itself when there is something to fix.
    TellAgent { on: bool },
    /// The person looked: `needsYou` goes.
    Seen,
}

/// A push on a `watchPullRequests` subscription. Only [`Changed`](Self::Changed) comes again after a reconnect.
#[derive(Debug, Clone, PartialEq)]
pub enum PullRequestPush {
    Changed(PullRequestsChanged),
    News(PullRequestNews),
}
