//! The app's one connection to its Gateway over the core protocol (`docs/protocol`), for the sign-in in use.
//!
//! Desktop reaches people before every Gateway has the protocol, so nothing may need it: a caller that gets no
//! [`CoreLink::client`], or one that is not up, goes on over the REST API. The first call after a sign-in opens the
//! connection, and [`CoreLink::end`] closes it when that sign-in ends.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use nexus_client::Client as Rest;
use nexus_protocol_client::{BoxFuture, Client, Config, Status, Tokens};
use nexus_task::SpawnBoxed as _;

/// How long until the app asks a Gateway without the protocol again: it can be updated while the app runs.
const ASK_AGAIN: Duration = Duration::from_secs(60 * 60);
/// How long a plain question to the socket's address may take.
const PROBE: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(crate) struct CoreLink(Mutex<State>);

/// Tells one connection from the next.
static OPENED: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
enum State {
    /// Nothing asked for it since the sign-in.
    #[default]
    Unasked,
    On {
        client: Client,
        opened: u64,
    },
    /// This Gateway had no core protocol then.
    Absent(Instant),
}

/// The sign-in's token. It stays the same for as long as the connection: another sign-in gets another one.
struct SignIn(Rest);

impl Tokens for SignIn {
    fn token(&self, _: bool) -> BoxFuture<Result<String, String>> {
        let token = self
            .0
            .options()
            .api_key
            .clone()
            .ok_or_else(|| "Not signed in.".to_owned());
        Box::pin(std::future::ready(token))
    }
}

impl CoreLink {
    /// The connection. The first call opens it with `rest`'s sign-in, so it may not be up yet. None: nobody is signed
    /// in, or this Gateway has no core protocol.
    pub(crate) fn client(
        self: &Arc<Self>,
        rest: impl FnOnce() -> Rest,
        runtime: &tokio::runtime::Handle,
    ) -> Option<Client> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match &*state {
            State::On { client, .. } => return Some(client.clone()),
            State::Absent(since) if since.elapsed() < ASK_AGAIN => return None,
            State::Unasked | State::Absent(_) => {}
        }
        let rest = rest();
        if !rest.signed_in() {
            return None;
        }
        let address = address(rest.base());
        match nexus_desktop_protocol::connect(config(&rest), &address, runtime) {
            Ok(client) => {
                let opened = OPENED.fetch_add(1, Ordering::Relaxed);
                drop(runtime.spawn_boxed(look_for_protocol(Arc::downgrade(self), opened, client.clone(), rest)));
                *state = State::On {
                    client: client.clone(),
                    opened,
                };
                Some(client)
            }
            // Plain http to another computer: the token must not go there over a socket.
            Err(error) => {
                log::info!("No core protocol: {error}");
                *state = State::Absent(Instant::now());
                None
            }
        }
    }

    /// Closes the connection: its sign-in ended.
    pub(crate) fn end(&self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let State::On { client, .. } = std::mem::take(&mut *state) {
            client.close();
        }
    }

    /// This Gateway has no core protocol. A newer connection keeps going.
    fn absent(&self, gone: u64) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let State::On { client, opened } = &*state
            && *opened == gone
        {
            client.close();
            *state = State::Absent(Instant::now());
        }
    }
}

impl Drop for CoreLink {
    fn drop(&mut self) {
        self.end();
    }
}

/// Who says hello: this app at its own version, with `rest`'s sign-in. A server can turn away a version with a fault.
fn config(rest: &Rest) -> Config {
    Config::new(
        "desktop",
        nexus_desktop_services::channel::VERSION,
        SignIn(rest.clone()),
    )
}

/// `http` to `ws`, and `https` to `wss`.
fn address(base: &str) -> String {
    format!("{}/v1/core", base.trim_end_matches('/').replacen("http", "ws", 1))
}

/// Until the first connection: when a try fails, finds out whether this Gateway has the core protocol at all.
async fn look_for_protocol(link: Weak<CoreLink>, opened: u64, client: Client, rest: Rest) {
    let mut changes = Box::pin(client.status_changes());
    // Not the client itself: a handle kept here would keep the connection.
    drop(client);
    while let Some(status) = changes.next().await {
        let absent = match status {
            Status::Up | Status::Closed => return,
            // Refused for good, such as a version of the protocol that is over. An update brings the next one.
            Status::Stopped { .. } => true,
            Status::Waiting { .. } => lacks_protocol(&rest).await,
            Status::Connecting => false,
        };
        if absent {
            if let Some(link) = link.upgrade() {
                link.absent(opened);
            }
            return;
        }
    }
}

/// A plain GET of the socket's address. Not one of the client's calls: their observer reads some refusals as "this
/// version of the app is too old".
async fn lacks_protocol(rest: &Rest) -> bool {
    let url = format!("{}/v1/core", rest.base().trim_end_matches('/'));
    let Ok(answer) = rest.http().get(url).timeout(PROBE).send().await else {
        return false;
    };
    let status = answer.status().as_u16();
    let body = answer.bytes().await.unwrap_or_default();
    nexus_desktop_protocol::is_unsupported(status, &body)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::runtime::{Builder, Handle, Runtime};

    use nexus_protocol_client::TokioRuntime;
    use nexus_protocol_client::transport::pair;

    use super::*;
    use crate::Gateway;

    const WAIT: Duration = Duration::from_secs(10);

    fn runtime() -> Runtime {
        nexus_client::install_tls();
        let mut builder = Builder::new_multi_thread();
        builder.worker_threads(2).enable_all().build().expect("a runtime")
    }

    async fn listen() -> (TcpListener, Gateway) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let url = format!("http://{}", listener.local_addr().expect("its address"));
        let (gateway, _) = Gateway::test_at(Handle::current(), &url);
        gateway.test_core_on();
        (listener, gateway)
    }

    /// The connection, once it is `status`.
    async fn reaches(client: &Client, status: Status) {
        let mut changes = Box::pin(client.status_changes());
        let wait = async { while changes.next().await.is_some_and(|now| now != status) {} };
        let ended = tokio::time::timeout(WAIT, wait).await;
        assert!(ended.is_ok(), "{status:?} did not come: {:?}", client.status());
    }

    #[test]
    fn one_connection_lasts_as_long_as_its_sign_in() {
        runtime().block_on(async {
            let (listener, gateway) = listen().await;
            drop(nexus_task::spawn(nexus_protocol_fake::serve::serve(listener)));
            assert!(gateway.core().is_none(), "nobody is signed in");
            gateway.test_set_token(Some("one".into()));
            let first = gateway.core().expect("a connection");
            reaches(&first, Status::Up).await;
            gateway.test_set_token(Some("two".into()));
            reaches(&first, Status::Closed).await;
            let second = gateway.core().expect("another connection");
            reaches(&second, Status::Up).await;
            gateway.test_set_token(None);
            assert!(gateway.core().is_none());
            reaches(&second, Status::Closed).await;
        });
    }

    /// Not the version of one of its crates: a server that turns away an old Desktop would turn away every one.
    #[test]
    fn the_hello_says_the_version_of_the_app() {
        runtime().block_on(async {
            let (transport, mut connections) = pair();
            let rest = Rest::new(crate::client_options("http://127.0.0.1:9", Some("one".into())));
            let (_client, driver) = Client::new(config(&rest), transport, TokioRuntime::default());
            drop(nexus_task::spawn(driver.run()));
            let mut side = connections.next().await.expect("a connection");
            let hello = side.receive().await.expect("a hello");
            let hello: serde_json::Value = serde_json::from_str(&hello).expect("JSON");
            let app = serde_json::json!({"name": "desktop", "version": nexus_desktop_services::channel::VERSION});
            assert_eq!(hello["hello"]["client"], app);
        });
    }

    #[test]
    fn a_gateway_without_the_protocol_is_left_alone() {
        runtime().block_on(async {
            let (listener, gateway) = listen().await;
            let addr = listener.local_addr().expect("its address");
            let tries = Arc::new(AtomicUsize::new(0));
            let questions = Arc::new(AtomicUsize::new(0));
            let (socket_tries, plain_questions) = (tries.clone(), questions.clone());
            drop(nexus_task::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let mut stream = BufReader::new(stream);
                    let mut request = String::new();
                    let complete = tokio::time::timeout(WAIT, async {
                        while !request.ends_with("\r\n\r\n") {
                            if !matches!(stream.read_line(&mut request).await, Ok(read) if read > 0) {
                                return false;
                            }
                        }
                        true
                    })
                    .await;
                    if !matches!(complete, Ok(true)) {
                        continue;
                    }
                    let status = if request.starts_with("GET /settled HTTP/1.1\r\n") {
                        "204 No Content"
                    } else {
                        let upgrade = request.lines().any(|line| {
                            line.split_once(':').is_some_and(|(name, value)| {
                                name.eq_ignore_ascii_case("upgrade") && value.trim().eq_ignore_ascii_case("websocket")
                            })
                        });
                        let count = if upgrade { &socket_tries } else { &plain_questions };
                        count.fetch_add(1, Ordering::SeqCst);
                        "404 Not Found"
                    };
                    let answer = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
                    let _ = stream.get_mut().write_all(answer.as_bytes()).await;
                }
            }));
            gateway.test_set_token(Some("one".into()));
            let client = gateway.core().expect("a try");
            reaches(&client, Status::Closed).await;
            // The server handles this marker after connections already waiting in its listener.
            tokio::time::timeout(WAIT, async {
                let mut marker = TcpStream::connect(addr).await.expect("connect to the fixture");
                marker
                    .write_all(b"GET /settled HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                    .await
                    .expect("write the marker");
                let mut response = String::new();
                BufReader::new(marker)
                    .read_line(&mut response)
                    .await
                    .expect("read the marker answer");
                assert_eq!(response, "HTTP/1.1 204 No Content\r\n");
            })
            .await
            .expect("the server finishes earlier connections");
            let before_tries = tries.load(Ordering::SeqCst);
            let before_questions = questions.load(Ordering::SeqCst);
            assert!(before_tries >= 1, "the client tried the socket");
            assert_eq!(before_questions, 1, "one plain question detects the missing protocol");
            tokio::time::sleep(Duration::from_millis(1500)).await;
            assert!(gateway.core().is_none());
            assert_eq!(tries.load(Ordering::SeqCst), before_tries, "no try after close");
            assert_eq!(
                questions.load(Ordering::SeqCst),
                before_questions,
                "no question after close"
            );
        });
    }
}
