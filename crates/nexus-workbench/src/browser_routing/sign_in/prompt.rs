//! The open prompt of a page that a command opens. It is an `approval` with the `signIn` feature, as a tool's prompt
//! for an app is ([`crate::ui_prompts`]), but no agent's run waits on it: the host does, and closes it itself. So it
//! opens in a session whose agent is not running, and the session's state stays as it is.
//!
//! What the app answers never reaches the log: the prompt closes with a decision and nothing more.

use nexus_protocol::hello::Feature;

use super::{OPEN, Open};
use crate::event::{Decision, WbEvent};
use crate::{Result, Workbench};

impl Workbench {
    /// Opens prompt `id` of `session` for the page `open`, with `summary` for the person.
    pub fn open_page_prompt(&self, session: &str, id: &str, open: &Open, summary: String) -> Result<()> {
        if self.record(session)?.summary.side_chat {
            return Err(crate::side_chat::ASK_REFUSED.into());
        }
        let input = serde_json::to_value(open).map_err(|error| error.to_string())?;
        self.append(
            session,
            WbEvent::Approval {
                request_id: id.to_owned(),
                tool_use_id: None,
                tool: OPEN.to_owned(),
                input,
                description: Some(summary),
                suggestions: Vec::new(),
                parent: None,
                feature: Some(Feature::SignIn.as_str().to_owned()),
            },
        )?;
        Ok(())
    }

    /// Closes prompt `id` of `session`: `allow` when the app did the work, `deny` when it or the person did not, and
    /// `expired` when nobody answered in time.
    pub fn close_page_prompt(&self, session: &str, id: &str, decision: Decision) -> Result<()> {
        self.append(
            session,
            WbEvent::ApprovalResolved {
                request_id: id.to_owned(),
                decision,
                message: None,
            },
        )?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
