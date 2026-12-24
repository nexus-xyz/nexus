//! The `pullRequestWatch` operations: the service's own watch ([`crate::pull_watch`]) as pushes, and the person's
//! changes to it.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use nexus_protocol::args::{Empty, WatchAnswer};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use nexus_protocol::pull_requests::{
    ChangePullRequestWatchArgs, NewsItem, PullRequestNews, PullRequestsChanged, ReviewState, WatchAsked,
    WatchedPullRequests,
};
use nexus_protocol::wire::Time;
use nexus_pull_requests::watch::{PullWatch, Remark};
use nexus_workbench::session_feed::Moved;
use tokio::sync::broadcast::{self, error::RecvError};

use super::calls::{Answer, Client, args, failed, ok, read};
use super::pull_requests::facts;
use super::watch::{Over, Pushes};
use crate::pull_watch::{Heard, PullRequests, Told};

/// The most sessions in one push: each has the reviews and checks of its pull requests.
const PAGE: usize = 20;

fn watched(state: PullWatch) -> WatchedPullRequests {
    let at = state.read_at.and_then(chrono::DateTime::from_timestamp_millis);
    WatchedPullRequests {
        session: state.thread_id,
        shown: state.status.map(|status| status.url),
        pull_requests: state.pulls.into_iter().map(|pull| facts(pull, &[])).collect(),
        read_at: at.map(|at| Time(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))),
        problem: state.problem,
        watching: state.watching,
        needs_you: state.needs_you,
        asked: WatchAsked {
            by_agent: state.agent_watch,
            by_person: state.person_watch,
            tells_agent: state.auto_wake,
        },
    }
}

/// Whether a client is told of it. A worktree's branch with no pull request is read too, and is nothing to show.
fn shows(state: &PullWatch) -> bool {
    !state.pulls.is_empty() || state.agent_watch || state.person_watch
}

fn remark(remark: &Remark) -> NewsItem {
    let (author, body) = (remark.author.clone(), remark.body.clone());
    let state = match remark.said {
        "commented" => return NewsItem::Commented { author, body },
        "approved" => ReviewState::Approved,
        _ => ReviewState::Commented,
    };
    NewsItem::Reviewed { author, state, body }
}

fn news(heard: &Heard) -> PullRequestNews {
    let new = &heard.news;
    let mut news: Vec<NewsItem> = Vec::new();
    news.extend(new.failed.iter().map(|check| NewsItem::CheckFailed {
        name: check.name.clone(),
        url: check.url.clone(),
    }));
    news.extend(new.reviews.iter().map(|review| NewsItem::Reviewed {
        author: review.author.clone(),
        state: ReviewState::ChangesRequested,
        body: review.body.clone(),
    }));
    news.extend(new.remarks.iter().map(remark));
    news.extend(new.conflict.then_some(NewsItem::Conflicts));
    news.extend(new.passed.then_some(NewsItem::ChecksPassed));
    news.extend(new.ended.as_ref().map(|ended| match ended.as_str() {
        "MERGED" => NewsItem::Merged,
        _ => NewsItem::Closed,
    }));
    PullRequestNews {
        session: heard.session.clone(),
        url: heard.status.url.clone(),
        news,
        agent_told: heard.agent_told,
    }
}

/// What a client that follows the watch has to look at again.
#[derive(Default)]
struct Due {
    every: bool,
    sessions: BTreeSet<String>,
    news: Vec<Arc<Heard>>,
}

impl Due {
    fn told(&mut self, told: Result<Told, RecvError>) -> Result<(), Over> {
        match told {
            Ok(Told::Changed(session)) => drop(self.sessions.insert(session)),
            Ok(Told::News(heard)) => self.news.push(heard),
            Err(RecvError::Lagged(_)) => self.every = true,
            Err(RecvError::Closed) => return Err(Over),
        }
        Ok(())
    }

    fn moved(
        &mut self,
        moved: Result<Moved, RecvError>,
        shown: &HashMap<String, WatchedPullRequests>,
    ) -> Result<(), Over> {
        match moved {
            // Only whether it is still there.
            Ok(Moved::Session(session)) if shown.contains_key(&session) => drop(self.sessions.insert(session)),
            Ok(Moved::Session(_) | Moved::Text(_) | Moved::Projects | Moved::Clone) => {}
            Ok(Moved::Every) | Err(RecvError::Lagged(_)) => self.every = true,
            Err(RecvError::Closed) => return Err(Over),
        }
        Ok(())
    }

    fn any(&self) -> bool {
        self.every || !self.sessions.is_empty() || !self.news.is_empty()
    }
}

impl Client {
    fn pull_watch(&self) -> Answer<&Arc<PullRequests>> {
        let watch = self.server.local.as_ref().and_then(|host| host.pull_watch());
        watch.ok_or_else(|| ErrorObject::new("unknown_call", "This Nexus host watches no pull requests."))
    }

    /// The session's pull requests as the watch has them. None: nothing to show, or no session of this client's.
    async fn watched(&self, pulls: &PullRequests, session: &str) -> Option<WatchedPullRequests> {
        let state = pulls.board.last(session).filter(shows)?;
        self.held(session).await.ok()?;
        Some(watched(state))
    }

    pub(super) async fn change_pull_request_watch(&self, call: Call) -> Answer {
        let args = args::<ops::ChangePullRequestWatch>(call.args)?;
        let ChangePullRequestWatchArgs { session, change, .. } = args;
        self.held(&session).await?;
        let pulls = self.pull_watch()?.clone();
        let state = read(self.workbench(), move |_| {
            let state = pulls.change(&session, &change).ok_or_else(|| {
                let message =
                    "Another Nexus app is open on that computer and watches the pull requests. Change it there.";
                ErrorObject::new("watch_elsewhere", message)
            })?;
            let state = state.map_err(failed)?;
            // A session that was never read has no state yet.
            Ok(PullWatch {
                thread_id: session,
                ..state
            })
        });
        ok::<ops::ChangePullRequestWatch>(&watched(state.await?))
    }
}

pub(super) async fn watch(
    client: &Client,
    call: Call,
    pushes: &Pushes,
    mut moves: broadcast::Receiver<Moved>,
) -> Result<(), Over> {
    let opened = client.reachable().and_then(|()| {
        let Empty {} = args::<ops::WatchPullRequests>(call.args)?;
        client.pull_watch().cloned()
    });
    let pulls = match opened {
        Ok(pulls) => pulls,
        Err(error) => return pushes.answer(call.id, Err(error)).await,
    };
    // Before the first read, so nothing the watch tells after it is missed.
    let mut told = pulls.board.follow();
    let answer = ok::<ops::WatchPullRequests>(&WatchAnswer { sub: pushes.sub });
    pushes.answer(call.id, answer).await?;
    let mut shown: HashMap<String, WatchedPullRequests> = HashMap::new();
    let mut due = Due {
        every: true,
        ..Due::default()
    };
    let mut first = true;
    loop {
        if let Err(error) = client.reachable() {
            return Err(pushes.end(error).await);
        }
        let sessions = match due.every {
            true => pulls
                .board
                .sessions()
                .into_iter()
                .chain(shown.keys().cloned())
                .collect(),
            false => due.sessions,
        };
        let (mut changed, mut removed) = (Vec::new(), Vec::new());
        for session in sessions {
            match client.watched(&pulls, &session).await {
                Some(now) if shown.get(&session) != Some(&now) => {
                    shown.insert(session, now.clone());
                    changed.push(now);
                }
                Some(_) => {}
                None if shown.remove(&session).is_some() => removed.push(session),
                None => {}
            }
        }
        if first || !changed.is_empty() || !removed.is_empty() {
            let pages = changed.len().div_ceil(PAGE).max(1);
            let mut changed = changed.into_iter();
            for page in 1..=pages {
                let push = PullRequestsChanged {
                    reset: first,
                    more: page < pages,
                    sessions: changed.by_ref().take(PAGE).collect(),
                    removed: std::mem::take(&mut removed),
                };
                pushes.send("pullRequestsChanged", &push).await?;
            }
            first = false;
        }
        for heard in due.news {
            if client.held(&heard.session).await.is_ok() {
                pushes.send("pullRequestNews", &news(&heard)).await?;
            }
        }
        due = Due::default();
        while !due.any() {
            tokio::select! {
                next = told.recv() => due.told(next)?,
                next = moves.recv() => due.moved(next, &shown)?,
            }
        }
        // What the same read told goes together, the state before its news.
        while let Ok(next) = told.try_recv() {
            due.told(Ok(next))?;
        }
    }
}

#[cfg(test)]
#[path = "pull_request_watch_tests.rs"]
mod tests;
