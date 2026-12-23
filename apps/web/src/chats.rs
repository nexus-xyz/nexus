//! The sidebar's chats, by the shared rules. Every draw reads them, so they are kept until the list or the open chat
//! changes, or a snooze ends.

use std::cell::RefCell;
use std::rc::Rc;

use nexus_protocol::rows::SessionRow;
use nexus_view_models::sidebar::{Arrangement, DEFAULT_SECTION, Input, Row, Sidebar};

#[derive(Debug, Default, PartialEq)]
pub struct Chats {
    /// The last used first.
    pub listed: Vec<Row>,
    /// How many more there are.
    pub hidden: usize,
    pub archived: Vec<Row>,
}

impl Chats {
    /// The chats in `rows`: five and the open one, or `all`. Then the time they are good until.
    fn of(rows: &[SessionRow], open: Option<&str>, all: bool, now: i64) -> (Chats, i64) {
        let mut arrangement = Arrangement::default();
        if all {
            arrangement.show_all.insert(format!("section:{DEFAULT_SECTION}"));
        }
        let input = Input {
            sessions: rows,
            projects: &[],
            arrangement: &arrangement,
            open,
            query: "",
            now,
        };
        let sidebar = Sidebar::of(input);
        let hidden = sidebar.groups.iter().map(|group| group.hidden).sum::<usize>();
        let mut listed: Vec<Row> = sidebar.groups.into_iter().flat_map(|group| group.rows).collect();
        // The browser has no place of its own yet for the chats put aside on Desktop: they come last.
        let aside = sidebar.snoozed.into_iter().chain(sidebar.settled);
        let hidden = if all {
            listed.extend(aside);
            0
        } else {
            hidden + aside.count()
        };
        let chats = Chats {
            listed,
            hidden,
            archived: sidebar.archived,
        };
        (chats, Sidebar::next_wake(&input).unwrap_or(i64::MAX))
    }
}

struct Kept {
    rows: Rc<[SessionRow]>,
    open: Option<String>,
    /// When a snooze ends, in milliseconds since 1970: a chat moves then, and the list does not say so.
    until: i64,
    chats: Rc<Chats>,
}

/// The last [`Chats`], the short list and the whole one: a draw reads both.
#[derive(Default)]
pub struct KeptChats {
    short: RefCell<Option<Kept>>,
    whole: RefCell<Option<Kept>>,
}

impl KeptChats {
    /// The chats in `rows`, worked out again only when something they come from changed. The list makes new `rows`
    /// each time it changes.
    pub fn read(&self, rows: &Rc<[SessionRow]>, open: Option<&str>, all: bool, now: i64) -> Rc<Chats> {
        let mut kept = if all { &self.whole } else { &self.short }.borrow_mut();
        if let Some(kept) = kept.as_ref()
            && Rc::ptr_eq(&kept.rows, rows)
            && kept.open.as_deref() == open
            && now < kept.until
        {
            return kept.chats.clone();
        }
        let (chats, until) = Chats::of(rows, open, all, now);
        let chats = Rc::new(chats);
        *kept = Some(Kept {
            rows: rows.clone(),
            open: open.map(str::to_owned),
            until,
            chats: chats.clone(),
        });
        chats
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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

    #[test]
    fn the_chats_stay_until_what_they_come_from_changes() {
        let awake = json!({"pinned": false, "settled": false});
        let snoozed = json!({"pinned": false, "settled": false, "snoozedUntil": NINE});
        let rows: Rc<[SessionRow]> = [row("a", snoozed), row("b", awake.clone())].into();
        let kept = KeptChats::default();
        let first = kept.read(&rows, Some("b"), false, NINE_MS - 2);
        assert_eq!((first.listed.len(), first.hidden), (1, 1));
        let whole = kept.read(&rows, Some("b"), true, NINE_MS - 2);
        assert_eq!(whole.listed.len(), 2);
        assert!(Rc::ptr_eq(&first, &kept.read(&rows, Some("b"), false, NINE_MS - 1)));
        // The snooze ends.
        assert_eq!(kept.read(&rows, Some("b"), false, NINE_MS).listed.len(), 2);
        // Another chat opens.
        let other = kept.read(&rows, Some("a"), false, NINE_MS);
        assert_eq!(
            other
                .listed
                .iter()
                .filter(|row| row.open)
                .map(|row| &row.id)
                .collect::<Vec<_>>(),
            ["a"]
        );
        // The list changes.
        let rows: Rc<[SessionRow]> = [row("c", awake)].into();
        assert_eq!(kept.read(&rows, Some("a"), false, NINE_MS).listed[0].id, "c");
    }
}
