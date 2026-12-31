//! One DevTools Protocol connection to the machine's headless Chromium, with each call matched to its answer by id and
//! every other message passed on as an event. It runs over a pair of pipes that only the host and its browser hold
//! ([`Devtools::over_pipes`]). Tests also reach a fake browser over a WebSocket. Page sessions are flat
//! (`Target.attachToTarget` with `flatten`): a call names its page by `sessionId` on the same connection.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(test)]
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
use tokio::sync::{broadcast, mpsc, oneshot};
#[cfg(test)]
use tokio_tungstenite::tungstenite::Message;

/// How long a call waits for the browser's answer.
pub(crate) const CALL_WAIT: Duration = Duration::from_secs(10);

/// The calls that wait for an answer, by id. None once the browser closed, so a later call fails at once instead of
/// waiting for an answer that cannot come.
type Waiting = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>>;

pub(crate) struct Devtools {
    next: AtomicU64,
    waiting: Waiting,
    out: mpsc::UnboundedSender<String>,
    events: broadcast::Sender<Value>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

/// Where the browser's messages go: the call that waits for one, or the events.
#[derive(Clone)]
struct Incoming {
    waiting: Waiting,
    events: broadcast::Sender<Value>,
}

impl Incoming {
    fn take(&self, message: &[u8]) {
        let Ok(value) = serde_json::from_slice::<Value>(message) else {
            return;
        };
        match value["id"].as_u64() {
            Some(id) => {
                let waiter = lock(&self.waiting).as_mut().and_then(|calls| calls.remove(&id));
                if let Some(waiter) = waiter {
                    let _ = waiter.send(answer(&value));
                }
            }
            None => {
                let _ = self.events.send(value);
            }
        }
    }

    /// The browser closed: every call still waiting hears it, and so does every later one.
    fn end(&self) {
        *lock(&self.waiting) = None;
    }
}

/// The loopback `host:port` of a DevTools WebSocket address. Nothing else is reached.
#[cfg(test)]
pub(crate) fn loopback(url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(url).map_err(|_| "The browser's DevTools address is not valid.".to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    if parsed.scheme() != "ws" || !matches!(host, "127.0.0.1" | "localhost" | "[::1]") {
        return Err("The browser's DevTools address is not on this machine.".into());
    }
    let port = parsed.port().ok_or("The browser's DevTools address has no port.")?;
    Ok(format!("{host}:{port}"))
}

impl Devtools {
    /// Talks to a browser started with `--remote-debugging-pipe`: it reads calls from `to` and writes to `from`, each
    /// message ended by a zero byte.
    pub(crate) fn over_pipes(
        mut to: impl tokio::io::AsyncWrite + Unpin + Send + 'static,
        from: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    ) -> Devtools {
        Devtools::over(
            |mut outgoing| async move {
                while let Some(text) = outgoing.recv().await {
                    let mut message = text.into_bytes();
                    message.push(0);
                    // A file on Windows writes in the background until it is flushed.
                    if to.write_all(&message).await.is_err() || to.flush().await.is_err() {
                        break;
                    }
                }
            },
            |incoming| async move {
                let mut from = tokio::io::BufReader::new(from);
                let mut message = Vec::new();
                while let Ok(1..) = from.read_until(0, &mut message).await {
                    incoming.take(message.strip_suffix(&[0]).unwrap_or(&message));
                    message.clear();
                }
                incoming.end();
            },
        )
    }

    /// Connects to the browser at `url` (`ws://127.0.0.1:<port>/devtools/browser/<id>`).
    #[cfg(test)]
    pub(crate) async fn connect(url: &str) -> Result<Devtools, String> {
        let address = loopback(url)?;
        let stream = tokio::net::TcpStream::connect(&address)
            .await
            .map_err(|error| format!("The browser did not accept a connection: {error}"))?;
        let (socket, _) = tokio_tungstenite::client_async(url, stream)
            .await
            .map_err(|error| format!("The browser refused the DevTools connection: {error}"))?;
        let (mut sink, mut source) = socket.split();
        Ok(Devtools::over(
            |mut outgoing| async move {
                while let Some(text) = outgoing.recv().await {
                    if sink.send(Message::text(text)).await.is_err() {
                        break;
                    }
                }
            },
            |incoming| async move {
                while let Some(Ok(message)) = source.next().await {
                    if let Ok(text) = message.to_text() {
                        incoming.take(text.as_bytes());
                    }
                }
                incoming.end();
            },
        ))
    }

    fn over<W, R>(
        write: impl FnOnce(mpsc::UnboundedReceiver<String>) -> W,
        read: impl FnOnce(Incoming) -> R,
    ) -> Devtools
    where
        W: Future<Output = ()> + Send + 'static,
        R: Future<Output = ()> + Send + 'static,
    {
        let (out, outgoing) = mpsc::unbounded_channel::<String>();
        let (events, _) = broadcast::channel(256);
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let incoming = Incoming {
            waiting: waiting.clone(),
            events: events.clone(),
        };
        Devtools {
            next: AtomicU64::new(1),
            waiting,
            out,
            events,
            tasks: vec![nexus_task::spawn(write(outgoing)), nexus_task::spawn(read(incoming))],
        }
    }

    /// Calls `method` with `params`, on the page `session` or on the browser, and waits for its result.
    pub(crate) async fn call(&self, session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        self.call_within(CALL_WAIT, session, method, params).await
    }

    /// [`Devtools::call`], waiting for `wait`.
    pub(crate) async fn call_within(
        &self,
        wait: Duration,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let mut message = json!({"id": id, "method": method, "params": params});
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let (waiter, answered) = oneshot::channel();
        // The browser may have closed before this call: then no answer comes.
        let waits = lock(&self.waiting)
            .as_mut()
            .map(|calls| calls.insert(id, waiter))
            .is_some();
        if !waits || self.out.send(message.to_string()).is_err() {
            self.forget(id);
            return Err(CLOSED.into());
        }
        match tokio::time::timeout(wait, answered).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err(CLOSED.into()),
            Err(_) => {
                self.forget(id);
                Err("The browser did not answer.".into())
            }
        }
    }

    /// Stops waiting for the answer to call `id`.
    fn forget(&self, id: u64) {
        if let Some(calls) = lock(&self.waiting).as_mut() {
            calls.remove(&id);
        }
    }

    /// The browser's events from now on.
    pub(crate) fn events(&self) -> broadcast::Receiver<Value> {
        self.events.subscribe()
    }

    /// Whether the connection still runs.
    pub(crate) fn open(&self) -> bool {
        !self.out.is_closed() && self.tasks.iter().all(|task| !task.is_finished())
    }
}

impl Drop for Devtools {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

pub(crate) const CLOSED: &str = "The machine's browser closed.";

/// A call's result, or its error's message.
fn answer(value: &Value) -> Result<Value, String> {
    match value.get("error") {
        Some(error) => Err(error["message"]
            .as_str()
            .unwrap_or("The browser refused the call.")
            .to_string()),
        None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
