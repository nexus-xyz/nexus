//! What the person typed in an app that runs the workbench itself, for the server that the app is the only client of
//! ([`crate::in_app`]).
//!
//! An agent may set up an MCP server only for a request that the person typed here. A command over the protocol says
//! nothing of where it comes from, and must not: any client could say it. So the app notes the key of its own command,
//! in this program, before it sends it.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nexus_workbench::app_actions::mcp::with_desktop_input;

/// The commands under way that carry what the person typed: the key of each, and the account the person had then.
#[derive(Clone, Default)]
pub(crate) struct TypedInputs(Arc<Mutex<HashMap<String, String>>>);

/// One such command, until this is dropped.
pub struct Typed {
    inputs: TypedInputs,
    key: String,
}

impl TypedInputs {
    fn all(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn note(&self, key: &str, account: String) -> Typed {
        self.all().insert(key.to_owned(), account);
        Typed {
            inputs: self.clone(),
            key: key.to_owned(),
        }
    }

    /// Runs the command with `key`, as typed here when it was. `app`: what else marks the input of the app that sent
    /// it as the person's. It lets an agent propose a custom agent, and nothing about an MCP server.
    pub(crate) async fn run<T>(&self, key: &str, app: Option<String>, command: impl Future<Output = T>) -> T {
        let account = self.all().get(key).cloned().or(app);
        with_desktop_input(account, command).await
    }
}

impl Drop for Typed {
    fn drop(&mut self) {
        self.inputs.all().remove(&self.key);
    }
}
