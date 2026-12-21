//! Calls that wait for an answer.

use std::time::Duration;

use futures::channel::oneshot;
use nexus_protocol::Call;
use nexus_protocol::args::RefreshAuthAnswer;
use nexus_protocol::envelope::{CallId, SubId};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use serde_json::{Map, Value, json};

use super::{CallCommand, Connection, Link, WatchKey};
use crate::client::CallError;

/// Calls about the connection they go out on. On the next one they mean something else, or nothing.
const OF_ONE_CONNECTION: [&str; 6] = [
    "answerUiRequest",
    "refreshAuth",
    "unwatch",
    "watchAccount",
    "watchSession",
    "watchSessions",
];

type Answer = Result<Map<String, Value>, Box<ErrorObject>>;

#[derive(Debug)]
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
#[derive(Debug)]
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
        self.ask(&call, args, safe, deadline, Reply::App(reply));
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
                Reply::RefreshAuth,
            );
        }
    }

    pub(super) fn ask_watch(&mut self, call: &str, args: Map<String, Value>, key: WatchKey, now: Duration) -> CallId {
        self.ask(call, args, false, now + self.timings.answer, Reply::Watch(key))
    }

    pub(super) fn unwatch(&mut self, sub: SubId, now: Duration) {
        let args = object(json!({"sub": sub}));
        self.ask("unwatch", args, false, now + self.timings.answer, Reply::Nobody);
    }

    pub(super) fn ping(&mut self, now: Duration) -> CallId {
        let within = self.link.as_ref().map(Link::ping_interval).unwrap_or_default();
        self.ask("ping", Map::new(), false, now + within, Reply::Ping)
    }

    fn ask(&mut self, call: &str, args: Map<String, Value>, safe: bool, deadline: Duration, reply: Reply) -> CallId {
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
        self.send_calls();
        id
    }

    /// Sends every call that waits, oldest first, when the connection is up.
    pub(super) fn send_calls(&mut self) {
        let Some(link) = &self.link else {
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
            outbox.push_back(call.frame.clone());
            call.sent = true;
            false
        });
        for (_, call) in refused {
            let bytes = call.frame.len();
            call.fail(CallError::TooLarge { bytes, limit });
        }
    }

    pub(super) fn answered(&mut self, id: CallId, answer: Answer, now: Duration) {
        let Some(call) = self.calls.remove(&id) else {
            return;
        };
        match call.reply {
            // The app may have dropped its future.
            Reply::App(reply) => drop(reply.send(answer.map_err(CallError::Refused))),
            Reply::Watch(key) => self.watch_answered(key, answer, now),
            Reply::Ping => {
                if let Some(link) = &mut self.link {
                    link.ping = None;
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

    /// Fails the calls whose time is up. Returns whether one was the `ping` of a quiet connection.
    pub(super) fn time_out_calls(&mut self, now: Duration) -> bool {
        let late: Vec<Pending> = self
            .calls
            .extract_if(.., |_, call| call.deadline <= now)
            .map(|(_, call)| call)
            .collect();
        let mut silent = false;
        for call in late {
            match call.reply {
                Reply::Ping => silent = true,
                Reply::Watch(key) => self.watch_later(key, None, now),
                _ => call.fail(CallError::TimedOut),
            }
        }
        silent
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
