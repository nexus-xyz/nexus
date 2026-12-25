//! The prompts of a session that wait for the person, as the core protocol lists them (docs/protocol, "Turns and
//! prompts"). They are read from the log: an `Approval` opens one, and an `ApprovalResolved` closes it.
//! What a prompt shows and offers is the protocol crate's: [`nexus_protocol::prompt_events`].

pub use nexus_protocol::prompt_events::session_suggestion;
use nexus_protocol::turns::OpenPrompt;

use crate::event::WbEvent;
use crate::session_log::{Kept, Log};
use crate::store::Reader;
use crate::{Result, Workbench};

/// The prompt that `event` opens. A session with a parent keeps an agent's rule for itself only
/// (`rule_for_session`), so it does not offer "Always allow".
pub(crate) fn opened(event: &WbEvent, has_parent: bool) -> Option<OpenPrompt> {
    let mut prompt = OpenPrompt::from_event(event)?;
    if let WbEvent::Approval {
        tool,
        input,
        feature,
        suggestions,
        ..
    } = event
        && !has_parent
        && crate::tool_rows::can_allow_request(tool, input, feature.as_deref())
    {
        prompt.offer_always(suggestions);
    }
    Some(prompt)
}

/// The open prompts of session `thread_id` in the store.
pub(crate) fn of(reader: &Reader, thread_id: &str) -> Result<Vec<OpenPrompt>> {
    let thread = reader.thread(thread_id)?;
    let has_parent = thread.is_some_and(|record| record.summary.parent_thread_id.is_some());
    read(&Kept(reader, thread_id), has_parent)
}

pub(crate) fn read(log: &impl Log, has_parent: bool) -> Result<Vec<OpenPrompt>> {
    let mut open: Vec<OpenPrompt> = Vec::new();
    for stored in log.of_kinds(&["approval", "approvalResolved"], 0, i64::MAX)? {
        match &stored.event {
            WbEvent::ApprovalResolved { request_id, .. } => open.retain(|prompt| prompt.request_id != *request_id),
            event => open.extend(opened(event, has_parent)),
        }
    }
    Ok(open)
}

impl Workbench {
    /// The session's prompts that wait for an answer, oldest first. Each `request_id` is what [`Workbench::approve`]
    /// takes. The caller checks that its client may read the session.
    pub fn open_prompts(&self, thread_id: &str) -> Result<Vec<OpenPrompt>> {
        of(self.reader(), thread_id)
    }
}

#[cfg(test)]
#[path = "open_prompts_tests.rs"]
mod tests;
