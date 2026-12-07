//! Joins a sub-agent's tool event with the shared terminal request it describes.

use super::{MAX_ENTRIES, Registry, Terminals, text};
use crate::event::WbEvent;

/// The registry is scoped to one sign-in. Clear pending parents with its execution receipts.
pub(super) struct PendingParent {
    pub(super) thread: String,
    request_id: String,
    pub(super) parent: String,
}

impl Registry {
    pub(super) fn pending_parent(&self, thread: &str, request_id: &str) -> Option<usize> {
        self.pending_parents
            .iter()
            .position(|pending| pending.thread == thread && pending.request_id == request_id)
    }
}

impl Terminals {
    pub(crate) fn observe_command_parent(&self, scope: &str, identity: &Option<String>, thread: &str, event: &WbEvent) {
        let WbEvent::Tool {
            name,
            input,
            parent: Some(parent),
            ..
        } = event
        else {
            return;
        };
        if name != "mcp__nexus_app__terminal_run" {
            return;
        }
        let Ok(request_id) = text(input, "request_id", 128) else {
            return;
        };
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if registry.scope != scope || &registry.identity != identity {
            return;
        }
        if let Some(entry) = registry
            .entries
            .iter()
            .find(|entry| entry.scope == scope && entry.thread == thread && entry.key == request_id)
        {
            let mut state = entry.state();
            if state.info.parent_agent_id.is_none() {
                state.info.parent_agent_id = Some(parent.clone());
                entry.persist_result(&state, "attributed");
            }
            return;
        }
        if registry.pending_parent(thread, &request_id).is_some() {
            return;
        }
        if registry.pending_parents.len() >= MAX_ENTRIES {
            registry.pending_parents.pop_front();
        }
        registry.pending_parents.push_back(PendingParent {
            thread: thread.into(),
            request_id,
            parent: parent.clone(),
        });
    }
}
