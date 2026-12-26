//! The `pullRequests` operations. The fake's code host has every pull request that is linked to a session: an open one
//! with a check that passed and one review thread, which a squash merges. Its watch looks after every call.

use std::collections::BTreeMap;

use nexus_protocol::error::ErrorObject;
use nexus_protocol::pull_requests::{
    ChangePullRequestArgs, ChangePullRequestWatchArgs, GetPullRequestArgs, MergeHow, MergeMethod, MergePullRequestArgs,
    PullRequestChange, WatchChange,
};
use serde_json::{Value, json};

use crate::calls::{Answer, parse};
use crate::{FakeServer, Follows, Watch};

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

    /// A session's pull requests, as the watch tells them.
    fn watched(&self, session: &str) -> Value {
        let linked = self
            .sessions
            .get(session)
            .map(|session| session.pull_requests.as_slice());
        let facts = |url: &String| {
            let now = self.on_host.get(url).cloned().unwrap_or_default();
            page(url, &now)["pullRequest"].clone()
        };
        let pulls: Vec<Value> = linked.unwrap_or_default().iter().rev().map(facts).collect();
        let mut watched = json!({
            "session": session,
            "watching": pulls.iter().any(|pull| pull["state"] == "open"),
            "needsYou": false,
            "asked": self.pull_watch.get(session).copied().unwrap_or_default(),
        });
        if let Some(latest) = pulls.first() {
            watched["shown"] = latest["url"].clone();
        }
        watched["pullRequests"] = pulls.into();
        watched
    }

    /// Every session with a pull request, by id.
    fn every_watched(&self) -> BTreeMap<String, Value> {
        let with = self
            .sessions
            .iter()
            .filter(|(_, session)| !session.pull_requests.is_empty());
        with.map(|(id, _)| (id.clone(), self.watched(id))).collect()
    }

    pub(crate) fn start_pull_requests(&mut self, sub: u32) {
        let sent = self.every_watched();
        let sessions: Vec<&Value> = sent.values().collect();
        let payload = json!({"reset": true, "more": false, "sessions": sessions, "removed": []});
        let watch = Watch {
            session: String::new(),
            follows: Follows::PullRequests { sent },
            read: 0,
        };
        self.watches.insert(sub, watch);
        self.send_to(sub, "pullRequestsChanged", payload, None);
    }

    /// Sends each watch the sessions that changed, then a merge as news.
    pub(crate) fn send_pull_requests(&mut self) {
        let subs: Vec<u32> = self.watches.keys().copied().collect();
        for sub in subs {
            let now = self.every_watched();
            let Some(Follows::PullRequests { sent }) = self.watches.get_mut(&sub).map(|watch| &mut watch.follows)
            else {
                continue;
            };
            let before = std::mem::replace(sent, now.clone());
            let changed: Vec<&Value> = now
                .iter()
                .filter(|(id, row)| before.get(*id) != Some(row))
                .map(|(_, row)| row)
                .collect();
            let removed: Vec<&String> = before.keys().filter(|id| !now.contains_key(*id)).collect();
            if changed.is_empty() && removed.is_empty() {
                continue;
            }
            let payload = json!({"reset": false, "more": false, "sessions": changed, "removed": removed});
            self.send_to(sub, "pullRequestsChanged", payload, None);
            for (session, url) in merged(&before, &now) {
                let news = json!({"session": session, "url": url, "news": [{"kind": "merged"}], "agentTold": false});
                self.send_to(sub, "pullRequestNews", news, None);
            }
        }
    }

    pub(crate) fn change_pull_request_watch(&mut self, args: &Value) -> Answer {
        let args: ChangePullRequestWatchArgs = parse(args)?;
        self.session(&args.session)?;
        let asked = self.pull_watch.entry(args.session.clone()).or_default();
        match args.change {
            WatchChange::Person { on } => asked.by_person = on,
            WatchChange::StopAgent => asked.by_agent = false,
            WatchChange::TellAgent { on } => asked.tells_agent = on,
            WatchChange::Seen => {}
        }
        Ok(self.watched(&args.session))
    }
}

/// The pull requests that were open in `before` and are merged `now`, each with its session.
fn merged(before: &BTreeMap<String, Value>, now: &BTreeMap<String, Value>) -> Vec<(String, Value)> {
    let of = |all: &BTreeMap<String, Value>, state: &str| -> Vec<(String, Value)> {
        let pulls = all.iter().flat_map(|(id, row)| {
            let pulls = row["pullRequests"].as_array().into_iter().flatten();
            pulls.map(move |pull| (id.clone(), pull))
        });
        let pulls = pulls.filter(|(_, pull)| pull["state"] == state);
        pulls.map(|(id, pull)| (id, pull["url"].clone())).collect()
    };
    let open = of(before, "open");
    of(now, "merged")
        .into_iter()
        .filter(|pull| open.contains(pull))
        .collect()
}
