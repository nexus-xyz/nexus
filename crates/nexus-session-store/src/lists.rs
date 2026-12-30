//! The lists that `watchSessions` and `watchAccount` keep: rows to add or replace, and ids to remove.

use nexus_protocol::rows::{Org, Project, SessionRow};
use nexus_protocol::session::{AccountChanged, SessionsChanged};

/// The session rows a `watchSessions` subscription tells of, in the server's order. A new row goes last: an app
/// sorts them as it likes.
#[derive(Debug, Clone, Default)]
pub struct SessionList {
    rows: Rows<SessionRow>,
}

impl SessionList {
    pub fn rows(&self) -> &[SessionRow] {
        &self.rows.shown
    }

    /// Whether the whole list arrived at least once. Before that, an empty list does not mean "no sessions".
    pub fn loaded(&self) -> bool {
        self.rows.loaded
    }

    /// The app watches the list again. The old rows stay until the whole new list is here.
    pub fn watch_again(&mut self) {
        self.rows.next = None;
    }

    /// Applies one push. Returns whether the shown rows changed.
    pub fn apply(&mut self, push: SessionsChanged) -> bool {
        self.rows.apply(push.reset, push.more, push.rows, &push.removed)
    }
}

/// The organizations and projects a `watchAccount` subscription tells of.
#[derive(Debug, Clone, Default)]
pub struct AccountList {
    orgs: Rows<Org>,
    projects: Rows<Project>,
}

impl AccountList {
    pub fn orgs(&self) -> &[Org] {
        &self.orgs.shown
    }

    pub fn projects(&self) -> &[Project] {
        &self.projects.shown
    }

    /// Whether the whole list arrived at least once.
    pub fn loaded(&self) -> bool {
        self.orgs.loaded
    }

    /// The app watches the account again. What is shown stays until the whole new list is here.
    pub fn watch_again(&mut self) {
        self.orgs.next = None;
        self.projects.next = None;
    }

    /// Applies one push. Returns whether what is shown changed.
    pub fn apply(&mut self, push: AccountChanged) -> bool {
        let orgs = self.orgs.apply(push.reset, push.more, push.orgs, &push.removed_orgs);
        let projects = self
            .projects
            .apply(push.reset, push.more, push.projects, &push.removed_projects);
        orgs || projects
    }
}

trait Row: PartialEq {
    fn id(&self) -> &str;
}

impl Row for SessionRow {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for Org {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for Project {
    fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Debug, Clone)]
struct Rows<T> {
    shown: Vec<T>,
    /// The new list while its pages arrive. It replaces `shown` with the last page, so a view never sees half a list.
    next: Option<Vec<T>>,
    loaded: bool,
}

impl<T> Default for Rows<T> {
    fn default() -> Self {
        Rows {
            shown: Vec::new(),
            next: None,
            loaded: false,
        }
    }
}

impl<T: Row> Rows<T> {
    fn apply(&mut self, reset: bool, more: bool, rows: Vec<T>, removed: &[String]) -> bool {
        if reset && self.next.is_none() {
            self.next = Some(Vec::new());
        }
        let Some(mut next) = self.next.take() else {
            return change(&mut self.shown, rows, removed);
        };
        change(&mut next, rows, removed);
        if more {
            self.next = Some(next);
            return false;
        }
        let changed = !self.loaded || next != self.shown;
        self.loaded = true;
        self.shown = next;
        changed
    }
}

fn change<T: Row>(list: &mut Vec<T>, rows: Vec<T>, removed: &[String]) -> bool {
    let before = list.len();
    list.retain(|row| !removed.iter().any(|id| id == row.id()));
    let mut changed = list.len() != before;
    for row in rows {
        match list.iter_mut().find(|old| old.id() == row.id()) {
            Some(old) if *old == row => continue,
            Some(old) => *old = row,
            None => list.push(row),
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn org(id: &str, name: &str) -> Org {
        Org {
            id: id.into(),
            name: name.into(),
            handle: None,
        }
    }

    fn page(reset: bool, more: bool, orgs: &[(&str, &str)], removed: &[&str]) -> AccountChanged {
        AccountChanged {
            reset,
            more,
            orgs: orgs.iter().map(|(id, name)| org(id, name)).collect(),
            projects: Vec::new(),
            removed_orgs: removed.iter().map(|id| (*id).to_owned()).collect(),
            removed_projects: Vec::new(),
        }
    }

    fn names(list: &AccountList) -> Vec<&str> {
        list.orgs().iter().map(|org| org.name.as_str()).collect()
    }

    #[test]
    fn pages_become_the_list_only_when_the_last_one_is_here() {
        let mut list = AccountList::default();
        assert!(!list.apply(page(true, true, &[("a", "A")], &[])));
        assert!(!list.loaded());
        assert!(list.apply(page(true, false, &[("b", "B")], &[])));
        assert!(list.loaded());
        assert_eq!(names(&list), ["A", "B"]);

        assert!(list.apply(page(false, false, &[("b", "B2"), ("c", "C")], &["a"])));
        assert_eq!(names(&list), ["B2", "C"]);
        assert!(
            !list.apply(page(false, false, &[("c", "C")], &["x"])),
            "nothing new to draw"
        );
    }

    #[test]
    fn a_new_watch_drops_the_pages_of_the_old_one() {
        let mut list = AccountList::default();
        list.apply(page(true, false, &[("a", "A")], &[]));
        list.watch_again();
        list.apply(page(true, true, &[("old", "Old")], &[]));
        list.watch_again();
        assert_eq!(names(&list), ["A"], "the old list shows while the new one loads");
        list.apply(page(true, false, &[("b", "B")], &[]));
        assert_eq!(names(&list), ["B"]);
    }
}
