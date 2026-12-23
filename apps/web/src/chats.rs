//! The sidebar's sessions, by the shared rules. Every draw reads them, so they are kept until the list, the projects,
//! the folds or the open session change, or a snooze ends.

use std::cell::RefCell;
use std::rc::Rc;

use nexus_protocol::rows::{Project, SessionRow};
use nexus_view_models::sidebar::{Arrangement, Input, Sidebar};

/// Every session of `sidebar` in one list, the last used first. The browser has no place of its own yet for the ones
/// put aside on Desktop: they come last.
#[cfg(any(target_family = "wasm", test))]
pub fn listed(sidebar: &Sidebar) -> impl Iterator<Item = &nexus_view_models::sidebar::Row> {
    let groups = sidebar.groups.iter().flat_map(|group| &group.rows);
    groups.chain(&sidebar.snoozed).chain(&sidebar.settled)
}

struct Kept {
    rows: Rc<[SessionRow]>,
    projects: Vec<Project>,
    arrangement: Arrangement,
    open: Option<String>,
    /// When a snooze ends, in milliseconds since 1970: a session moves then, and the list does not say so.
    until: i64,
    sidebar: Rc<Sidebar>,
}

/// The last sidebar worked out from one kind of [`Arrangement`].
#[derive(Default)]
pub struct KeptSidebar(RefCell<Option<Kept>>);

impl KeptSidebar {
    /// The sidebar of `rows`, worked out again only when something it comes from changed. The list makes new `rows`
    /// each time it changes.
    pub fn read(
        &self,
        rows: &Rc<[SessionRow]>,
        projects: &[Project],
        arrangement: &Arrangement,
        open: Option<&str>,
        now: i64,
    ) -> Rc<Sidebar> {
        let mut kept = self.0.borrow_mut();
        if let Some(kept) = kept.as_ref()
            && Rc::ptr_eq(&kept.rows, rows)
            && kept.projects == projects
            && kept.arrangement == *arrangement
            && kept.open.as_deref() == open
            && now < kept.until
        {
            return kept.sidebar.clone();
        }
        let input = Input {
            sessions: rows,
            projects,
            arrangement,
            open,
            query: "",
            now,
        };
        let sidebar = Rc::new(Sidebar::of(input));
        *kept = Some(Kept {
            rows: rows.clone(),
            projects: projects.to_vec(),
            arrangement: arrangement.clone(),
            open: open.map(str::to_owned),
            until: Sidebar::next_wake(&input).unwrap_or(i64::MAX),
            sidebar: sidebar.clone(),
        });
        sidebar
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use nexus_view_models::sidebar::DEFAULT_SECTION;

    use super::*;

    const NINE: &str = "2026-12-21T09:00:00Z";
    const NINE_MS: i64 = 1_797_843_600_000;

    fn row(id: &str, listing: serde_json::Value) -> SessionRow {
        serde_json::from_value(json!({
            "id": id, "kind": "chat", "title": id, "state": "idle", "busy": false, "openPrompts": 0, "queued": 0,
            "where": {"kind": "cloud"}, "org": null, "project": null, "agent": null, "model": null, "parent": null,
            "archived": false, "createdAt": "2026-12-21T07:00:00Z", "updatedAt": "2026-12-21T07:00:00Z",
            "listing": listing,
        }))
        .expect("a row")
    }

    fn ids(sidebar: &Sidebar) -> Vec<&str> {
        listed(sidebar).map(|row| row.id.as_str()).collect()
    }

    #[test]
    fn the_sidebar_stays_until_what_it_comes_from_changes() {
        let awake = json!({"pinned": false, "settled": false});
        let snoozed = json!({"pinned": false, "settled": false, "snoozedUntil": NINE});
        let rows: Rc<[SessionRow]> = [row("a", snoozed), row("b", awake.clone())].into();
        let (kept, plain) = (KeptSidebar::default(), Arrangement::default());
        let first = kept.read(&rows, &[], &plain, Some("b"), NINE_MS - 2);
        assert_eq!((ids(&first), first.snoozed.len()), (vec!["b", "a"], 1));
        assert!(Rc::ptr_eq(
            &first,
            &kept.read(&rows, &[], &plain, Some("b"), NINE_MS - 1)
        ));
        // The snooze ends.
        assert!(kept.read(&rows, &[], &plain, Some("b"), NINE_MS).snoozed.is_empty());
        // Another session opens.
        let other = kept.read(&rows, &[], &plain, Some("a"), NINE_MS);
        let open = listed(&other).filter(|row| row.open).map(|row| row.id.as_str());
        assert_eq!(open.collect::<Vec<_>>(), ["a"]);
        // The person folds a group.
        let mut folded = Arrangement::default();
        folded.folded.insert(format!("section:{DEFAULT_SECTION}"));
        let after = kept.read(&rows, &[], &folded, Some("a"), NINE_MS);
        assert!(after.groups.iter().any(|group| group.folded));
        // A project's name comes.
        let project: Project = serde_json::from_value(json!({"id": "prj_1", "name": "Site"})).expect("a project");
        let named = kept.read(&rows, &[project], &folded, Some("a"), NINE_MS);
        assert!(!Rc::ptr_eq(&after, &named));
        // The list changes.
        let rows: Rc<[SessionRow]> = [row("c", awake)].into();
        assert_eq!(ids(&kept.read(&rows, &[], &plain, Some("a"), NINE_MS)), ["c"]);
    }
}
