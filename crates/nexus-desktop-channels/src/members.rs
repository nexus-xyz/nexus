//! Refresh names and mention handles in place when the workspace presence poll completes.
use super::Session;
use nexus_desktop_values::presence::Member;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Members {
    pub people: BTreeMap<String, String>,
    pub handles: BTreeMap<String, String>,
}

fn handle(email: &str) -> Option<String> {
    let name = email.split('@').next()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

impl Members {
    pub fn new(members: Vec<Member>, user: &str, email: &str) -> Self {
        let mut list = Self::default();
        if let Some(name) = handle(email) {
            list.handles.insert(user.to_owned(), name);
        }
        for person in members {
            if person.user_id == user {
                continue;
            }
            if let Some(handle) = person.email.as_deref().and_then(handle) {
                list.handles.insert(person.user_id.clone(), handle);
            }
            let name = person
                .name
                .filter(|s| !s.trim().is_empty())
                .or(person.email.filter(|s| !s.trim().is_empty()))
                .unwrap_or_else(|| "Workspace member".to_owned());
            list.people.insert(person.user_id, name);
        }
        list
    }

    pub(super) fn refresh(self, session: &mut Session) -> bool {
        if self.people == session.people && self.handles == session.handles {
            return false;
        }
        session.people = self.people;
        session.handles = self.handles;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Account;
    use std::rc::Rc;

    struct SignedIn;
    impl Account for SignedIn {
        fn current(&self) -> bool {
            true
        }
    }

    #[gpui_kit::test]
    fn a_late_snapshot_updates_an_existing_picker_and_removes_departed_members(cx: &mut gpui_kit::TestAppContext) {
        super::super::init_test_window(cx);
        let mut session = Session {
            board: nexus_board_client::Board::new("http://127.0.0.1/w/test", "fixture").expect("local client"),
            account: Rc::new(SignedIn),
            name: "Test".into(),
            own_name: "Me".into(),
            agent: false,
            actor: "nexus:user:me".into(),
            intro_key: "test".into(),
            people: Default::default(),
            handles: Default::default(),
        };
        let member = Member {
            user_id: "peer".into(),
            name: Some("Teammate".into()),
            email: Some("peer@example.org".into()),
            online: false,
            activity: None,
        };
        let snapshot = || Members::new(vec![member.clone()], "me", "me@example.org");
        assert!(snapshot().refresh(&mut session));
        assert_eq!(session.people["peer"], "Teammate");
        assert_eq!(session.handles["peer"], "peer");
        assert!(!session.people.contains_key("me"));
        assert!(!snapshot().refresh(&mut session));
        assert!(Members::new(Vec::new(), "me", "me@example.org").refresh(&mut session));
        assert!(session.people.is_empty());
        assert!(!session.handles.contains_key("peer"));
        assert_eq!(session.handles["me"], "me");
    }
}
