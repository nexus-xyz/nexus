//! The `pullRequests` operations, for `calls.rs` and `commands.rs`: `nexus_pull_requests::pull_page` asks the code host
//! with this computer's `gh`. A call names one of the session's own pull requests, because the person's sign-in could
//! merge and write on any other.

use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::pull_requests::{
    AutomaticMerge, ChangePullRequestArgs, CheckState, CodeHost, GetPullRequestArgs, MergeHow, MergeMethod, MergeOffer,
    MergePullRequestArgs, PullRequestChange, PullRequestCheck, PullRequestComment, PullRequestFacts, PullRequestPage,
    PullRequestReview, ReviewDecision, ReviewState, ReviewThread,
};
use nexus_protocol::wire::Time;
use nexus_protocol::workspace::PullRequestState;
use nexus_pull_requests::pull_page::{self, ErrorKind, MergeAction, PullError, PullPage, Session};
use nexus_pull_requests::pull_request::PullRequestStatus;

use super::calls::{Answer, Client, args, failed, ok, read};
use super::workspace::refused;

pub(super) const COMMANDS: &[&str] = &[
    ops::ChangePullRequest::INFO.name,
    ops::MergePullRequest::INFO.name,
    ops::ChangePullRequestWatch::INFO.name,
];

fn not_linked() -> ErrorObject {
    ErrorObject::new("pull_request_not_found", "The session has no such pull request linked.").with_param("url")
}

/// What the client is told of a failure. The message is for the person as it is.
fn told(error: PullError) -> ErrorObject {
    let reason = match error.kind {
        ErrorKind::NotFound => return ErrorObject::new("pull_request_not_found", error.message).with_param("url"),
        ErrorKind::Blocked => return ErrorObject::new("merge_blocked", error.message),
        ErrorKind::Changed => return ErrorObject::new("pull_request_changed", error.message),
        ErrorKind::Input => return ErrorObject::new("invalid_request", error.message).with_param("change"),
        ErrorKind::Unavailable if error.message == pull_page::GITLAB => "unsupported",
        ErrorKind::Unavailable => "notInstalled",
        ErrorKind::SignedOut => "signedOut",
        ErrorKind::Timeout => "timeout",
        ErrorKind::Refused => "refused",
        ErrorKind::Session | ErrorKind::Invalid | ErrorKind::Github => "failed",
    };
    ErrorObject::new("code_host_failed", error.message).with_detail("reason", reason.into())
}

/// A whole number of the host's, which none of its own is near the end of.
fn count(number: u64) -> u32 {
    u32::try_from(number).unwrap_or(u32::MAX)
}

/// A time as the host wrote it. One that is no time is left out.
fn time(text: Option<&String>) -> Option<Time> {
    let at = chrono::DateTime::parse_from_rfc3339(text?).ok()?;
    let utc = at.with_timezone(&chrono::Utc);
    Some(Time(utc.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)))
}

fn said(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

/// What a read of the host says of a pull request. `required`: the checks a merge needs, by name.
pub(super) fn facts(status: PullRequestStatus, required: &[String]) -> PullRequestFacts {
    let state = match status.state.as_str() {
        "MERGED" => PullRequestState::Merged,
        "CLOSED" => PullRequestState::Closed,
        _ if status.draft => PullRequestState::Draft,
        _ => PullRequestState::Open,
    };
    let checks = status.checks.into_iter().map(|check| PullRequestCheck {
        state: match check.state.as_str() {
            "success" => CheckState::Passed,
            "failure" => CheckState::Failed,
            "skipped" => CheckState::Skipped,
            _ => CheckState::Pending,
        },
        required: required.contains(&check.name),
        name: check.name,
        url: check.url,
    });
    let reviews = status.reviews.into_iter().map(|review| PullRequestReview {
        state: match review.state.as_str() {
            "APPROVED" => ReviewState::Approved,
            "CHANGES_REQUESTED" => ReviewState::ChangesRequested,
            "DISMISSED" => ReviewState::Dismissed,
            "PENDING" => ReviewState::Pending,
            _ => ReviewState::Commented,
        },
        at: time(review.submitted_at.as_ref()),
        id: review.id,
        author: review.author,
        body: review.body,
    });
    PullRequestFacts {
        code_host: match status.host.is_github() {
            true => CodeHost::Github,
            false => CodeHost::Gitlab,
        },
        number: count(status.number),
        state,
        branch: said(&status.head_branch),
        base: said(&status.base_branch),
        review: status.review_decision.map(|decision| match decision.as_str() {
            "APPROVED" => ReviewDecision::Approved,
            "CHANGES_REQUESTED" => ReviewDecision::ChangesRequested,
            _ => ReviewDecision::Required,
        }),
        conflicts: match status.mergeable.as_str() {
            "CONFLICTING" => Some(true),
            "MERGEABLE" => Some(false),
            _ => None,
        },
        checks: checks.collect(),
        reviews: reviews.collect(),
        url: status.url,
        title: status.title,
    }
}

fn comment(comment: pull_page::ThreadComment) -> PullRequestComment {
    PullRequestComment {
        at: time(comment.created_at.as_ref()),
        id: comment.id,
        author: comment.author,
        body: comment.body,
        url: comment.url,
    }
}

fn thread(thread: pull_page::ReviewThread) -> ReviewThread {
    ReviewThread {
        can_resolve: match thread.resolved {
            true => thread.can_unresolve,
            false => thread.can_resolve,
        },
        id: thread.id,
        path: thread.path,
        line: thread.line.map(count),
        resolved: thread.resolved,
        outdated: thread.outdated,
        can_reply: thread.can_reply,
        comments: thread.comments.into_iter().map(comment).collect(),
    }
}

fn page(page: PullPage) -> PullRequestPage {
    let PullPage { status, details, merge } = page;
    let method = |name: &String| MergeMethod::from(name.as_str());
    PullRequestPage {
        pull_request: facts(status, &details.required),
        head: details.head,
        comments: details.comments.into_iter().map(comment).collect(),
        threads: details.threads.into_iter().map(thread).collect(),
        merge: MergeOffer {
            how: merge.action.map(|action| match action {
                MergeAction::Merge => MergeHow::Now,
                MergeAction::Auto => MergeHow::Automatic,
                MergeAction::Queue => MergeHow::Queue,
            }),
            blocked: merge.blocked,
            methods: details.methods.iter().map(method).collect(),
            method: merge.method.as_ref().map(method),
            automatic: details.auto_merge.map(|auto| AutomaticMerge {
                method: method(&auto.method),
                by: auto.by,
            }),
            queued: details.in_queue,
            position: details.queue_position.map(count),
        },
    }
}

async fn read_page(at: &Session) -> Answer<PullRequestPage> {
    at.gh().page().await.map(page).map_err(told)
}

async fn change(at: &Session, change: PullRequestChange) -> Answer<()> {
    let gh = at.gh();
    let done = match change {
        PullRequestChange::Comment { body } => gh.comment(&body).await,
        PullRequestChange::Reply { thread, body } => gh.reply(&thread, &body).await,
        PullRequestChange::Resolve { thread } => gh.resolve(&thread, true).await,
        PullRequestChange::Reopen { thread } => gh.resolve(&thread, false).await,
        PullRequestChange::StopAutomaticMerge => gh.auto_off().await,
    };
    done.map_err(told)
}

async fn merge(at: &Session, head: &str, how: MergeHow, method: &MergeMethod) -> Answer<()> {
    let action = match how {
        MergeHow::Now => MergeAction::Merge,
        MergeHow::Automatic => MergeAction::Auto,
        MergeHow::Queue => MergeAction::Queue,
        MergeHow::Other(how) => {
            let message = format!("This Nexus host does not know {how}.");
            return Err(ErrorObject::new("invalid_request", message).with_param("how"));
        }
    };
    at.gh().merge(head, method.as_str(), action).await.map_err(told)
}

impl Client {
    /// Where `gh` runs for the session's pull request `url`, or for its latest.
    async fn pull_request_at(&self, session: String, url: Option<String>) -> Answer<Session> {
        self.held(&session).await?;
        let linked = self.workbench().session_pull_requests(session.clone()).await;
        let linked = linked.map_err(refused)?.pull_requests;
        let named = match url {
            Some(url) => linked.into_iter().find(|linked| linked.url == url),
            None => linked.into_iter().next_back(),
        };
        let url = named.ok_or_else(not_linked)?.url;
        let path = self.server.api.tool_path();
        read(self.workbench(), move |workbench| {
            let folder = workbench.folder(&session).map_err(failed)?;
            pull_page::locate(folder, path, Some(url)).map_err(told)
        })
        .await
    }

    pub(super) async fn pull_request(&self, call: Call) -> Answer {
        let GetPullRequestArgs { session, url } = args::<ops::GetPullRequest>(call.args)?;
        let at = self.pull_request_at(session, url).await?;
        ok::<ops::GetPullRequest>(&read_page(&at).await?)
    }

    pub(super) async fn change_pull_request(&self, call: Call) -> Answer {
        if call.call == ops::ChangePullRequestWatch::INFO.name {
            return self.change_pull_request_watch(call).await;
        }
        let session = call
            .args
            .get("session")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let answer = self.write_pull_request(call).await;
        let watch = self.server.local.as_ref().and_then(|host| host.pull_watch());
        if let (Ok(_), Some(session), Some(watch)) = (&answer, session, watch) {
            watch.read_again(&session);
        }
        answer
    }

    async fn write_pull_request(&self, call: Call) -> Answer {
        if call.call == ops::MergePullRequest::INFO.name {
            let MergePullRequestArgs {
                session,
                url,
                head,
                how,
                method,
                ..
            } = args::<ops::MergePullRequest>(call.args)?;
            let at = self.pull_request_at(session, Some(url)).await?;
            merge(&at, &head, how, &method).await?;
            return ok::<ops::MergePullRequest>(&Empty {});
        }
        let ChangePullRequestArgs {
            session,
            url,
            change: what,
            ..
        } = args::<ops::ChangePullRequest>(call.args)?;
        let at = self.pull_request_at(session, Some(url)).await?;
        change(&at, what).await?;
        ok::<ops::ChangePullRequest>(&Empty {})
    }
}

#[cfg(test)]
#[path = "pull_requests_tests.rs"]
mod tests;
