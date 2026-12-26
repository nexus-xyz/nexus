//! Calls that wait for an answer.

use std::time::Duration;

use futures::channel::oneshot;
use nexus_protocol::Call;
use nexus_protocol::args::RefreshAuthAnswer;
use nexus_protocol::envelope::{CallId, SubId};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use serde_json::{Map, Value, json};

use super::watches::unreadable;
use super::{CallCommand, Connection, WatchKey};
use crate::client::CallError;

/// Calls about the connection they go out on. On the next one they mean something else, or nothing.
const OF_ONE_CONNECTION: &[&str] = &[
    "answerUiRequest",
    "refreshAuth",
    "unwatch",
    "watchAccount",
    "watchAgents",
    "watchEngineUpdate",
    "watchMachines",
    "watchProjects",
    "watchPullRequests",
    "watchSchedules",
    "watchSession",
    "watchSessions",
    "watchTerminals",
    "watchSharedMemory",
];

type Answer = Result<Map<String, Value>, Box<ErrorObject>>;

// No `Debug`: a frame can hold a token, or a person's words.
pub(super) struct Pending {
    /// The whole frame, ready to send again.
    frame: String,
    sent: bool,
    /// A read, or a change with an `idempotencyKey`: sending it twice does no harm.
    safe: bool,
    pub(super) deadline: Duration,
    reply: Reply,
}

/// Who waits for the answer.
enum Reply {
    App(oneshot::Sender<Result<Map<String, Value>, CallError>>),
    Watch(WatchKey),
    Ping,
    RefreshAuth,
    /// Nobody: the answer to `unwatch`.
    Nobody,
}

impl Connection {
    pub(crate) fn call(&mut self, command: CallCommand, now: Duration) {
        let CallCommand { call, args, reply } = command;
        // An operation this version does not know may change state.
        let read = ops::find(&call).is_some_and(|entry| !entry.info.changes_state)
            && !OF_ONE_CONNECTION.contains(&call.as_str());
        let safe = read || args.contains_key("idempotencyKey");
        let held = args.get("waitMs").and_then(Value::as_u64).unwrap_or_default();
        let deadline = now + self.timings.answer + Duration::from_millis(held);
        self.ask(&call, args, safe, deadline, now, Reply::App(reply));
    }

    /// Puts a new token on the connection.
    pub(crate) fn refresh_auth(&mut self, token: String, now: Duration) {
        if self.link.is_some() {
            let args = object(json!({"token": token}));
            self.ask(
                "refreshAuth",
                args,
                false,
                now + self.timings.answer,
                now,
                Reply::RefreshAuth,
            );
        }
    }

    pub(super) fn ask_watch(&mut self, call: &str, args: Map<String, Value>, key: WatchKey, now: Duration) -> CallId {
        self.ask(call, args, false, now + self.timings.answer, now, Reply::Watch(key))
    }

    pub(super) fn unwatch(&mut self, sub: SubId, now: Duration) {
        let args = object(json!({"sub": sub}));
        self.ask("unwatch", args, false, now + self.timings.answer, now, Reply::Nobody);
    }

    /// Asks the server for a sign of life.
    pub(super) fn ping(&mut self, now: Duration, waiting: bool) {
        let within = self.link.as_ref().map(|link| link.pulse.every).unwrap_or_default();
        let id = self.ask("ping", Map::new(), false, now + within, now, Reply::Ping);
        if let Some(link) = &mut self.link {
            link.pulse.pinged(id, now, waiting);
        }
    }

    /// The app thinks the connection may be dead, such as after the computer slept: find out soon.
    pub(crate) fn check(&mut self, now: Duration) {
        if self.link.as_ref().is_some_and(|link| !link.pulse.asks()) {
            self.ping(now, false);
        }
        if let Some(link) = &mut self.link {
            link.pulse.check(now);
        }
    }

    /// Whether a call went out and has no answer yet. A `ping` does not count.
    pub(super) fn waiting(&self) -> bool {
        self.calls
            .values()
            .any(|call| call.sent && !matches!(call.reply, Reply::Ping))
    }

    fn ask(
        &mut self,
        call: &str,
        args: Map<String, Value>,
        safe: bool,
        deadline: Duration,
        now: Duration,
        reply: Reply,
    ) -> CallId {
        let id = self.next_id;
        self.next_id += 1;
        let frame = json!(Call {
            id,
            call: call.to_owned(),
            args
        })
        .to_string();
        self.calls.insert(
            id,
            Pending {
                frame,
                sent: false,
                safe,
                deadline,
                reply,
            },
        );
        self.send_calls(now);
        id
    }

    /// Sends every call that waits, oldest first, when the connection is up.
    pub(super) fn send_calls(&mut self, now: Duration) {
        let mut waiting = self.waiting();
        let Some(link) = &mut self.link else {
            return;
        };
        let limit = link.limits.frame_bytes;
        let outbox = &mut self.outbox;
        let refused = self.calls.extract_if(.., |_, call| {
            if call.sent {
                return false;
            }
            // The app gave up on a call that never left.
            if matches!(&call.reply, Reply::App(reply) if reply.is_canceled()) {
                return true;
            }
            if call.frame.len() > limit as usize {
                return true;
            }
            if !matches!(call.reply, Reply::Ping) {
                link.pulse.sent(now, call.frame.len(), !waiting);
                waiting = true;
            }
            outbox.push_back(call.frame.clone());
            call.sent = true;
            false
        });
        let refused: Vec<Pending> = refused.map(|(_, call)| call).collect();
        for call in refused {
            let error = CallError::TooLarge {
                bytes: call.frame.len(),
                limit,
            };
            match call.reply {
                // The same watch is as large the next time.
                Reply::Watch(key) => {
                    let ended = ErrorObject::new("call_too_large", error.to_string());
                    self.remove_watch(key, Box::new(ended));
                }
                _ => call.fail(error),
            }
        }
    }

    pub(super) fn answered(&mut self, id: CallId, answer: Answer, now: Duration) {
        let Some(call) = self.calls.remove(&id) else {
            return self.answered_late(id, answer, now);
        };
        match call.reply {
            // The app may have dropped its future.
            Reply::App(reply) => drop(reply.send(answer.map_err(CallError::Refused))),
            Reply::Watch(key) => self.watch_answered(key, answer, now),
            Reply::Ping => {
                if let Some(link) = &mut self.link {
                    link.pulse.answered(id);
                }
            }
            // A refused token changes nothing now: the server closes with 4001 when the old one ends.
            Reply::RefreshAuth => {
                let expires = answer
                    .ok()
                    .and_then(|ok| serde_json::from_value::<RefreshAuthAnswer>(Value::Object(ok)).ok())
                    .and_then(|answer| answer.expires_at);
                if let (Some(link), Some(expires)) = (&mut self.link, expires) {
                    link.refresh_at = link.refresh_time(&expires, now, &self.timings);
                }
            }
            Reply::Nobody => {}
        }
    }

    /// The server refused the token, so it did nothing for call `id`: the next connection asks again. False for a call
    /// that belongs to this connection.
    pub(super) fn ask_again(&mut self, id: CallId) -> bool {
        match self.calls.get_mut(&id) {
            Some(call) if matches!(call.reply, Reply::App(_) | Reply::Watch(_)) => {
                call.sent = false;
                true
            }
            _ => false,
        }
    }

    /// An answer to a call that timed out. The app watched again since, so a late `watch…` answer brings a second
    /// subscription: end it.
    fn answered_late(&mut self, id: CallId, answer: Answer, now: Duration) {
        let late = self.link.as_mut().is_some_and(|link| link.late_watches.remove(&id));
        if let (true, Ok(ok)) = (late, answer) {
            self.unwatch_answer(ok, now);
        }
    }

    /// An answer this version cannot read. Nothing better comes, so the call fails now.
    pub(super) fn answered_unreadably(&mut self, id: CallId, why: &serde_json::Error) {
        let Some(call) = self.calls.remove(&id) else {
            return;
        };
        match call.reply {
            Reply::Watch(key) => self.remove_watch(key, unreadable(why)),
            // The server is there, whatever it said.
            Reply::Ping => {
                if let Some(link) = &mut self.link {
                    link.pulse.answered(id);
                }
            }
            _ => call.fail(CallError::Unreadable(why.to_string())),
        }
    }

    /// Fails the calls whose time is up.
    pub(super) fn time_out_calls(&mut self, now: Duration) {
        let late: Vec<(CallId, Pending)> = self.calls.extract_if(.., |_, call| call.deadline <= now).collect();
        for (id, call) in late {
            match call.reply {
                Reply::Watch(key) => {
                    if let Some(link) = &mut self.link {
                        link.late_watches.insert(id);
                    }
                    self.watch_later(key, None, now);
                }
                _ => call.fail(CallError::TimedOut),
            }
        }
    }

    /// The connection dropped: keep the app's calls that are safe to send again, or that never left.
    pub(super) fn lose_calls(&mut self, sent_were_too_large: bool) {
        let lost = self.calls.extract_if(.., |_, call| {
            let keep = matches!(call.reply, Reply::App(_)) && (!call.sent || call.safe && !sent_were_too_large);
            call.sent = false;
            !keep
        });
        for (_, call) in lost {
            call.fail(CallError::Lost);
        }
    }

    pub(super) fn fail_calls(&mut self) {
        for call in std::mem::take(&mut self.calls).into_values() {
            call.fail(CallError::NotConnected);
        }
    }
}

impl Pending {
    fn fail(self, error: CallError) {
        if let Reply::App(reply) = self.reply {
            let _ = reply.send(Err(error));
        }
    }
}

pub(super) fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}
