//! The `pullRequests` operations. The fake's code host has every pull request that is linked to a session: an open one
//! with a check that passed and one review thread, which a squash merges.

use nexus_protocol::error::ErrorObject;
use nexus_protocol::pull_requests::{
    ChangePullRequestArgs, GetPullRequestArgs, MergeHow, MergeMethod, MergePullRequestArgs, PullRequestChange,
};
use serde_json::{Value, json};

use crate::FakeServer;
use crate::calls::{Answer, parse};

const HEAD: &str = "c0ffee1";
const THREAD: &str = "th_1";

/// What people did on a pull request.
#[derive(Debug, Clone, Default)]
pub(crate) struct OnHost {
    comments: Vec<String>,
    replies: Vec<String>,
    resolved: bool,
    merged: bool,
}

fn refused(param: &str, message: &str) -> ErrorObject {
    ErrorObject::new("invalid_request", message).with_param(param)
}

/// The person's words. The host takes no empty ones.
fn words(body: &str) -> Result<String, ErrorObject> {
    match body.trim() {
        "" => Err(refused("change", "Write something first.")),
        body => Ok(body.to_owned()),
    }
}

fn comments<'a>(author: &str, prefix: &str, bodies: impl Iterator<Item = &'a String>) -> Vec<Value> {
    let numbered = bodies.enumerate();
    numbered
        .map(|(at, body)| json!({"id": format!("{prefix}_{}", at + 1), "author": author, "body": body}))
        .collect()
}

fn page(url: &str, now: &OnHost) -> Value {
    let number: String = url.chars().rev().take_while(char::is_ascii_digit).collect();
    let number: u32 = number.chars().rev().collect::<String>().parse().unwrap_or(1);
    let mut talk = vec![json!({"id": "re_0", "author": "reviewer", "body": "Why?"})];
    talk.extend(comments("you", "re", now.replies.iter()));
    let mut merge = json!({"blocked": [], "methods": ["squash"], "method": "squash"});
    if !now.merged {
        merge["how"] = "now".into();
    }
    json!({
        "pullRequest": {
            "url": url,
            "codeHost": "github",
            "number": number,
            "title": format!("Pull request {number}"),
            "state": if now.merged { "merged" } else { "open" },
            "branch": "feat",
            "base": "main",
            "conflicts": false,
            "checks": [{"name": "tests", "state": "passed", "required": true}],
            "reviews": [],
        },
        "head": HEAD,
        "comments": comments("you", "co", now.comments.iter()),
        "threads": [{
            "id": THREAD, "path": "a.txt", "line": 1, "resolved": now.resolved, "outdated": false,
            "canReply": true, "canResolve": true, "comments": talk,
        }],
        "merge": merge,
    })
}

impl FakeServer {
    /// The session's pull request `url`, or its latest.
    fn linked(&self, session: &str, url: Option<&String>) -> Result<String, ErrorObject> {
        let linked = &self.session(session)?.pull_requests;
        let named = match url {
            Some(url) => linked.iter().find(|linked| *linked == url),
            None => linked.last(),
        };
        let none = || {
            let message = "The session has no such pull request linked.";
            ErrorObject::new("pull_request_not_found", message).with_param("url")
        };
        named.cloned().ok_or_else(none)
    }

    pub(crate) fn pull_request(&self, args: &Value) -> Answer {
        let args: GetPullRequestArgs = parse(args)?;
        let url = self.linked(&args.session, args.url.as_ref())?;
        let now = self.on_host.get(&url).cloned().unwrap_or_default();
        Ok(page(&url, &now))
    }

    pub(crate) fn change_pull_request(&mut self, args: &Value) -> Answer {
        let args: ChangePullRequestArgs = parse(args)?;
        let url = self.linked(&args.session, Some(&args.url))?;
        let now = self.on_host.entry(url).or_default();
        let known = |thread: &str| match thread {
            THREAD => Ok(()),
            _ => {
                let error = ErrorObject::new("code_host_failed", "The code host has no such thread.");
                Err(error.with_detail("reason", "refused".into()))
            }
        };
        match args.change {
            PullRequestChange::Comment { body } => now.comments.push(words(&body)?),
            PullRequestChange::Reply { thread, body } => {
                let body = words(&body)?;
                known(&thread)?;
                now.replies.push(body);
            }
            PullRequestChange::Resolve { thread } => {
                known(&thread)?;
                now.resolved = true;
            }
            PullRequestChange::Reopen { thread } => {
                known(&thread)?;
                now.resolved = false;
            }
            PullRequestChange::StopAutomaticMerge => {}
        }
        Ok(json!({}))
    }

    pub(crate) fn merge_pull_request(&mut self, args: &Value) -> Answer {
        let args: MergePullRequestArgs = parse(args)?;
        let url = self.linked(&args.session, Some(&args.url))?;
        let now = self.on_host.entry(url).or_default();
        if let MergeHow::Other(how) = &args.how {
            return Err(refused("how", &format!("This server does not know {how}.")));
        }
        if now.merged || args.head != HEAD || args.how != MergeHow::Now {
            let message = "The pull request changed after you confirmed.";
            return Err(ErrorObject::new("pull_request_changed", message));
        }
        if args.method != MergeMethod::Squash {
            return Err(ErrorObject::new("merge_blocked", "The repository allows only squash."));
        }
        now.merged = true;
        Ok(json!({}))
    }
}
