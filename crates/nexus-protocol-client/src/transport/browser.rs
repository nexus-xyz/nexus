//! The browser's own WebSocket. It answers the server's pings itself and does not show them, so a quiet connection
//! gets the client's `ping` call.

use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use futures::channel::{mpsc, oneshot};
use futures::{Sink, StreamExt};
use wasm_bindgen::prelude::*;
use web_sys::{CloseEvent, Event, MessageEvent, WebSocket};

use super::{Incoming, Socket, Transport};
use crate::marker::BoxFuture;

/// Codes the browser makes up when the server sent none: no code, and a dropped connection.
const NO_CODE: [u16; 2] = [1005, 1006];

/// Opens the browser's WebSockets to one address.
#[derive(Debug, Clone)]
pub struct BrowserTransport {
    url: String,
}

impl BrowserTransport {
    pub fn new(url: impl Into<String>) -> Self {
        BrowserTransport { url: url.into() }
    }
}

impl Transport for BrowserTransport {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let url = self.url.clone();
        Box::pin(async move {
            let (open, opened) = oneshot::channel();
            let (sender, mut frames) = mpsc::unbounded();
            let held = Rc::new(Held::new(&url, open, sender)?);
            if opened.await.is_err() {
                return Err("the socket did not open".to_owned());
            }
            let outgoing = Outgoing(Rc::clone(&held));
            // The stream holds the socket too: it lives until both halves are gone.
            let frames = futures::stream::poll_fn(move |cx| {
                let _socket = &held;
                frames.poll_next_unpin(cx)
            });
            Ok(Socket::new(outgoing, frames))
        })
    }
}

/// The socket and its callbacks. Dropping it takes the callbacks off and closes the socket.
struct Held {
    socket: WebSocket,
    _open: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _close: Closure<dyn FnMut(CloseEvent)>,
}

impl Held {
    fn new(url: &str, open: oneshot::Sender<()>, frames: mpsc::UnboundedSender<Incoming>) -> Result<Self, String> {
        let socket = WebSocket::new(url).map_err(|error| format!("{error:?}"))?;
        // Dropped unsent when the socket closes instead of opening, which ends the wait for it.
        let opened = Rc::new(RefCell::new(Some(open)));
        let on_open = {
            let opened = Rc::clone(&opened);
            Closure::<dyn FnMut(Event)>::new(move |_| {
                if let Some(open) = opened.borrow_mut().take() {
                    let _ = open.send(());
                }
            })
        };
        let messages = frames.clone();
        let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
            let incoming = event.data().as_string().map_or(Incoming::Activity, Incoming::Text);
            let _ = messages.unbounded_send(incoming);
        });
        let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |event: CloseEvent| {
            opened.borrow_mut().take();
            let code = Some(event.code()).filter(|code| !NO_CODE.contains(code));
            let _ = frames.unbounded_send(Incoming::Closed(code));
        });
        socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        Ok(Held {
            socket,
            _open: on_open,
            _message: on_message,
            _close: on_close,
        })
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

/// The browser queues what it cannot send yet, so this is always ready.
struct Outgoing(Rc<Held>);

impl Sink<String> for Outgoing {
    type Error = String;

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), String>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(self: Pin<&mut Self>, text: String) -> Result<(), String> {
        self.0.socket.send_with_str(&text).map_err(|error| format!("{error:?}"))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), String>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), String>> {
        let _ = self.0.socket.close_with_code(1000);
        Poll::Ready(Ok(()))
    }
}
