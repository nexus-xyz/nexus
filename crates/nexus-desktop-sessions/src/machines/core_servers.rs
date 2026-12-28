//! The core protocol to a server's own engine: a second stream over SSH to the host that the relay reached.
//!
//! It opens for the first call that needs it and stays while the relay is connected. It never signs in to a server by
//! itself: with the relay down there is no stream, and the relay waits for the person's Retry.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt as _;
use nexus_protocol_client::transport::{Socket, Transport, over};
use nexus_protocol_client::{BoxFuture, Client, Config, Status, Tokens, TokioRuntime};
use nexus_remote::machine::{Opened, Remote};
use nexus_task::SpawnBoxed as _;

use super::{Machines, Reach, Server};
use crate::code_run::local_shells::LocalShells;

/// How long a call waits for the stream. After it, the call goes the older way.
const OPEN_WAIT: Duration = Duration::from_secs(10);
/// How long an answer may take. A new worktree of a large repository takes minutes, and a start that is given up on
/// may still be a session there.
const ANSWER_WAIT: Duration = Duration::from_secs(600);
/// How long a new session may take to show in the server's list.
const LIST_WAIT: Duration = Duration::from_secs(2);

/// One more stream of a server's relay. The hello's token comes with the stream, and the client asks for it first.
#[derive(Clone)]
struct SecondStream {
    remote: Remote,
    opened: Arc<Mutex<Option<Opened>>>,
    /// The SSH command of the stream in use: the stream ends with it.
    keep: Arc<Mutex<Option<tokio::process::Child>>>,
}

fn put<T>(slot: &Mutex<Option<T>>, value: Option<T>) -> Option<T> {
    std::mem::replace(
        &mut *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()),
        value,
    )
}

impl Tokens for SecondStream {
    fn token(&self, _: bool) -> BoxFuture<Result<String, String>> {
        let this = self.clone();
        Box::pin(async move {
            let opened = this.remote.another_stream().await?;
            let token = opened.token.clone();
            put(&this.opened, Some(opened));
            Ok(token)
        })
    }
}

impl Transport for SecondStream {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let this = self.clone();
        Box::pin(async move {
            let opened = put(&this.opened, None).ok_or("No stream to the server.")?;
            put(&this.keep, opened.keep);
            over(opened.stream).await
        })
    }
}

impl Machines {
    /// The connection to `server`'s engine: the one it has when `keeps` says so, else a new one. None: it is a cloud
    /// machine, it is not connected, or its host does not say that it takes the protocol. Such a host refuses each
    /// stream, and each one is a sign-in over SSH.
    fn engine_of(&self, server: &mut Server, keeps: impl Fn(&Client) -> bool) -> Option<Client> {
        let Reach::Ssh(remote) = &server.reach else {
            return None;
        };
        if !remote.takes_core() {
            return None;
        }
        if let Some(client) = server.engine.as_ref().filter(|client| keeps(client)) {
            return Some(client.clone());
        }
        let stream = SecondStream {
            remote: remote.clone(),
            opened: Arc::default(),
            keep: Arc::default(),
        };
        let mut config = Config::new("desktop", env!("CARGO_PKG_VERSION"), stream.clone());
        config.timings.answer = ANSWER_WAIT;
        let (client, driver) = Client::new(config, stream, TokioRuntime::default());
        self.runtime.spawn_boxed(driver.run());
        if let Some(old) = server.engine.replace(client.clone()) {
            old.close();
        }
        Some(client)
    }

    /// The engine of server `machine`, up or not, and the commands read from it. A Commands pane asks many times a
    /// second, so it opens one connection and leaves the next try to that one.
    pub(super) fn commands_there(&self, machine: &str) -> Option<(Client, Arc<LocalShells>)> {
        self.with_server(machine, |server| {
            let client = self.engine_of(server, |_| true)?;
            Some((client, server.shells.clone()))
        })?
    }

    /// The engine of server `machine`, for a call that waits for it. None: it is a cloud machine, it is not connected,
    /// or its host is too old for the protocol.
    pub(crate) async fn server_engine(&self, machine: &str) -> Option<Client> {
        let open = |client: &Client| matches!(client.status(), Status::Up | Status::Connecting);
        let client = self.with_server(machine, |server| self.engine_of(server, open))??;
        let mut changes = Box::pin(client.status_changes());
        let settled = async {
            loop {
                match changes.next().await? {
                    Status::Connecting => {}
                    Status::Up => return Some(()),
                    Status::Waiting { .. } | Status::Stopped { .. } | Status::Closed => return None,
                }
            }
        };
        let up = tokio::time::timeout(OPEN_WAIT, settled).await.ok().flatten();
        if up.is_none() {
            log::info!(
                "this server's engine does not take the core protocol now: {:?}",
                client.status()
            );
        }
        up.map(|()| client)
    }

    /// Waits until server `machine` lists session `thread`, which its engine just started: its row comes over the
    /// relay, and a window opens only a session that is listed.
    pub(crate) async fn listed(&self, machine: &str, thread: &str) {
        let shown = async {
            while self.thread(machine, thread).is_none() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let _ = tokio::time::timeout(LIST_WAIT, shown).await;
    }
}

#[cfg(test)]
#[path = "core_servers_tests.rs"]
mod tests;
