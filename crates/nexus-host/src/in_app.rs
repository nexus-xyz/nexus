//! The core protocol for an app that runs the workbench itself: the same server as on a host's socket, with no socket.
//!
//! The app's own [`nexus_workbench::Host`] passes on what moves ([`InApp::moved`], [`InApp::emitted`]), as the
//! headless host does. The app is both sides, so no token, no lock and no file is involved.

use std::sync::Arc;

use futures::channel::mpsc;
use futures::{Stream, StreamExt as _, stream};
use nexus_workbench::Emit;
use nexus_workbench::api::Api;
use nexus_workbench::session_feed::Moved;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::{Error, Message};

use crate::server::{HostInfo, Hub, PROTOCOL, Peer, Server};
use crate::typed_input::Typed;

/// What the server tells its one client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Text(String),
    /// Nothing for the app, but the server is there.
    Alive,
    /// The end, with the close code.
    Closed(Option<u16>),
}

/// The workbench's news, for the protocol's watches in this program.
#[derive(Clone, Default)]
pub struct InApp {
    hub: Hub,
}

impl InApp {
    /// What [`nexus_workbench::Host::moved`] hears. With no watch, it is dropped.
    pub fn moved(&self, moved: Moved) {
        self.hub.moved(moved);
    }

    /// What [`nexus_workbench::Host::emit`] hears.
    pub fn emitted(&self, emit: &Emit) {
        match emit {
            Emit::Event(event) => self.moved(Moved::Session(event.thread_id.clone())),
            Emit::Thread(thread) => self.moved(Moved::Session(thread.id.clone())),
            Emit::Projects(_) => self.moved(Moved::Projects),
            _ => {}
        }
    }

    /// The next command with `key` carries what the person typed in this app, signed in to `account`. Keep the answer
    /// until the command has its own ([`crate::typed_input`]).
    pub fn typed(&self, key: &str, account: String) -> Typed {
        self.hub.typed.note(key, account)
    }

    /// Serves one client: `frames` is what it sends, and `say` gives it the answers. Ends when `frames` does.
    /// `token` is the one its hello must carry.
    pub async fn serve(
        &self,
        api: Api,
        token: String,
        frames: impl Stream<Item = String> + Send + 'static,
        say: impl FnMut(Said) + Send + 'static,
    ) {
        let server = Arc::new(Server {
            api,
            hub: self.hub.clone(),
            token,
            info: HostInfo {
                version: crate::VERSION.into(),
                protocol: PROTOCOL,
                machine: crate::machine_name(),
                org: None,
                features: Vec::new(),
            },
            local: None,
            provision: None,
            shells: None,
            runners: None,
            tools_host: None,
            outside: Default::default(),
        });
        let limits = crate::v2::limits(&server);
        // The server lets a client go that stays quiet. A socket answers each ping by itself; so does this.
        let (pong, pongs) = mpsc::unbounded();
        let sink = futures::sink::unfold((say, pong), |(mut say, pong), message| async move {
            match message {
                Message::Text(text) => say(Said::Text(text.as_str().to_owned())),
                Message::Ping(_) => {
                    let _ = pong.unbounded_send(Ok(Message::Pong(Vec::new().into())));
                    say(Said::Alive);
                }
                Message::Close(frame) => say(Said::Closed(frame.map(|frame| frame.code.into()))),
                Message::Pong(_) | Message::Binary(_) | Message::Frame(_) => {}
            }
            Ok::<_, Error>((say, pong))
        });
        let left = stream::once(async { Err(Error::ConnectionClosed) });
        let frames = frames.map(|text| Ok(Message::text(text))).chain(left);
        let source = stream::select(frames, pongs);
        // The app ends this by leaving: nothing else stops it.
        let (_stop, stopped) = watch::channel(false);
        crate::v2::serve(Box::pin(sink), Box::pin(source), server, stopped, Peer::Local, limits).await;
    }
}

#[cfg(test)]
#[path = "in_app_tests.rs"]
mod tests;
