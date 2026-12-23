//! The Commands pane of a session on another machine, over the core protocol: a server's own engine
//! (`core_servers.rs`), or Gateway for a cloud session.

use std::sync::Arc;

use nexus_protocol::hello::Feature;
use nexus_protocol_client::Client;
use serde_json::Value;

use super::Machines;
use crate::code_run::local_shells::LocalShells;

/// Who takes a call on a session's commands, and the session's id there.
pub(super) type There = (Client, String, Arc<LocalShells>);

/// Whether Gateway does `op` on every cloud machine. It refuses the other ones on the machines of today, which do them
/// when the relay asks.
fn on_every_machine(op: &str, args: &Value) -> bool {
    match op {
        "list" | "read" | "submissions" | "stage_shell" | "input" | "resize" | "delete" | "decline" | "stop"
        | "take" | "return" | "private" | "rename" => true,
        "execute" => args["private"].as_bool() != Some(true),
        "request_user" => args["review_of"].is_null(),
        _ => false,
    }
}

impl Machines {
    /// Who does `op` on a command of session `thread`. None: the relay has to ask the machine. So it does for a cloud
    /// machine that is not `connected`: an act of the person wakes it, and Gateway wakes no machine for a command.
    pub(super) fn commands_of(
        &self,
        machine: &str,
        thread: &str,
        op: &str,
        args: &Value,
        connected: bool,
    ) -> Option<There> {
        if let Some((client, shells)) = self.commands_there(machine) {
            return Some((client, thread.to_owned(), shells));
        }
        if !connected || !on_every_machine(op, args) {
            return None;
        }
        let (client, session) = self.on_server(machine, thread)?;
        // A Gateway without the list has no part of the pane: one place answers for all of it.
        if !client.hello()?.features.contains(&Feature::CommandHistory) {
            return None;
        }
        let shells = self.with_server(machine, |server| server.shells.clone())?;
        Some((client, session, shells))
    }
}

#[cfg(test)]
#[path = "core_commands_tests.rs"]
mod tests;
