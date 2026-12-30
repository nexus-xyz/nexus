//! A person's message told to its agent once per id (`wb_send`'s `messageId`).
//!
//! A sender whose answer was lost cannot know if its message arrived, so it sends it again with the same id. The id is
//! kept in `sent_messages` (store/sent_messages.rs) in the transaction that logs the message's `User` row
//! ([`Workbench::log_person`]). A send that fails before that leaves no id, and its retry goes through. So does the
//! retry of a message that was logged and then refused, before the agent was given it ([`Workbench::refuse_owed`]). A
//! host that crashes after it logs the row keeps the id too.

use crate::event::WbEvent;
use crate::session_commands::plain_name;
use crate::{Result, SendContext, Workbench};

/// In a host's hello: its `wb_send` tells the agent once per `messageId`, so a sender may send a message again after
/// its answer was lost.
pub const FEATURE: &str = "send-once";

/// The longest message id the host keeps: a UUID fits with room to spare.
pub const MESSAGE_ID_MAX: usize = 128;

impl Workbench {
    /// Whether message `message_id` to session `thread_id` is in its log already.
    pub(crate) fn sent_before(&self, thread_id: &str, message_id: &str) -> Result<bool> {
        Ok(self.store().sent_seq(thread_id, message_id)?.is_some())
    }

    /// [`Workbench::queue`], once per `key`: as `sendSessionMessage` with this `idempotencyKey`, so whichever of the two
    /// comes second does nothing.
    pub async fn queue_once(&self, thread_id: &str, text: &str, key: &str) -> Result<()> {
        let context = SendContext {
            queued: true,
            message_id: Some(&plain_name(key)),
            ..Default::default()
        };
        self.send_with(thread_id, text, vec![], None, true, context).await
    }

    /// The messages in the person's name that the session got from `at` on (ms since the epoch), oldest first.
    pub fn person_wrote_since(&self, thread_id: &str, at: i64) -> Result<Vec<String>> {
        let wrote = self.reader().person_wrote_since(thread_id, at)?;
        let texts = wrote.into_iter().filter_map(|stored| match stored.event {
            WbEvent::User { text, .. } => Some(text),
            _ => None,
        });
        Ok(texts.collect())
    }
}
