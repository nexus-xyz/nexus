//! The prompts of a session that wait for the person, as the core protocol lists them (docs/protocol, "Turns and
//! prompts"). They are read from the log: an `Approval` or a `SignInWait` notice opens one, and an `ApprovalResolved`
//! closes it.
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

/// The prompts that the events `seqs` opened, in that order. It reads no other event.
pub(crate) fn opened_at(log: &impl Log, has_parent: bool, seqs: &[i64]) -> Result<Vec<OpenPrompt>> {
    let mut open = Vec::new();
    for seq in seqs {
        let stored = log.from(seq - 1, 1)?;
        open.extend(stored.iter().filter_map(|stored| opened(&stored.event, has_parent)));
    }
    Ok(open)
}

/// The open prompts of session `thread_id` in the store. It reads the whole log.
pub(crate) fn of(reader: &Reader, thread_id: &str) -> Result<Vec<OpenPrompt>> {
    read(&Kept(reader, thread_id), has_parent(reader, thread_id)?)
}

pub(crate) fn has_parent(reader: &Reader, thread_id: &str) -> Result<bool> {
    let thread = reader.thread(thread_id)?;
    Ok(thread.is_some_and(|record| record.summary.parent_thread_id.is_some()))
}

pub(crate) fn read(log: &impl Log, has_parent: bool) -> Result<Vec<OpenPrompt>> {
    let mut open: Vec<OpenPrompt> = Vec::new();
    for stored in log.of_kinds(&["approval", "approvalResolved", "notice"], 0, i64::MAX)? {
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
