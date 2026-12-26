//! `ownSessionWorktrees`, for `commands.rs`: `nexus_workbench::workspace` does the work.
//!
//! After it a delete takes folders that another app made. So only the app's own service has it, and only for a client on
//! this computer. Gateway relays no call to it.

use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_workbench::workspace::own_session_worktrees;

use super::calls::{Answer, Client, args, ok};
use super::workspace::refused;
use crate::server::{Peer, Server};

pub(super) const COMMANDS: &[&str] = &[ops::OwnSessionWorktrees::INFO.name];

pub(super) fn offered(server: &Server, peer: Peer) -> bool {
    server.local.is_some() && peer == Peer::Local
}

impl Client {
    pub(super) async fn own_worktrees(&self, call: Call) -> Answer {
        if !offered(&self.server, self.peer) {
            let message = format!("This Nexus host does not offer {} here.", call.call);
            return Err(ErrorObject::new("unknown_call", message));
        }
        let args = args::<ops::OwnSessionWorktrees>(call.args)?;
        let answer = own_session_worktrees(self.workbench(), args).await;
        ok::<ops::OwnSessionWorktrees>(&answer.map_err(refused)?)
    }
}
