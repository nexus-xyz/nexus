//! The `mcpServers` operations, for `calls.rs` and `commands.rs`: [`crate::own_mcp`] does the work.
//!
//! Only a client on this computer has them, as `engineSettings`: a server's command runs there as the person.

use std::sync::Arc;

use nexus_protocol::args::Empty;
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops;
use serde_json::{Map, Value};

use super::calls::{Answer, Client, args, ok, read};
use crate::own_mcp::OwnServers;
use crate::server::{Peer, Server};

/// The list a client at `peer` may read and change.
pub(super) fn offered(server: &Server, peer: Peer) -> Option<&Arc<OwnServers>> {
    server.local.as_ref().filter(|_| peer == Peer::Local)?.own_servers()
}

/// Takes the secret values out of a call's arguments, before the digest of them is kept. So a call that comes again
/// with its key and another value answers as the first one did.
pub(super) fn without_values(args: &mut Map<String, Value>) {
    let secrets = args
        .get_mut("change")
        .and_then(|change| change.pointer_mut("/server/secrets"))
        .and_then(Value::as_array_mut);
    for secret in secrets.into_iter().flatten().filter_map(Value::as_object_mut) {
        secret.remove("value");
    }
}

impl Client {
    pub(super) fn servers_here(&self, call: &str) -> Answer<Arc<OwnServers>> {
        offered(&self.server, self.peer).cloned().ok_or_else(|| {
            let message = format!("This Nexus host does not offer {call} here.");
            ErrorObject::new("unknown_call", message)
        })
    }

    pub(super) async fn mcp_servers(&self, call: Call) -> Answer {
        let own = self.servers_here(&call.call)?;
        let Empty {} = args::<ops::ListMcpServers>(call.args)?;
        // Off the async threads: the credential store can be slow, and the file's lock can be another process's.
        ok::<ops::ListMcpServers>(&read(self.workbench(), move |_| own.list()).await?)
    }

    pub(super) async fn start_fresh_store(&self, call: Call) -> Answer {
        let own = self.servers_here(&call.call)?;
        let Empty {} = args::<ops::StartFreshStore>(call.args)?;
        ok::<ops::StartFreshStore>(&read(self.workbench(), move |_| own.start_fresh().map(|()| Empty {})).await?)
    }

    pub(super) async fn change_mcp_server(&self, call: Call) -> Answer {
        let own = self.servers_here(&call.call)?;
        let change = args::<ops::ChangeMcpServer>(call.args)?.change;
        ok::<ops::ChangeMcpServer>(&read(self.workbench(), move |_| own.change(change)).await?)
    }
}
