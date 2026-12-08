//! What the composer holds for its draft owner (`drafts.rs`): the owner, the store revision on screen, and the text and
//! files as last stored. An edit is what the composer shows beyond it. `Workspace.draft_slot` is the one copy.
use super::model::{self, DraftOwner, ParkedDraft};
use gpui_kit::SharedString;

pub(in crate::workspace) struct DraftSlot {
    /// The owner whose draft the composer shows (a chat, a session, New session). `None` before the first one.
    pub(super) at: Option<DraftOwner>,
    pub(super) revision: u64,
    /// Names the RAM scope for a sign-in whose drafts are not kept on disk. A new sign-in gets a new one.
    pub(super) memory_identity: uuid::Uuid,
    pub(super) attachments: Vec<(bool, u64)>,
    pub(super) text: SharedString,
}

impl Default for DraftSlot {
    fn default() -> Self {
        Self {
            at: None,
            revision: 0,
            memory_identity: uuid::Uuid::new_v4(),
            attachments: Vec::new(),
            text: SharedString::default(),
        }
    }
}

impl DraftSlot {
    /// The composer shows something other than what was last stored.
    pub(super) fn edited(&self, text: &str, attachments: &[(bool, u64)]) -> bool {
        text != self.text.as_ref() || attachments != self.attachments
    }
    /// Nothing typed or attached is held.
    pub(super) fn is_empty(&self) -> bool {
        self.text.is_empty() && self.attachments.is_empty()
    }
    /// The visible draft laid over `stored`, keeping edits made elsewhere since this slot last stored (`merge_local`).
    pub(super) fn merge(&self, stored: ParkedDraft, visible: ParkedDraft) -> ParkedDraft {
        model::merge_local(stored, visible, &self.text, &self.attachments)
    }
    /// The composer now shows `owner`'s draft at `revision`.
    pub(super) fn hold(&mut self, owner: DraftOwner, revision: u64, text: SharedString, attachments: Vec<(bool, u64)>) {
        self.at = Some(owner);
        self.revision = revision;
        self.text = text;
        self.attachments = attachments;
    }
    /// The held key moved (a first answer named its chat, a session took its id): the next read restores from it.
    pub(super) fn rekey(&mut self, owner: DraftOwner) {
        self.at = Some(owner);
        self.revision = 0;
    }
    /// A new sign-in starts empty, with a RAM scope no earlier sign-in can reach.
    pub(super) fn leave_identity(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_text_or_files_beyond_what_was_stored() {
        let mut slot = DraftSlot::default();
        assert!(!slot.edited("", &[]));
        assert!(slot.is_empty());
        let owner = DraftOwner {
            scope: "scope".into(),
            key: "chat:a".into(),
            generation: 0,
            persistent: false,
        };
        slot.hold(owner.clone(), 3, "hello".into(), vec![(true, 7)]);
        assert!(!slot.edited("hello", &[(true, 7)]));
        assert!(slot.edited("hello!", &[(true, 7)]));
        assert!(slot.edited("hello", &[]));
        slot.rekey(owner);
        assert_eq!(slot.revision, 0);
        let identity = slot.memory_identity;
        slot.leave_identity();
        assert!(slot.at.is_none() && slot.is_empty());
        assert_ne!(slot.memory_identity, identity);
    }
}
