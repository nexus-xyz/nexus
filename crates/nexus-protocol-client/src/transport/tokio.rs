//! A WebSocket over tokio: TLS through rustls and the system's roots, HTTP/1.1.

use std::sync::{Arc, OnceLock};

use futures::{SinkExt, StreamExt};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_tungstenite::client_async_with_config;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{self, Message};

use super::{Incoming, Socket, Transport};
use crate::marker::BoxFuture;

/// The largest message the client reads. A server can send one event larger than its page limit.
const LARGEST_MESSAGE: usize = 64 << 20;

/// Opens WebSockets to one address. Its driver must run inside a tokio runtime.
#[derive(Debug, Clone)]
pub struct TokioTransport {
    url: String,
}

impl TokioTransport {
    /// `url` is `wss://…`. Plain `ws://` is for this computer only, so a wrong address never sends a token in clear
    /// text.
    pub fn new(url: impl Into<String>) -> Result<Self, String> {
        let url = url.into();
        let request = url.as_str().into_client_request().map_err(|error| error.to_string())?;
        let uri = request.uri();
        let host = uri.host().unwrap_or_default();
        match uri.scheme_str() {
            Some("wss") => Ok(TokioTransport { url }),
            Some("ws") if is_loopback(host) => Ok(TokioTransport { url }),
            _ => Err(format!("{url} is not a secure address (wss is required).")),
        }
    }
}

impl Transport for TokioTransport {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let url = self.url.clone();
        Box::pin(async move { open(&url).await.map_err(|error| error.to_string()) })
    }
}

/// Opens WebSockets on a Unix socket: the engine's on this computer. Its driver must run inside a tokio runtime.
///
/// Give it a path in a folder that only this person can open: the token goes to whoever listens there.
#[cfg(unix)]
#[derive(Debug, Clone)]
pub struct UnixTransport {
    path: std::path::PathBuf,
}

#[cfg(unix)]
impl UnixTransport {
    pub fn new(path: impl Into<std::path::PathBuf>) -> Self {
        UnixTransport { path: path.into() }
    }
}

#[cfg(unix)]
impl Transport for UnixTransport {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let path = self.path.clone();
        Box::pin(async move {
            let stream = tokio::net::UnixStream::connect(&path)
                .await
                .map_err(|error| format!("{}: {error}", path.display()))?;
            over(stream).await
        })
    }
}

/// A WebSocket to the engine at the other end of `stream`, such as an SSH command's input and output.
pub async fn over(stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static) -> Result<Socket, String> {
    // The handshake wants a host. The engine does not read it.
    let request = "ws://localhost/".into_client_request();
    let request = request.map_err(|error| error.to_string())?;
    shake_hands(request, Box::new(stream)).await
}

fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

trait Duplex: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Duplex for T {}

async fn open(url: &str) -> Result<Socket, Box<dyn std::error::Error + Send + Sync>> {
    let request = url.into_client_request()?;
    let uri = request.uri().clone();
    let secure = uri.scheme_str() == Some("wss");
    let host = uri.host().ok_or("the address has no host")?;
    let host = host.trim_start_matches('[').trim_end_matches(']').to_owned();
    let tcp = TcpStream::connect((host.as_str(), uri.port_u16().unwrap_or(if secure { 443 } else { 80 }))).await?;
    // A small call goes out at once.
    let _ = tcp.set_nodelay(true);
    let stream: Box<dyn Duplex> = if secure {
        let name = rustls::pki_types::ServerName::try_from(host)?;
        Box::new(tokio_rustls::TlsConnector::from(tls()?).connect(name, tcp).await?)
    } else {
        Box::new(tcp)
    };
    Ok(shake_hands(request, stream).await?)
}

async fn shake_hands(request: Request, stream: Box<dyn Duplex>) -> Result<Socket, String> {
    let config = WebSocketConfig::default()
        .max_message_size(Some(LARGEST_MESSAGE))
        .max_frame_size(Some(LARGEST_MESSAGE));
    let (socket, _) = client_async_with_config(request, stream, Some(config))
        .await
        .map_err(|error| error.to_string())?;
    let (sink, stream) = socket.split();
    let outgoing = sink
        .with(|text: String| std::future::ready(Ok::<_, tungstenite::Error>(Message::text(text))))
        .sink_map_err(|error| error.to_string());
    Ok(Socket::new(outgoing, stream.map(read)))
}

fn read(message: Result<Message, tungstenite::Error>) -> Incoming {
    match message {
        Ok(Message::Text(text)) => Incoming::Text(text.as_str().to_owned()),
        Ok(Message::Close(frame)) => Incoming::Closed(frame.map(|frame| frame.code.into())),
        // tungstenite answers a ping itself.
        Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_) | Message::Frame(_)) => Incoming::Activity,
        Err(_) => Incoming::Closed(None),
    }
}

fn tls() -> Result<Arc<rustls::ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            use rustls_platform_verifier::BuilderVerifierExt as _;
            let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
            let mut config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|error| error.to_string())?
                .with_platform_verifier()
                .map_err(|error| error.to_string())?
                .with_no_client_auth();
            // WebSocket starts from HTTP/1.1.
            config.alpn_protocols = vec![b"http/1.1".to_vec()];
            Ok(Arc::new(config))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn frames_go_both_ways_over_a_unix_socket() {
        let path = std::env::temp_dir().join(format!("nexus-core-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let transport = UnixTransport::new(&path);
        assert!(transport.open().await.is_err(), "nothing listens yet");
        let listener = tokio::net::UnixListener::bind(&path).expect("a socket");
        let engine = async {
            let (stream, _) = listener.accept().await.expect("a connection");
            let mut socket = tokio_tungstenite::accept_async(stream).await.expect("a handshake");
            let heard = socket.next().await.expect("a frame").expect("a frame");
            socket.send(heard).await.expect("the frame goes back");
            socket.close(None).await.expect("a close");
        };
        let app = async {
            let mut socket = transport.open().await.expect("a socket");
            let mut outbox = std::collections::VecDeque::from(["hello".to_owned()]);
            let heard = std::future::poll_fn(|cx| socket.poll(cx, &mut outbox)).await;
            assert_eq!(heard, Some(Incoming::Text("hello".into())));
            let end = std::future::poll_fn(|cx| socket.poll(cx, &mut outbox)).await;
            assert!(matches!(end, Some(Incoming::Closed(_))), "{end:?}");
        };
        futures::join!(engine, app);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_token_never_leaves_in_clear_text() {
        for secure in [
            "wss://gw.example/v1/core",
            "ws://127.0.0.1:9/v1/core",
            "ws://localhost:9",
            "ws://[::1]:9",
        ] {
            assert!(TokioTransport::new(secure).is_ok(), "{secure}");
        }
        for clear in [
            "ws://gw.example/v1/core",
            "ws://127.0.0.1.example/",
            "ws://localhost@gw.example/",
            "https://gw.example",
        ] {
            assert!(TokioTransport::new(clear).is_err(), "{clear}");
        }
    }
}
