//! A cloud start whose session runs before all its first messages went (`project_start::start`): the session opens,
//! and what did not go is the session's to send. Each goes as any message to it, in order, held here behind the one on
//! its way (`held_back.rs`), with the id its sends carried, so a host that keeps message ids tells the agent once. A
//! failure then shows on that message, not on the start. One that may have reached a host that keeps no ids shows at
//! the transcript's end with "Not sent" and why, so the person checks before it goes again.
//!
//! The session may have no route yet when it opens: the messages wait until a change to the cloud sessions routes it
//! (`Workspace::cloud_event`). They wait in memory, as any message held here: a quit before they go loses them.

use gpui_kit::Context;
use nexus_desktop_sessions::held_back::Refused;

use super::Workspace;
use crate::cloud::CloudStart;
use crate::cloud::waiting::{Message, Push};

/// Why a message that waited for a start does not go by itself: more messages wait for the session than it holds here.
const NO_ROOM: &str = "Too many messages waited for this session. Send this one again.";
/// Why a message that waited for a start does not go by itself: the session's queue here was closed.
const NOT_HELD: &str = "This message did not go to the session. Send it again.";

impl Workspace {
    /// `start` made session `session`: the start's files and messages that did not go, go to it now.
    pub(super) fn send_start_unsent(&mut self, session: &str, start: &CloudStart, cx: &mut Context<Self>) {
        let unsent = start.take_unsent();
        if unsent.messages.is_empty() && unsent.doubted.is_empty() {
            return;
        }
        for (message, error) in unsent.doubted {
            self.cloud_ui.held.refuse(session, refused(message, error));
        }
        for message in unsent.messages {
            match self.cloud_ui.held.hold_back_sent(session, message) {
                Push::Queued => {}
                Push::Full(message) => {
                    self.cloud_ui.held.refuse(session, refused(message, NO_ROOM.into()));
                }
                // The session's queue here never closes while it is kept (`HeldBack::next`), so this does not happen.
                // Should it, the person sends the message again rather than lose it.
                Push::Late(message) => {
                    self.cloud_ui.held.refuse(session, refused(message, NOT_HELD.into()));
                }
            }
        }
        self.flush_held_outgoing(session, cx);
        cx.notify();
    }
}

fn refused(message: Message, error: String) -> Refused {
    Refused {
        text: message.text,
        attachments: message.attachments,
        error,
    }
}

#[cfg(test)]
#[path = "cloud_unsent_tests.rs"]
mod tests;
