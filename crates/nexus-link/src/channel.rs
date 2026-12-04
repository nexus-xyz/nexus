//! One link over one WebSocket: the handshake, the `auth` exchange, then messages both ways until either side closes.
//! Each binary frame is one Noise message; a text frame ends the link. Either side pings after 15 s without hearing
//! anything, and 45 s of silence ends the link. It also ends after 24 hours or 2^32 messages each way, so the phone dials
//! again under new keys.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::{Sink, SinkExt, Stream, StreamExt};
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::Message as Frame;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use crate::auth::{self, Binding, Side};
use crate::frame::{self, Joiner};
use crate::message::{Auth, Message};
use crate::noise::{Handshake, Role, Transport};

/// How long a peer has from the WebSocket's open until both identities are verified.
pub const AUTH_DEADLINE: Duration = Duration::from_secs(10);
/// A link that heard nothing this long pings.
pub const IDLE: Duration = Duration::from_secs(15);
/// A link that heard nothing this long is dead.
pub const SILENCE: Duration = Duration::from_secs(45);
/// A link lasts at most this long under one pair of keys.
pub const MAX_LIFE: Duration = Duration::from_secs(24 * 60 * 60);
/// Messages each way under one pair of keys.
pub const MAX_MESSAGES: u64 = 1 << 32;
/// The largest message a peer may send before both identities verified: an `auth` is a few hundred bytes. A peer that
/// has not signed in cannot make this computer hold more than this per connection.
pub const AUTH_MAX: usize = 64 * 1024;

/// A WebSocket, whatever its transport: Gateway's relay leg or a direct connection.
pub trait Socket:
    Stream<Item = Result<Frame, WsError>> + Sink<Frame, Error = WsError> + Unpin + Send + 'static
{
}
impl<T> Socket for T where
    T: Stream<Item = Result<Frame, WsError>> + Sink<Frame, Error = WsError> + Unpin + Send + 'static
{
}

/// Signs with this device's Ed25519 key.
pub type Signer = Arc<dyn Fn(&[u8]) -> [u8; 64] + Send + Sync>;

/// Decides whether a phone device may link: its Ed25519 signing key when it is a verified holder this computer lets
/// control it, else None. The computer refreshes its directory once for a device it does not know.
pub trait Verifier: Send + Sync {
    fn phone<'a>(&'a self, device: &'a str) -> BoxFuture<'a, Option<[u8; 32]>>;
}

/// What the computer side needs to answer a phone.
#[derive(Clone)]
pub struct Responder {
    pub binding: Binding,
    /// This computer's runner device id.
    pub device: String,
    pub sign: Signer,
}

/// Why a link did not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The socket closed or failed.
    Closed,
    /// The handshake was malformed or did not open.
    Handshake,
    /// An identity did not verify, or something but `auth` came first.
    Auth,
    /// Both identities were not verified in time.
    Timeout,
}

/// An open link: the verified peer device, the messages it sends, and a way to send it messages. Dropping
/// [`Opened::outbox`] closes the link; [`Opened::inbox`] ends when the link does.
pub struct Opened {
    pub device: String,
    pub inbox: mpsc::Receiver<Message>,
    pub outbox: mpsc::Sender<Message>,
}

async fn next_binary<S: Socket>(socket: &mut S) -> Result<Vec<u8>, Failure> {
    loop {
        match socket.next().await {
            Some(Ok(Frame::Binary(bytes))) => return Ok(bytes.to_vec()),
            Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => continue,
            Some(Ok(Frame::Text(_))) => return Err(Failure::Handshake),
            _ => return Err(Failure::Closed),
        }
    }
}

async fn close<S: Socket>(socket: &mut S, code: CloseCode, reason: &str) {
    let _ = socket
        .send(Frame::Close(Some(CloseFrame {
            code,
            reason: reason.to_string().into(),
        })))
        .await;
}

fn seal(transport: &mut Transport, message: &Message) -> Option<Vec<Vec<u8>>> {
    let json = serde_json::to_vec(message).ok()?;
    frame::split(&json)
        .ok()?
        .iter()
        .map(|plain| transport.encrypt(plain).ok())
        .collect()
}

async fn send_message<S: Socket>(socket: &mut S, transport: &mut Transport, message: &Message) -> bool {
    let Some(frames) = seal(transport, message) else {
        return false;
    };
    for bytes in frames {
        if socket.send(Frame::Binary(bytes.into())).await.is_err() {
            return false;
        }
    }
    true
}

/// Reads one whole message during the handshake's identity step.
async fn read_message<S: Socket>(
    socket: &mut S,
    transport: &mut Transport,
    joiner: &mut Joiner,
) -> Result<Message, Failure> {
    loop {
        let bytes = next_binary(socket).await?;
        let plain = transport.decrypt(&bytes).map_err(|_| Failure::Handshake)?;
        if let Some(json) = joiner.push(&plain).map_err(|_| Failure::Handshake)? {
            return Message::read(&json).map_err(|_| Failure::Auth);
        }
    }
}

/// Answers a phone on `socket`: the computer's side of the handshake and the identity step. On success the link runs
/// in its own task.
pub async fn accept<S: Socket>(
    mut socket: S,
    responder: &Responder,
    verifier: &dyn Verifier,
) -> Result<Opened, Failure> {
    let opened = tokio::time::timeout(AUTH_DEADLINE, async {
        let mut handshake = Handshake::new(Role::Responder, &responder.binding.prologue()).limit(MAX_MESSAGES);
        let first = next_binary(&mut socket).await?;
        handshake.read_message(&first).map_err(|_| Failure::Handshake)?;
        let second = handshake.write_message(&[]).map_err(|_| Failure::Handshake)?;
        socket
            .send(Frame::Binary(second.into()))
            .await
            .map_err(|_| Failure::Closed)?;
        let mut transport = handshake.split().map_err(|_| Failure::Handshake)?;
        let hash = transport.hash();
        let mine = Message::Auth(Auth {
            device: responder.device.clone(),
            computer: Some(responder.binding.computer_id.clone()),
            sig: auth::b64(&(responder.sign)(&auth::auth_message(Side::Computer, &hash))),
        });
        if !send_message(&mut socket, &mut transport, &mine).await {
            return Err(Failure::Closed);
        }
        let mut joiner = Joiner::with_limit(AUTH_MAX);
        let verified = match read_message(&mut socket, &mut transport, &mut joiner).await {
            Ok(Message::Auth(theirs)) if theirs.computer.is_none() => match verifier.phone(&theirs.device).await {
                Some(key) if auth::verify(&key, &auth::auth_message(Side::Phone, &hash), &theirs.sig) => {
                    Ok(theirs.device)
                }
                _ => Err(Failure::Auth),
            },
            Ok(_) => Err(Failure::Auth),
            Err(failure) => Err(failure),
        };
        match verified {
            Ok(device) => Ok((device, transport)),
            Err(failure) => {
                if failure == Failure::Auth {
                    let _ = send_message(&mut socket, &mut transport, &Message::error(None, "auth_failed", None)).await;
                }
                Err(failure)
            }
        }
    })
    .await;
    let (device, transport) = match opened {
        Ok(Ok(opened)) => opened,
        Ok(Err(failure)) => {
            close(&mut socket, CloseCode::Policy, "auth_failed").await;
            return Err(failure);
        }
        Err(_) => {
            close(&mut socket, CloseCode::Policy, "auth_failed").await;
            return Err(Failure::Timeout);
        }
    };
    Ok(run(socket, transport, device))
}

/// The phone's side, for tests and a future controller: dials nothing, takes an open socket. `expect` is the
/// computer's runner device and its signing key.
pub async fn connect<S: Socket>(
    mut socket: S,
    binding: &Binding,
    device: &str,
    sign: &Signer,
    expect: (&str, [u8; 32]),
) -> Result<Opened, Failure> {
    let opened = tokio::time::timeout(AUTH_DEADLINE, async {
        let mut handshake = Handshake::new(Role::Initiator, &binding.prologue()).limit(MAX_MESSAGES);
        let first = handshake.write_message(&[]).map_err(|_| Failure::Handshake)?;
        socket
            .send(Frame::Binary(first.into()))
            .await
            .map_err(|_| Failure::Closed)?;
        let second = next_binary(&mut socket).await?;
        handshake.read_message(&second).map_err(|_| Failure::Handshake)?;
        let mut transport = handshake.split().map_err(|_| Failure::Handshake)?;
        let hash = transport.hash();
        let mine = Message::Auth(Auth {
            device: device.to_string(),
            computer: None,
            sig: auth::b64(&sign(&auth::auth_message(Side::Phone, &hash))),
        });
        if !send_message(&mut socket, &mut transport, &mine).await {
            return Err(Failure::Closed);
        }
        let mut joiner = Joiner::with_limit(AUTH_MAX);
        match read_message(&mut socket, &mut transport, &mut joiner).await? {
            Message::Auth(theirs)
                if theirs.device == expect.0
                    && theirs.computer.as_deref() == Some(binding.computer_id.as_str())
                    && auth::verify(&expect.1, &auth::auth_message(Side::Computer, &hash), &theirs.sig) =>
            {
                Ok((theirs.device, transport))
            }
            _ => Err(Failure::Auth),
        }
    })
    .await;
    match opened {
        Ok(Ok((device, transport))) => Ok(run(socket, transport, device)),
        Ok(Err(failure)) => {
            close(&mut socket, CloseCode::Policy, "auth_failed").await;
            Err(failure)
        }
        Err(_) => Err(Failure::Timeout),
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|at| at.as_millis() as i64)
        .unwrap_or(0)
}

/// Runs the verified link in its own task. Only now may a message be as large as [`frame::MAX_OBJECT`].
fn run<S: Socket>(socket: S, transport: Transport, device: String) -> Opened {
    let (inbound, inbox) = mpsc::channel(64);
    let (outbox, outbound) = mpsc::channel(64);
    tokio::spawn(pump(socket, transport, Joiner::default(), inbound, outbound));
    Opened { device, inbox, outbox }
}

async fn pump<S: Socket>(
    mut socket: S,
    mut transport: Transport,
    mut joiner: Joiner,
    inbound: mpsc::Sender<Message>,
    mut outbound: mpsc::Receiver<Message>,
) {
    let born = Instant::now();
    let mut heard = Instant::now();
    let mut pinged = false;
    let ticker = tokio::time::sleep(Duration::from_secs(1));
    tokio::pin!(ticker);
    loop {
        tokio::select! {
            frame = socket.next() => {
                let bytes = match frame {
                    Some(Ok(Frame::Binary(bytes))) => bytes,
                    Some(Ok(Frame::Ping(_) | Frame::Pong(_))) => { heard = Instant::now(); continue; }
                    // Text frames are never used on the link; anything else ends it.
                    _ => break,
                };
                heard = Instant::now();
                pinged = false;
                let Ok(plain) = transport.decrypt(&bytes) else { break };
                let json = match joiner.push(&plain) {
                    Ok(Some(json)) => json,
                    Ok(None) => continue,
                    Err(_) => break,
                };
                match Message::read(&json) {
                    Ok(Message::Ping { t }) => {
                        if !send_message(&mut socket, &mut transport, &Message::Pong { t }).await { break; }
                    }
                    Ok(Message::Pong { .. } | Message::Unknown | Message::Auth(_)) => {}
                    Ok(message) => {
                        if inbound.send(message).await.is_err() { break; }
                    }
                    // A known type whose fields do not fit: say so, and go on.
                    Err(_) => {
                        let error = Message::error(None, "invalid_message", Some("The message could not be read."));
                        if !send_message(&mut socket, &mut transport, &error).await { break; }
                    }
                }
            }
            message = outbound.recv() => {
                let Some(message) = message else {
                    close(&mut socket, CloseCode::Normal, "").await;
                    break;
                };
                if !send_message(&mut socket, &mut transport, &message).await { break; }
            }
            () = &mut ticker => {
                ticker.as_mut().reset(Instant::now() + Duration::from_secs(1));
                let (sent, received) = transport.counts();
                if born.elapsed() >= MAX_LIFE || sent >= MAX_MESSAGES - 2 || received >= MAX_MESSAGES - 2 {
                    close(&mut socket, CloseCode::Normal, "rekey").await;
                    break;
                }
                if heard.elapsed() >= SILENCE {
                    break;
                }
                if heard.elapsed() >= IDLE && !pinged {
                    pinged = true;
                    if !send_message(&mut socket, &mut transport, &Message::Ping { t: now_ms() }).await { break; }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "channel_tests.rs"]
mod tests;
