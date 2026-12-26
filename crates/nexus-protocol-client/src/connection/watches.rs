//! Subscriptions: started on each connection, and again when the app falls behind.

use std::time::Duration;

use nexus_protocol::Push;
use nexus_protocol::args::{WatchAnswer, WatchSessionAnswer};
use nexus_protocol::envelope::{CallId, SubId};
use nexus_protocol::error::{ErrorObject, ErrorType};
use nexus_protocol::pull_requests::PullRequestPush;
use nexus_protocol::session::{SessionEvents, SessionPush, SubscriptionEnded};
use nexus_protocol::terminals::{TerminalPush, WatchTerminalAnswer};
use nexus_protocol::wire::{Bytes, Seq};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::calls::object;
use super::{Connection, Subject, WatchKey};
use crate::hello::LONGEST;
use crate::reconnect::retry_after;
use crate::watch::{Items, WatchItem};

#[derive(Debug)]
pub(super) struct Watched {
    subject: Subject,
    /// The server's number for it on this connection.
    sub: Option<SubId>,
    /// The `watch…` call that waits for its answer.
    asked: Option<CallId>,
    /// Starts in a row that brought nothing new.
    tries: u32,
    pub(super) retry_at: Option<Duration>,
}

/// The waits for the engine's sign-in grow no more after this many tries: up to 4 s with the usual limits.
const SIGN_IN_TRIES: u32 = 3;

/// What a push means for its subscription.
enum Then {
    GoOn,
    /// Watch again from the last event.
    WatchAgain {
        /// The server still sends on the old subscription.
        unwatch: bool,
    },
    Remove {
        unwatch: bool,
    },
}

impl Watched {
    pub(super) fn new(subject: Subject) -> Self {
        Watched {
            subject,
            sub: None,
            asked: None,
            tries: 0,
            retry_at: None,
        }
    }

    pub(super) fn dropped(&mut self) {
        self.sub = None;
        self.asked = None;
        self.retry_at = None;
        self.tries = 0;
    }
}

impl Connection {
    /// Sends the `watch…` call, when the connection is up.
    pub(super) fn start_watch(&mut self, key: WatchKey, now: Duration) {
        if self.link.is_none() {
            return;
        }
        let Some(watched) = self.watches.get_mut(&key) else {
            return;
        };
        watched.retry_at = None;
        if watched.subject.behind() {
            // `caught_up` starts it, once the app read what waits.
            return;
        }
        let (call, args) = watched.subject.call();
        let id = self.ask_watch(call, args, key, now);
        if let Some(watched) = self.watches.get_mut(&key) {
            watched.asked = Some(id);
        }
    }

    /// The app read everything that waited on a subscription that had too much: watch it again.
    pub(crate) fn caught_up(&mut self, key: WatchKey, now: Duration) {
        let stopped =
            |watched: &Watched| watched.sub.is_none() && watched.asked.is_none() && watched.retry_at.is_none();
        if self.watches.get(&key).is_some_and(stopped) {
            self.start_watch(key, now);
        }
    }

    pub(super) fn retry_watches(&mut self, now: Duration) {
        let due: Vec<WatchKey> = self
            .watches
            .iter()
            .filter(|(_, watched)| watched.retry_at.is_some_and(|at| at <= now))
            .map(|(key, _)| *key)
            .collect();
        for key in due {
            self.start_watch(key, now);
        }
    }

    /// Starts the watch again: at once the first time, then after waits that grow until something new arrives.
    pub(super) fn watch_later(&mut self, key: WatchKey, wait: Option<Duration>, now: Duration) {
        let waits = self.waits();
        let Some(watched) = self.watches.get_mut(&key) else {
            return;
        };
        let grown = match watched.tries {
            0 if wait.is_none() => Duration::ZERO,
            tries => waits.cap(tries.saturating_sub(1)),
        };
        watched.sub = None;
        watched.asked = None;
        watched.tries += 1;
        let wait = grown.max(wait.unwrap_or_default());
        if wait.is_zero() {
            self.start_watch(key, now);
        } else {
            watched.retry_at = Some(now + wait);
        }
    }

    /// The app dropped its subscription.
    pub(crate) fn drop_watch(&mut self, key: WatchKey, now: Duration) {
        // With the `watch…` call still out, its answer brings the number to end: see `watch_answered`.
        if let Some(sub) = self.watches.remove(&key).and_then(|watched| watched.sub) {
            self.end_sub(sub, now);
        }
    }

    fn end_sub(&mut self, sub: SubId, now: Duration) {
        if let Some(link) = &mut self.link {
            link.subs.remove(&sub);
            self.unwatch(sub, now);
        }
    }

    /// Ends the subscription that a `watch…` answer brings, when nobody wants it any more.
    pub(super) fn unwatch_answer(&mut self, ok: Map<String, Value>, now: Duration) {
        if let Ok(WatchAnswer { sub }) = read(ok) {
            self.end_sub(sub, now);
        }
    }

    pub(super) fn watch_answered(
        &mut self,
        key: WatchKey,
        answer: Result<Map<String, Value>, Box<ErrorObject>>,
        now: Duration,
    ) {
        let Some(watched) = self.watches.get_mut(&key) else {
            // Dropped while the call was out.
            if let Ok(ok) = answer {
                self.unwatch_answer(ok, now);
            }
            return;
        };
        watched.asked = None;
        let ok = match answer {
            Ok(ok) => ok,
            Err(error) => return self.watch_refused(key, error, now),
        };
        let started = match &watched.subject {
            Subject::Session { .. } => read::<WatchSessionAnswer>(ok).map(|answer| (answer.sub, answer.head)),
            Subject::Terminal { .. } => read::<WatchTerminalAnswer>(ok).map(|answer| (answer.sub, Seq(answer.head.0))),
            _ => read::<WatchAnswer>(ok).map(|answer| (answer.sub, Seq(0))),
        };
        match started {
            Ok((sub, head)) => {
                watched.sub = Some(sub);
                watched.subject.started(head);
                if let Some(link) = &mut self.link {
                    link.subs.insert(sub, key);
                }
            }
            Err(error) => self.remove_watch(key, unreadable(&error)),
        }
    }

    fn watch_refused(&mut self, key: WatchKey, error: Box<ErrorObject>, now: Duration) {
        let Some(watched) = self.watches.get_mut(&key) else {
            return;
        };
        if watched.subject.restart(&error) {
            return self.start_watch(key, now);
        }
        if matches!(error.kind, ErrorType::RateLimit | ErrorType::ServerError) || error.code == "host_offline" {
            let wait = retry_after(&error).unwrap_or(self.waits().base).min(LONGEST);
            return self.watch_later(key, Some(wait), now);
        }
        if error.code == "engine_signed_out" {
            // The engine does not know yet whose sessions it shows. It says nothing when it does, so ask often.
            watched.tries = watched.tries.min(SIGN_IN_TRIES);
            return self.watch_later(key, Some(self.waits().base), now);
        }
        self.remove_watch(key, error);
    }

    pub(super) fn remove_watch(&mut self, key: WatchKey, error: Box<ErrorObject>) {
        if let Some(watched) = self.watches.remove(&key) {
            watched.subject.ended(error);
        }
    }

    /// Passes a push on. `bytes`: the size of its frame.
    pub(super) fn pushed(&mut self, push: Push, bytes: usize, now: Duration) {
        let Some(sub) = push.sub else {
            return;
        };
        let Some(key) = self.link.as_ref().and_then(|link| link.subs.get(&sub).copied()) else {
            // Sent before the server read our `unwatch`.
            return;
        };
        let Some(watched) = self.watches.get_mut(&key) else {
            return;
        };
        let (new, then) = watched.subject.push(push, bytes);
        if new {
            watched.tries = 0;
        }
        let behind = watched.subject.behind();
        let unwatch = match then {
            Then::GoOn if !behind => return,
            // The app reads too slowly. Do what a server does: stop, and go on from the last event later.
            Then::GoOn => true,
            Then::WatchAgain { unwatch } | Then::Remove { unwatch } => unwatch,
        };
        watched.sub = None;
        if let Some(link) = &mut self.link {
            link.subs.remove(&sub);
        }
        if unwatch {
            self.unwatch(sub, now);
        }
        if matches!(then, Then::Remove { .. }) {
            self.watches.remove(&key);
        } else if !behind {
            self.watch_later(key, None, now);
        }
    }
}

impl Subject {
    fn call(&self) -> (&'static str, Map<String, Value>) {
        match self {
            Subject::Session { session, after, .. } => {
                ("watchSession", object(json!({"session": session, "after": after})))
            }
            Subject::Sessions { filter, .. } => ("watchSessions", object(json!(filter))),
            Subject::Account { .. } => ("watchAccount", Map::new()),
            Subject::Projects { .. } => ("watchProjects", Map::new()),
            Subject::Machines { .. } => ("watchMachines", Map::new()),
            Subject::PullRequests { .. } => ("watchPullRequests", Map::new()),
            Subject::Schedules { .. } => ("watchSchedules", Map::new()),
            Subject::Agents { args, .. } => ("watchAgents", object(json!(args))),
            Subject::SharedMemory { .. } => ("watchSharedMemory", Map::new()),
            Subject::EngineUpdate { .. } => ("watchEngineUpdate", Map::new()),
            Subject::Changes { args, .. } => ("watchSessionChanges", object(json!(args))),
            Subject::Terminals { session, .. } => ("watchTerminals", object(json!({"session": session}))),
            Subject::Terminal {
                session,
                terminal,
                after,
                ..
            } => (
                "watchTerminal",
                object(json!({"session": session, "terminal": terminal, "after": after})),
            ),
        }
    }

    fn started(&self, head: Seq) {
        match self {
            Subject::Session { after, items, .. } => items.send(WatchItem::Started { after: *after, head }),
            Subject::Sessions { items, .. } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Account { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Projects { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Machines { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::PullRequests { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Schedules { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Agents { items, .. } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::SharedMemory { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::EngineUpdate { items } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Changes { items, .. } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Terminals { items, .. } => items.send(WatchItem::Started { after: Seq(0), head }),
            Subject::Terminal { after, items, .. } => items.send(WatchItem::Started {
                after: Seq(after.0),
                head,
            }),
        }
    }

    fn ended(&self, error: Box<ErrorObject>) {
        match self {
            Subject::Session { items, .. } => items.send(WatchItem::Ended(error)),
            Subject::Sessions { items, .. } => items.send(WatchItem::Ended(error)),
            Subject::Account { items } => items.send(WatchItem::Ended(error)),
            Subject::Projects { items } => items.send(WatchItem::Ended(error)),
            Subject::Machines { items } => items.send(WatchItem::Ended(error)),
            Subject::PullRequests { items } => items.send(WatchItem::Ended(error)),
            Subject::Schedules { items } => items.send(WatchItem::Ended(error)),
            Subject::Agents { items, .. } => items.send(WatchItem::Ended(error)),
            Subject::SharedMemory { items } => items.send(WatchItem::Ended(error)),
            Subject::EngineUpdate { items } => items.send(WatchItem::Ended(error)),
            Subject::Changes { items, .. } => items.send(WatchItem::Ended(error)),
            Subject::Terminals { items, .. } => items.send(WatchItem::Ended(error)),
            Subject::Terminal { items, .. } => items.send(WatchItem::Ended(error)),
        }
    }

    /// The app has more than the server: start from 0. False for another error, or when it already did, so the error
    /// stands.
    fn restart(&mut self, error: &ErrorObject) -> bool {
        match self {
            Subject::Session { after, items, .. } if error.code == "seq_ahead" && after.0 > 0 => {
                *after = Seq(0);
                items.send(WatchItem::Restarted(Box::new(error.clone())));
                true
            }
            Subject::Terminal { after, items, .. } if error.param.as_deref() == Some("after") && after.0 > 0 => {
                *after = Bytes(0);
                items.send(WatchItem::Restarted(Box::new(error.clone())));
                true
            }
            _ => false,
        }
    }

    /// Passes a push of `bytes` on. Returns whether it brought something new, and what follows.
    fn push(&mut self, push: Push, bytes: usize) -> (bool, Then) {
        match self {
            Subject::Session { after, items, .. } => session_push(after, items, push, bytes),
            Subject::Sessions { items, .. } => list_push(items, "sessionsChanged", push, bytes),
            Subject::Account { items } => list_push(items, "accountChanged", push, bytes),
            Subject::Projects { items } => list_push(items, "projectsChanged", push, bytes),
            Subject::Machines { items } => list_push(items, "machinesChanged", push, bytes),
            Subject::PullRequests { items } => match push.event.as_str() {
                "pullRequestNews" => pass(items, push.payload, bytes, PullRequestPush::News),
                _ => list_push_as(items, "pullRequestsChanged", push, bytes, PullRequestPush::Changed),
            },
            Subject::Schedules { items } => list_push(items, "schedulesChanged", push, bytes),
            Subject::Agents { items, .. } => list_push(items, "agentsChanged", push, bytes),
            Subject::SharedMemory { items } => list_push(items, "sharedMemoryChanged", push, bytes),
            Subject::EngineUpdate { items } => list_push(items, "engineUpdateChanged", push, bytes),
            Subject::Changes { items, .. } => list_push(items, "sessionChanges", push, bytes),
            Subject::Terminals { items, .. } => list_push(items, "terminalsChanged", push, bytes),
            Subject::Terminal { after, items, .. } => terminal_push(after, items, push, bytes),
        }
    }

    /// Whether too much waits for the app to read it.
    fn behind(&self) -> bool {
        match self {
            Subject::Session { items, .. } => items.behind(),
            Subject::Sessions { items, .. } => items.behind(),
            Subject::Account { items } => items.behind(),
            Subject::Projects { items } => items.behind(),
            Subject::Machines { items } => items.behind(),
            Subject::PullRequests { items } => items.behind(),
            Subject::Schedules { items } => items.behind(),
            Subject::Agents { items, .. } => items.behind(),
            Subject::SharedMemory { items } => items.behind(),
            Subject::EngineUpdate { items } => items.behind(),
            Subject::Changes { items, .. } => items.behind(),
            Subject::Terminals { items, .. } => items.behind(),
            Subject::Terminal { items, .. } => items.behind(),
        }
    }
}

fn session_push(after: &mut Seq, items: &Items<SessionPush>, push: Push, bytes: usize) -> (bool, Then) {
    let push = match SessionPush::read(push) {
        Ok(Some(push)) => push,
        Ok(None) => return (false, Then::GoOn),
        Err(error) => {
            items.send(WatchItem::Ended(unreadable(&error)));
            return (false, Then::Remove { unwatch: true });
        }
    };
    match push {
        SessionPush::Events(mut page) => {
            let gap = keep_next(after, &mut page);
            let new = !page.events.is_empty();
            if new {
                items.push(SessionPush::Events(page), bytes);
            }
            (
                new,
                if gap {
                    Then::WatchAgain { unwatch: true }
                } else {
                    Then::GoOn
                },
            )
        }
        SessionPush::Lagged(_) => {
            items.push(push, bytes);
            (false, Then::WatchAgain { unwatch: false })
        }
        SessionPush::Ended(SubscriptionEnded { error }) => {
            items.send(WatchItem::Ended(Box::new(error)));
            (false, Then::Remove { unwatch: false })
        }
        SessionPush::Live(_) | SessionPush::Delta(_) | SessionPush::Queue(_) | SessionPush::Requests(_) => {
            items.push(push, bytes);
            (false, Then::GoOn)
        }
    }
}

/// Passes output on only when it goes on from `after`, or from a later byte that the server says is its first.
fn terminal_push(after: &mut Bytes, items: &Items<TerminalPush>, push: Push, bytes: usize) -> (bool, Then) {
    let push = match TerminalPush::read(push) {
        Ok(Some(push)) => push,
        Ok(None) => return (false, Then::GoOn),
        Err(error) => {
            items.send(WatchItem::Ended(unreadable(&error)));
            return (false, Then::Remove { unwatch: true });
        }
    };
    match push {
        TerminalPush::Output(output) => {
            if output.at != *after && !(output.truncated && output.at > *after) {
                return (false, Then::WatchAgain { unwatch: true });
            }
            *after = output.end();
            items.push(TerminalPush::Output(output), bytes);
            (true, Then::GoOn)
        }
        TerminalPush::Exit(_) => {
            items.push(push, bytes);
            (true, Then::Remove { unwatch: false })
        }
        TerminalPush::Lagged(_) => {
            items.push(push, bytes);
            (false, Then::WatchAgain { unwatch: false })
        }
        TerminalPush::Ended(SubscriptionEnded { error }) => {
            items.send(WatchItem::Ended(Box::new(error)));
            (false, Then::Remove { unwatch: false })
        }
    }
}

/// Keeps the events that follow `after` one by one, and moves `after` on. Returns whether the page has a gap.
fn keep_next(after: &mut Seq, page: &mut SessionEvents) -> bool {
    let mut gap = false;
    page.events.retain(|event| {
        gap |= event.seq.0 > after.0 + 1;
        let next = !gap && event.seq.0 == after.0 + 1;
        if next {
            *after = event.seq;
        }
        next
    });
    gap
}

fn list_push<P: DeserializeOwned>(items: &Items<P>, name: &str, push: Push, bytes: usize) -> (bool, Then) {
    list_push_as(items, name, push, bytes, |push| push)
}

/// Passes a list's push on as one of the kinds that its subscription has.
fn list_push_as<Q: DeserializeOwned, P>(
    items: &Items<P>,
    name: &str,
    push: Push,
    bytes: usize,
    kind: impl Fn(Q) -> P,
) -> (bool, Then) {
    match push.event.as_str() {
        event if event == name => {
            // Each watch starts from the first page, so a list that never gets to its last page got nowhere.
            let whole = push.payload.get("more") != Some(&Value::Bool(true));
            let (read, then) = pass(items, push.payload, bytes, kind);
            (read && whole, then)
        }
        "lagged" => (false, Then::WatchAgain { unwatch: false }),
        "subscriptionEnded" => {
            let error = serde_json::from_value(push.payload).map_or_else(
                |error| unreadable(&error),
                |SubscriptionEnded { error }| Box::new(error),
            );
            items.send(WatchItem::Ended(error));
            (false, Then::Remove { unwatch: false })
        }
        _ => (false, Then::GoOn),
    }
}

/// Gives the app a push. Returns whether it could be read.
fn pass<Q: DeserializeOwned, P>(items: &Items<P>, payload: Value, bytes: usize, kind: impl Fn(Q) -> P) -> (bool, Then) {
    match serde_json::from_value(payload) {
        Ok(push) => {
            items.push(kind(push), bytes);
            (true, Then::GoOn)
        }
        Err(error) => {
            items.send(WatchItem::Ended(unreadable(&error)));
            (false, Then::Remove { unwatch: true })
        }
    }
}

fn read<T: DeserializeOwned>(ok: Map<String, Value>) -> Result<T, serde_json::Error> {
    serde_json::from_value(Value::Object(ok))
}

/// The server sent a push or an answer this client cannot read. The code is the client's own.
pub(super) fn unreadable(error: &serde_json::Error) -> Box<ErrorObject> {
    Box::new(ErrorObject::new(
        "unreadable_push",
        format!("The server sent something this app cannot read: {error}"),
    ))
}
