//! The messages on their way, and those that came back after the person changed the organization or signed out.
//!
//! A message that its session did not take goes back to that session's draft. By then the drafts here can be another
//! account's, and the next sign-in to the first one has a new token, so its drafts are new too. Such a message is kept
//! here, by organization, person and session. The session's draft takes it when that person opens the session again. Until
//! then nothing on the screen says it. It is in memory only: a quit forgets it.

use std::collections::HashMap;

use gpui_kit::*;

use super::{ComposerDrafts, ParkedDraft, init};

/// Under a message that came back after the account changed.
pub(super) const ACCOUNT_CHANGED: &str = "The account changed before this message was sent. It is back in this draft.";

/// A session of one person in one organization. It stays the same with a new sign-in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::workspace) struct Home {
    pub(super) gateway: String,
    pub(super) org: String,
    pub(super) person: String,
    pub(super) session: String,
}

#[derive(Default)]
pub(super) struct Returned {
    /// Where each message on its way was sent from, by its id.
    pub(super) sent_from: HashMap<String, Home>,
    pub(super) waiting: HashMap<Home, Vec<ParkedDraft>>,
}

/// Where message `id` was sent from, taken: its answer came.
pub(in crate::workspace) fn left_from(id: &str, cx: &mut App) -> Option<Home> {
    init(cx);
    cx.global_mut::<ComposerDrafts>().returned.sent_from.remove(id)
}
