//! The core protocol of a server's host, over SSH: its sessions' shared commands go there.
//!
//! The server's older connection stays, and this is a second one beside it. It opens when a window first shows a
//! session's commands, and only to a host that says it takes the protocol ([`CORE_FEATURE`]). While it is not up, the
//! older call answers.

use std::sync::Arc;

use nexus_protocol_client::transport::{Socket, Transport, socket_over};
use nexus_protocol_client::{BoxFuture, Client, Config, Tokens, TokioRuntime};
#[cfg(doc)]
use nexus_remote::machine::CORE_FEATURE;
use nexus_remote::machine::Remote;
use nexus_task::SpawnBoxed as _;

use super::{Machines, Reach};
use crate::code_run::local_shells::LocalShells;

/// The connection to one server's host. It ends when this is dropped.
pub(super) struct SshCore {
    client: Client,
    shells: Arc<LocalShells>,
}

/// The server's host, wherever its older connection last found it.
struct AtServer(Remote);

impl Tokens for AtServer {
    fn token(&self, _: bool) -> BoxFuture<Result<String, String>> {
        let token = self.0.core_token();
        Box::pin(std::future::ready(token))
    }
}

impl Transport for AtServer {
    fn open(&self) -> BoxFuture<Result<Socket, String>> {
        let remote = self.0.clone();
        Box::pin(async move { socket_over(remote.core_stream().await?).await })
    }
}

impl SshCore {
    fn new(remote: &Remote, runtime: &tokio::runtime::Handle) -> SshCore {
        let config = Config::new("desktop", env!("CARGO_PKG_VERSION"), AtServer(remote.clone()));
        let (client, driver) = Client::new(config, AtServer(remote.clone()), TokioRuntime::default());
        runtime.spawn_boxed(driver.run());
        SshCore {
            client,
            shells: Arc::default(),
        }
    }
}

impl Machines {
    /// The connection to the host of server `machine`, up or not, and the commands read over it. None: `machine` is not
    /// a server over SSH, or its host does not take the protocol.
    pub(super) fn commands_over_ssh(&self, machine: &str) -> Option<(Client, Arc<LocalShells>)> {
        self.with_server(machine, |server| {
            let Reach::Ssh(remote) = &server.reach else {
                return None;
            };
            if server.core.is_none() && !remote.takes_core() {
                return None;
            }
            let core = server.core.get_or_insert_with(|| SshCore::new(remote, &self.runtime));
            Some((core.client.clone(), core.shells.clone()))
        })?
    }
}

#[cfg(test)]
#[path = "ssh_core_tests.rs"]
mod tests;
