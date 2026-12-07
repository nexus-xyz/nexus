//! The chat list: the chats the sidebar's Sessions rows show, whether the list came back, and the chats in the
//! "Archived" group. Gateway's answers and the window's own changes (a new chat, a rename, an archive, a delete) go
//! through the methods here, so the list has one owner.

use gpui_kit::SharedString;

use crate::model::SessionSummary;

#[derive(Default)]
pub(super) struct ChatSessions {
    /// The account's chats, newest first.
    list: Vec<SessionSummary>,
    /// Whether the list came back once; until then the sidebar shows placeholders.
    loaded: bool,
    /// Why the last read of the list failed.
    error: Option<SharedString>,
    /// What the sidebar's "Archived" group holds: `None` until it is read.
    archived: Option<Result<Vec<SessionSummary>, String>>,
}

impl ChatSessions {
    /// The chats, newest first.
    pub(super) fn list(&self) -> &[SessionSummary] {
        &self.list
    }

    /// The chat with this id, when the list has it.
    pub(super) fn find(&self, id: &str) -> Option<&SessionSummary> {
        self.list.iter().find(|session| session.id == id)
    }

    pub(super) fn loaded(&self) -> bool {
        self.loaded
    }

    pub(super) fn error(&self) -> Option<&SharedString> {
        self.error.as_ref()
    }

    /// Gateway's answer to a read of the list. A failed read keeps the chats already shown.
    pub(super) fn load_result(&mut self, answer: Result<Vec<SessionSummary>, String>) {
        self.loaded = true;
        match answer {
            Ok(sessions) => {
                self.list = sessions;
                self.error = None;
            }
            Err(error) => self.error = Some(error.into()),
        }
    }

    /// Tests: put these chats on the list as they are, without a read.
    #[cfg(test)]
    pub(super) fn set_list(&mut self, sessions: Vec<SessionSummary>) {
        self.list = sessions;
    }

    /// A chat made in this window. It leads the list until the next read.
    pub(super) fn add_first(&mut self, session: SessionSummary) {
        self.list.insert(0, session);
    }

    /// A chat a run named off screen. It leads the list unless the list has it already.
    pub(super) fn add_if_new(&mut self, session: SessionSummary) {
        if self.find(&session.id).is_none() {
            self.add_first(session);
        }
    }

    /// Show a new title on the chat's row.
    pub(super) fn rename(&mut self, id: &str, title: &str) {
        if let Some(row) = self.list.iter_mut().find(|session| session.id == id) {
            row.title = title.to_string();
        }
    }

    /// Take the chat off the list (archived or deleted).
    pub(super) fn remove(&mut self, id: &str) {
        self.list.retain(|session| session.id != id);
    }

    /// The archived chats: `None` until read, else the read's answer.
    pub(super) fn archived(&self) -> Option<&Result<Vec<SessionSummary>, String>> {
        self.archived.as_ref()
    }

    /// Keep the answer to a read of the archived chats.
    pub(super) fn set_archived(&mut self, answer: Result<Vec<SessionSummary>, String>) {
        self.archived = Some(answer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(id: &str) -> SessionSummary {
        SessionSummary {
            id: id.into(),
            title: id.into(),
            day: None,
            at_ms: None,
        }
    }

    fn ids(sessions: &ChatSessions) -> Vec<&str> {
        sessions.list().iter().map(|session| session.id.as_str()).collect()
    }

    #[test]
    fn a_failed_read_keeps_the_chats_shown() {
        let mut sessions = ChatSessions::default();
        assert!(!sessions.loaded());
        sessions.load_result(Ok(vec![chat("a"), chat("b")]));
        assert!(sessions.loaded() && sessions.error().is_none());
        sessions.load_result(Err("offline".into()));
        assert_eq!(ids(&sessions), ["a", "b"]);
        assert_eq!(sessions.error().map(|error| error.as_ref()), Some("offline"));
        sessions.load_result(Ok(vec![chat("c")]));
        assert_eq!(ids(&sessions), ["c"]);
        assert!(sessions.error().is_none());
    }

    #[test]
    fn a_new_chat_leads_and_a_removed_one_leaves() {
        let mut sessions = ChatSessions::default();
        sessions.load_result(Ok(vec![chat("a"), chat("b")]));
        sessions.add_first(chat("new"));
        assert_eq!(ids(&sessions), ["new", "a", "b"]);
        sessions.add_if_new(chat("a"));
        sessions.add_if_new(chat("run"));
        assert_eq!(ids(&sessions), ["run", "new", "a", "b"]);
        sessions.rename("a", "Renamed");
        assert_eq!(sessions.find("a").map(|row| row.title.as_str()), Some("Renamed"));
        sessions.rename("missing", "Nothing");
        sessions.remove("a");
        assert_eq!(ids(&sessions), ["run", "new", "b"]);
        assert!(sessions.archived().is_none());
        sessions.set_archived(Ok(vec![chat("old")]));
        assert!(matches!(sessions.archived(), Some(Ok(chats)) if chats.len() == 1));
    }
}
