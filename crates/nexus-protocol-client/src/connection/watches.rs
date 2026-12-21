//! Subscriptions: started on each connection, and again when the app falls behind.

use std::time::Duration;

use nexus_protocol::Push;
use nexus_protocol::args::{WatchAnswer, WatchSessionAnswer};
use nexus_protocol::envelope::{CallId, SubId};
use nexus_protocol::error::{ErrorObject, ErrorType};
use nexus_protocol::session::{SessionEvents, SessionPush, SubscriptionEnded};
use nexus_protocol::wire::Seq;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::calls::object;
use super::{Connection, Items, Subject, WatchKey};
use crate::reconnect::retry_after;
use crate::watch::WatchItem;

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
        let (call, args) = watched.subject.call();
        let id = self.ask_watch(call, args, key, now);
        if let Some(watched) = self.watches.get_mut(&key) {
            watched.asked = Some(id);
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

    pub(super) fn watch_answered(
        &mut self,
        key: WatchKey,
        answer: Result<Map<String, Value>, Box<ErrorObject>>,
        now: Duration,
    ) {
        let Some(watched) = self.watches.get_mut(&key) else {
            // Dropped while the call was out.
            if let Ok(ok) = answer
                && let Ok(WatchAnswer { sub }) = read(ok)
            {
                self.end_sub(sub, now);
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
        if error.code == "seq_ahead" && watched.subject.restart(&error) {
            return self.start_watch(key, now);
        }
        if matches!(error.kind, ErrorType::RateLimit | ErrorType::ServerError) || error.code == "host_offline" {
            let wait = retry_after(&error).unwrap_or(self.waits().base);
            return self.watch_later(key, Some(wait), now);
        }
        self.remove_watch(key, error);
    }

    fn remove_watch(&mut self, key: WatchKey, error: Box<ErrorObject>) {
        if let Some(watched) = self.watches.remove(&key) {
            watched.subject.ended(error);
        }
    }

    pub(super) fn pushed(&mut self, push: Push, now: Duration) {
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
        let (new, then) = watched.subject.push(push);
        if new {
            watched.tries = 0;
        }
        let (Then::WatchAgain { unwatch } | Then::Remove { unwatch }) = then else {
            return;
        };
        if let Some(link) = &mut self.link {
            link.subs.remove(&sub);
        }
        if unwatch {
            self.unwatch(sub, now);
        }
        if matches!(then, Then::Remove { .. }) {
            self.watches.remove(&key);
        } else {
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
        }
    }

    // A send fails only when the app dropped its `Watch`: the `unwatch` that follows ends the subscription.

    fn started(&self, head: Seq) {
        match self {
            Subject::Session { after, items, .. } => {
                drop(items.unbounded_send(WatchItem::Started { after: *after, head }))
            }
            Subject::Sessions { items, .. } => drop(items.unbounded_send(WatchItem::Started { after: Seq(0), head })),
            Subject::Account { items } => drop(items.unbounded_send(WatchItem::Started { after: Seq(0), head })),
        }
    }

    fn ended(&self, error: Box<ErrorObject>) {
        match self {
            Subject::Session { items, .. } => drop(items.unbounded_send(WatchItem::Ended(error))),
            Subject::Sessions { items, .. } => drop(items.unbounded_send(WatchItem::Ended(error))),
            Subject::Account { items } => drop(items.unbounded_send(WatchItem::Ended(error))),
        }
    }

    /// `seq_ahead`: start from 0. False when it already did, so the error stands.
    fn restart(&mut self, error: &ErrorObject) -> bool {
        match self {
            Subject::Session { after, items, .. } if after.0 > 0 => {
                *after = Seq(0);
                drop(items.unbounded_send(WatchItem::Restarted(Box::new(error.clone()))));
                true
            }
            _ => false,
        }
    }

    /// Passes a push on. Returns whether it brought something new, and what follows.
    fn push(&mut self, push: Push) -> (bool, Then) {
        match self {
            Subject::Session { after, items, .. } => session_push(after, items, push),
            Subject::Sessions { items, .. } => list_push(items, "sessionsChanged", push),
            Subject::Account { items } => list_push(items, "accountChanged", push),
        }
    }
}

fn session_push(after: &mut Seq, items: &Items<SessionPush>, push: Push) -> (bool, Then) {
    let push = match SessionPush::read(push) {
        Ok(Some(push)) => push,
        Ok(None) => return (false, Then::GoOn),
        Err(error) => {
            let _ = items.unbounded_send(WatchItem::Ended(unreadable(&error)));
            return (false, Then::Remove { unwatch: true });
        }
    };
    match push {
        SessionPush::Events(mut page) => {
            let gap = keep_next(after, &mut page);
            let new = !page.events.is_empty();
            if new {
                let _ = items.unbounded_send(WatchItem::Push(SessionPush::Events(page)));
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
            let _ = items.unbounded_send(WatchItem::Push(push));
            (false, Then::WatchAgain { unwatch: false })
        }
        SessionPush::Ended(SubscriptionEnded { error }) => {
            let _ = items.unbounded_send(WatchItem::Ended(Box::new(error)));
            (false, Then::Remove { unwatch: false })
        }
        SessionPush::Live(_) | SessionPush::Delta(_) => {
            let _ = items.unbounded_send(WatchItem::Push(push));
            (false, Then::GoOn)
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

fn list_push<P: DeserializeOwned>(items: &Items<P>, name: &str, push: Push) -> (bool, Then) {
    match push.event.as_str() {
        event if event == name => {
            // Each watch starts from the first page, so a list that never gets to its last page got nowhere.
            let whole = push.payload.get("more") != Some(&Value::Bool(true));
            match serde_json::from_value(push.payload) {
                Ok(push) => {
                    let _ = items.unbounded_send(WatchItem::Push(push));
                    (whole, Then::GoOn)
                }
                Err(error) => {
                    let _ = items.unbounded_send(WatchItem::Ended(unreadable(&error)));
                    (false, Then::Remove { unwatch: true })
                }
            }
        }
        "lagged" => (false, Then::WatchAgain { unwatch: false }),
        "subscriptionEnded" => {
            let error = serde_json::from_value(push.payload).map_or_else(
                |error| unreadable(&error),
                |SubscriptionEnded { error }| Box::new(error),
            );
            let _ = items.unbounded_send(WatchItem::Ended(error));
            (false, Then::Remove { unwatch: false })
        }
        _ => (false, Then::GoOn),
    }
}

fn read<T: DeserializeOwned>(ok: Map<String, Value>) -> Result<T, serde_json::Error> {
    serde_json::from_value(Value::Object(ok))
}

/// The server sent a push or an answer this client cannot read. The code is the client's own.
fn unreadable(error: &serde_json::Error) -> Box<ErrorObject> {
    Box::new(ErrorObject::new(
        "unreadable_push",
        format!("The server sent something this app cannot read: {error}"),
    ))
}
