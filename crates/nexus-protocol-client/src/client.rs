//! The handle an app calls and watches through.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::Stream;
use futures::channel::{mpsc, oneshot};
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::error::{ErrorObject, ErrorType};
use nexus_protocol::session::{AccountChanged, SessionPush, SessionsChanged};
use nexus_protocol::wire::Seq;
use nexus_protocol::{Operation, ServerHello};
use serde_json::{Map, Value};

use crate::config::Config;
use crate::connection::{CallCommand, Command, Subject, WatchCommand};
use crate::driver::Driver;
use crate::reconnect::retry_after;
use crate::runtime::Runtime;
use crate::shared::{Shared, Status};
use crate::transport::Transport;
use crate::watch::{Unwatch, Watch, WatchItem};

/// Why a call has no answer the app can use.
#[derive(Debug, Clone, PartialEq)]
pub enum CallError {
    /// The server answered with this error.
    Refused(Box<ErrorObject>),
    /// The connection dropped before the answer, and the call was not safe to send again. The server may have done it.
    Lost,
    /// No answer in time. The server may have done it.
    TimedOut,
    /// The call is larger than the server's `limits.frameBytes`. It was not sent.
    TooLarge { bytes: usize, limit: u32 },
    /// The client does not connect now: see [`Status::Stopped`] and [`Status::Closed`]. It was not sent.
    NotConnected,
    /// The arguments or the answer do not fit the operation.
    Unreadable(String),
}

impl CallError {
    /// The server's error code, such as `prompt_not_open`.
    pub fn code(&self) -> Option<&str> {
        match self {
            CallError::Refused(error) => Some(&error.code),
            _ => None,
        }
    }

    /// Whether to send the same call again, and after how long. `safe`: a read, or a call with an `idempotencyKey`.
    pub fn retry_after(&self, safe: bool) -> Option<Duration> {
        match self {
            CallError::Refused(error) if error.kind == ErrorType::RateLimit => {
                Some(retry_after(error).unwrap_or(Duration::from_secs(1)))
            }
            CallError::Refused(error) if error.kind == ErrorType::ServerError || error.code == "host_offline" => {
                safe.then(|| retry_after(error).unwrap_or(Duration::from_secs(1)))
            }
            CallError::Lost | CallError::TimedOut => safe.then_some(Duration::ZERO),
            _ => None,
        }
    }
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::Refused(error) => f.write_str(&error.message),
            CallError::Lost => f.write_str("The connection dropped before the answer."),
            CallError::TimedOut => f.write_str("No answer in time."),
            CallError::TooLarge { bytes, limit } => {
                write!(f, "Too large to send: {bytes} bytes, and the limit is {limit}.")
            }
            CallError::NotConnected => f.write_str("Not connected."),
            CallError::Unreadable(why) => write!(f, "The answer could not be read: {why}"),
        }
    }
}

impl std::error::Error for CallError {}

/// The app's handle on one server. Clones share the connection. The connection closes when the last handle and the
/// last [`Watch`] are gone, or on [`close`](Self::close).
#[derive(Debug, Clone)]
pub struct Client {
    commands: mpsc::UnboundedSender<Command>,
    shared: Shared,
    watches: Arc<AtomicU64>,
}

impl Client {
    /// A handle, and the driver that keeps the connection. Nothing happens until the app runs the driver.
    pub fn new(config: Config, transport: impl Transport, runtime: impl Runtime) -> (Client, Driver) {
        let (commands, receiver) = mpsc::unbounded();
        let shared = Shared::new();
        let client = Client {
            commands,
            shared: shared.clone(),
            watches: Arc::default(),
        };
        let driver = Driver::new(config, Box::new(transport), Box::new(runtime), receiver, shared);
        (client, driver)
    }

    /// A new `idempotencyKey`. Keep it with the change it names, and use it again when you send that change again.
    pub fn new_key() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    /// Calls an operation. The call goes out now, in order with the others, whether or not the future is polled yet.
    pub fn call<O: Operation>(&self, args: &O::Args) -> impl Future<Output = Result<O::Answer, CallError>> + use<O> {
        let sent = match serde_json::to_value(args) {
            Ok(Value::Object(args)) => Ok(self.request(O::INFO.name, args)),
            // An operation without arguments.
            Ok(Value::Null) => Ok(self.request(O::INFO.name, Map::new())),
            Ok(_) => Err("the arguments are not an object".to_owned()),
            Err(error) => Err(error.to_string()),
        };
        async move {
            let ok = sent.map_err(CallError::Unreadable)?.await?;
            serde_json::from_value(Value::Object(ok)).map_err(|error| CallError::Unreadable(error.to_string()))
        }
    }

    /// Calls an operation by name, with plain JSON.
    pub fn request(
        &self,
        call: &str,
        args: Map<String, Value>,
    ) -> impl Future<Output = Result<Map<String, Value>, CallError>> + use<> {
        let (reply, answer) = oneshot::channel();
        let sent = self.commands.unbounded_send(Command::Call(CallCommand {
            call: call.to_owned(),
            args,
            reply,
        }));
        async move {
            if sent.is_err() {
                return Err(CallError::NotConnected);
            }
            answer.await.unwrap_or(Err(CallError::NotConnected))
        }
    }

    /// Watches one session from the last `seq` the app has, or 0. Its pushes have no gaps and no repeats, through
    /// every reconnect.
    pub fn watch_session(&self, session: impl Into<String>, after: Seq) -> Watch<SessionPush> {
        let session = session.into();
        self.watch(|items| Subject::Session { session, after, items })
    }

    /// Watches the session rows. After a reconnect the whole list comes again, with `reset`.
    pub fn watch_sessions(&self, filter: WatchSessionsArgs) -> Watch<SessionsChanged> {
        self.watch(|items| Subject::Sessions { filter, items })
    }

    /// Watches the person's organizations and projects.
    pub fn watch_account(&self) -> Watch<AccountChanged> {
        self.watch(|items| Subject::Account { items })
    }

    fn watch<P>(&self, subject: impl FnOnce(mpsc::UnboundedSender<WatchItem<P>>) -> Subject) -> Watch<P> {
        let (sender, items) = mpsc::unbounded();
        let key = self.watches.fetch_add(1, Ordering::Relaxed);
        // With the driver gone, the stream just ends.
        let _ = self.commands.unbounded_send(Command::Watch(WatchCommand {
            key,
            subject: subject(sender),
        }));
        Watch {
            items,
            _alive: Unwatch {
                key,
                commands: self.commands.clone(),
            },
        }
    }

    pub fn status(&self) -> Status {
        self.shared.status()
    }

    /// The state now, then each change.
    pub fn status_changes(&self) -> impl Stream<Item = Status> + use<> {
        self.shared.listen()
    }

    /// The server's last hello: its features and limits. `None` before the first one.
    pub fn hello(&self) -> Option<ServerHello> {
        self.shared.hello()
    }

    /// Connects now instead of after the wait, or again after [`Status::Stopped`]. Call it when the computer wakes,
    /// the network returns or the person signs in. It does nothing while connected.
    pub fn reconnect(&self) {
        let _ = self.commands.unbounded_send(Command::Reconnect);
    }

    /// Closes the connection for every handle. Calls that wait get [`CallError::NotConnected`].
    pub fn close(&self) {
        let _ = self.commands.unbounded_send(Command::Close);
    }
}
