//! A message a session's agent sends through the `nexus` CLI (`nexus sessions send`): it goes to the target's inbox
//! as that session's, not as the person's.
//!
//! The agent's environment names its session (`NEXUS_SESSION_ID`) and holds its run's grant token
//! (`NEXUS_APP_MCP_TOKEN`). The CLI passes both. A token that is not the run's is refused: the command never falls back
//! to the person's path, which would turn an agent's words into the person's.

use crate::Workbench;
use crate::linked::messages::SentMessage;
use crate::linked::{OrchCode, OrchError, refuse};

/// The refusal for a session id and token that do not belong together.
pub(crate) const NOT_ITS_RUN: &str = "That token is not the one this session's agent runs with, or the session is \
                                      not running. Send from inside the session, or as the person.";

impl Workbench {
    /// `nexus sessions send` from session `sender_id`'s agent: `inbox_send` as that session, once `token` shows the
    /// command came from its current run.
    ///
    /// Refused: a token that is not the run's, or a session not running (`not_your_session`); then every refusal of
    /// [`Workbench::send_to_session`].
    pub async fn send_as_session(
        &self,
        sender_id: &str,
        token: &str,
        target_id: &str,
        text: &str,
        key: Option<&str>,
    ) -> Result<SentMessage, OrchError> {
        if !self.run_token_is(sender_id, token) {
            return refuse(OrchCode::NotYourSession, NOT_ITS_RUN);
        }
        self.send_to_session(sender_id, target_id, text, key).await
    }
}
