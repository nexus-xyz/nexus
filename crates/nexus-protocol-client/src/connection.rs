//! What the client knows about its calls and subscriptions, with no I/O: commands and frames go in, frames to send
//! come out, and every wait is a deadline the driver sleeps for. It outlives each socket: calls that wait and
//! subscriptions go on with the next one.

mod calls;
mod watches;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::Duration;

use futures::channel::oneshot;
use nexus_protocol::agents::{AgentsChanged, WatchAgentsArgs};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::envelope::{CallId, SubId};
use nexus_protocol::hello::{Limits, ServerKind};
use nexus_protocol::machines::MachinesChanged;
use nexus_protocol::projects::ProjectsChanged;
use nexus_protocol::schedules::SchedulesChanged;
use nexus_protocol::session::{AccountChanged, SessionPush, SessionsChanged};
use nexus_protocol::shared_memory::SharedMemoryChanged;
use nexus_protocol::terminals::TerminalPush;
use nexus_protocol::wire::{Bytes, Seq, Time};
use nexus_protocol::workspace::{SessionChanges, WatchSessionChangesArgs};
use nexus_protocol::{ServerFrame, ServerHello};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::client::CallError;
use crate::config::Timings;
use crate::hello::timing;
use crate::reconnect::{End, Waits};
use crate::watch::Items;

use calls::Pending;
use watches::Watched;

/// Names a subscription for the client's lifetime. The server's `sub` changes with each connection.
pub(crate) type WatchKey = u64;

/// What a handle asks of the driver.
#[derive(Debug)]
pub(crate) enum Command {
    Call(CallCommand),
    Watch(WatchCommand),
    Unwatch(WatchKey),
    /// The app read everything that waited for it on a subscription that had too much.
    CaughtUp(WatchKey),
    Reconnect,
    Close,
}

pub(crate) struct CallCommand {
    pub call: String,
    pub args: Map<String, Value>,
    pub reply: oneshot::Sender<Result<Map<String, Value>, CallError>>,
}

/// Leaves the arguments out: they hold a person's words.
impl std::fmt::Debug for CallCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallCommand")
            .field("call", &self.call)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub(crate) struct WatchCommand {
    pub key: WatchKey,
    pub subject: Subject,
}

/// What a subscription watches, and where its pushes go.
#[derive(Debug)]
pub(crate) enum Subject {
    Session {
        session: String,
        /// The last event that reached the app.
        after: Seq,
        items: Items<SessionPush>,
    },
    Sessions {
        filter: WatchSessionsArgs,
        items: Items<SessionsChanged>,
    },
    Account {
        items: Items<AccountChanged>,
    },
    Projects {
        items: Items<ProjectsChanged>,
    },
    Machines {
        items: Items<MachinesChanged>,
    },
    Schedules {
        items: Items<SchedulesChanged>,
    },
    Agents {
        args: WatchAgentsArgs,
        items: Items<AgentsChanged>,
    },
    SharedMemory {
        items: Items<SharedMemoryChanged>,
    },
    Changes {
        args: WatchSessionChangesArgs,
        items: Items<SessionChanges>,
    },
    Terminal {
        session: String,
        terminal: String,
        /// The cursor after the last byte that reached the app.
        after: Bytes,
        items: Items<TerminalPush>,
    },
}

/// The connection answered nothing for too long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Broken;

/// A `ping` that waits for its answer.
#[derive(Debug, Clone, Copy)]
struct Ping {
    id: CallId,
    sent: Duration,
}

/// The open connection.
#[derive(Debug)]
struct Link {
    limits: Limits,
    /// When the last frame or WebSocket ping came.
    heard: Duration,
    ping: Option<Ping>,
    subs: HashMap<SubId, WatchKey>,
    /// The `watch…` calls that timed out. Their answers can still come, each with a subscription nobody wants.
    late_watches: HashSet<CallId>,
    /// The server's clock at `now` 0 of ours, to read `expiresAt`.
    clock: Option<OffsetDateTime>,
    /// When to get a new token.
    refresh_at: Option<Duration>,
}

// No `Debug`: the frames hold tokens and a person's words.
pub(crate) struct Connection {
    timings: Timings,
    next_id: CallId,
    /// By id, so what waits goes out in the order it was asked.
    calls: BTreeMap<CallId, Pending>,
    watches: BTreeMap<WatchKey, Watched>,
    link: Option<Link>,
    /// Frames for the socket.
    pub(crate) outbox: VecDeque<String>,
}

impl Connection {
    pub(crate) fn new(timings: Timings) -> Self {
        Connection {
            timings,
            next_id: 1,
            calls: BTreeMap::new(),
            watches: BTreeMap::new(),
            link: None,
            outbox: VecDeque::new(),
        }
    }

    /// The server took the hello: send what waits and watch everything again.
    pub(crate) fn up(&mut self, hello: &ServerHello, now: Duration) {
        let clock = parse(&hello.now).and_then(|time| time.checked_sub(time::Duration::try_from(now).ok()?));
        let mut link = Link {
            limits: hello.limits,
            heard: now,
            ping: None,
            subs: HashMap::new(),
            late_watches: HashSet::new(),
            clock,
            refresh_at: None,
        };
        // Only Gateway takes `refreshAuth`.
        if hello.server.kind == ServerKind::Gateway {
            let expires = hello.auth.as_ref().and_then(|auth| auth.expires_at.as_ref());
            link.refresh_at = expires.and_then(|at| link.refresh_time(at, now, &self.timings));
        }
        self.link = Some(link);
        self.send_calls();
        let keys: Vec<WatchKey> = self.watches.keys().copied().collect();
        for key in keys {
            self.start_watch(key, now);
        }
    }

    /// The socket is gone. Calls that are safe to repeat wait for the next one. `answered_too_large`: the server
    /// closed with 1009, so repeating what was sent would close the next connection too.
    pub(crate) fn down(&mut self, answered_too_large: bool) {
        self.link = None;
        self.outbox.clear();
        self.lose_calls(answered_too_large);
        for watched in self.watches.values_mut() {
            watched.dropped();
        }
    }

    /// The client stops for now: nothing that waits will be sent. Subscriptions stay, for a later reconnect.
    pub(crate) fn stop(&mut self) {
        self.down(false);
        self.fail_calls();
    }

    /// The app asks for a new subscription.
    pub(crate) fn watch(&mut self, command: WatchCommand, now: Duration) {
        self.watches.insert(command.key, Watched::new(command.subject));
        self.start_watch(command.key, now);
    }

    /// Something came from the server.
    pub(crate) fn heard(&mut self, now: Duration) {
        if let Some(link) = &mut self.link {
            link.heard = now;
        }
    }

    /// Reads a frame. An error says how the connection ended.
    pub(crate) fn frame(&mut self, text: &str, now: Duration) -> Result<(), End> {
        self.heard(now);
        match serde_json::from_str(text) {
            Ok(ServerFrame::Ok { id, ok }) => self.answered(id, Ok(ok), now),
            // The server closes the connection of such a token too, but only at its next check.
            Ok(ServerFrame::Error { id: Some(id), error }) if error.code == "invalid_token" && self.ask_again(id) => {
                return Err(End::token_over());
            }
            Ok(ServerFrame::Error { id: Some(id), error }) => self.answered(id, Err(Box::new(error)), now),
            Ok(ServerFrame::Push(push)) => self.pushed(push, text.len(), now),
            // A second hello, or an error about no call: the close that follows says what to do.
            Ok(ServerFrame::Hello { .. } | ServerFrame::Error { id: None, .. }) => {}
            // A later server may send a frame this version does not know. Text that is not JSON is a broken connection.
            Err(why) => {
                let frame: Map<String, Value> = serde_json::from_str(text).map_err(|_| End::default())?;
                let answers = frame.contains_key("ok") || frame.contains_key("error");
                if let Some(id) = frame.get("id").and_then(Value::as_u64).filter(|_| answers) {
                    self.answered_unreadably(id, &why);
                }
            }
        }
        Ok(())
    }

    /// Does what is due. An error means the server went silent.
    pub(crate) fn tick(&mut self, now: Duration) -> Result<(), Broken> {
        let silent = self.time_out_calls(now);
        if silent {
            return Err(Broken);
        }
        self.retry_watches(now);
        if self
            .link
            .as_ref()
            .is_some_and(|link| link.ping_at().is_some_and(|at| at <= now))
        {
            self.ping(now);
        }
        Ok(())
    }

    /// When [`tick`](Self::tick) next has something to do.
    pub(crate) fn deadline(&self) -> Option<Duration> {
        let quiet = self.link.as_ref().and_then(Link::ping_at);
        let calls = self.calls.values().map(|call| call.deadline);
        let retries = self.watches.values().filter_map(|watched| watched.retry_at);
        let refresh = self.link.as_ref().and_then(|link| link.refresh_at);
        calls.chain(retries).chain(quiet).chain(refresh).min()
    }

    /// The waits between tries of a subscription, as long as those between connections.
    fn waits(&self) -> Waits {
        self.link
            .as_ref()
            .map(|link| Waits::from(&link.limits))
            .unwrap_or_default()
    }

    /// Whether it is time to get a new token. True once per token.
    pub(crate) fn refresh_due(&mut self, now: Duration) -> bool {
        self.link
            .as_mut()
            .is_some_and(|link| link.refresh_at.take_if(|at| *at <= now).is_some())
    }
}

impl Link {
    /// How often the server pings, which is also how long an answer to our `ping` may take.
    fn ping_interval(&self) -> Duration {
        timing(self.limits.ping_interval_ms, Duration::from_secs(1))
    }

    /// When to call `ping`, if nothing comes before: a quarter past the server's own ping. While a ping waits for its
    /// answer, that call's deadline counts.
    fn ping_at(&self) -> Option<Duration> {
        self.ping
            .is_none()
            .then(|| self.heard + self.ping_interval().mul_f64(1.25))
    }

    /// The time for the `ping`'s answer is up. Returns whether something else came since: then the server is there.
    fn heard_since_ping(&mut self) -> bool {
        self.ping.take().is_some_and(|ping| self.heard > ping.sent)
    }

    /// When to refresh a token that ends at `expires`: `refresh_before` earlier, or halfway for a short-lived one.
    fn refresh_time(&self, expires: &Time, now: Duration, timings: &Timings) -> Option<Duration> {
        let end = Duration::try_from(parse(expires)? - self.clock?).ok()?;
        let left = end.checked_sub(now)?;
        Some(now + left.saturating_sub(timings.refresh_before).max(left / 2))
    }
}

fn parse(time: &Time) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(&time.0, &Rfc3339).ok()
}
