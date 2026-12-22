//! The prompts of a session that wait for the person, as the core protocol lists them (docs/protocol, "Turns and
//! prompts"). They are read from the log: an `Approval` opens one, and an `ApprovalResolved` closes it.
//! What a prompt shows and offers is the protocol crate's: [`nexus_protocol::prompt_events`].

pub use nexus_protocol::prompt_events::session_suggestion;
use nexus_protocol::turns::OpenPrompt;

use crate::event::WbEvent;
use crate::store::Reader;
use crate::{Result, Workbench};

pub(crate) fn read(reader: &Reader, thread_id: &str) -> Result<Vec<OpenPrompt>> {
    let mut open: Vec<OpenPrompt> = Vec::new();
    for stored in reader.events_of_kinds(thread_id, &["approval", "approvalResolved"], 0, i64::MAX)? {
        match &stored.event {
            WbEvent::ApprovalResolved { request_id, .. } => open.retain(|prompt| prompt.request_id != *request_id),
            event => open.extend(OpenPrompt::from_event(event)),
        }
    }
    Ok(open)
}

impl Workbench {
    /// The session's prompts that wait for an answer, oldest first. Each `request_id` is what [`Workbench::approve`]
    /// takes. The caller checks that its client may read the session.
    pub fn open_prompts(&self, thread_id: &str) -> Result<Vec<OpenPrompt>> {
        read(self.reader(), thread_id)
    }
}

#[cfg(test)]
#[path = "open_prompts_tests.rs"]
mod tests;
