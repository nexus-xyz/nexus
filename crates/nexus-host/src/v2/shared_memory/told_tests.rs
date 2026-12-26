use nexus_agent_memory::Uuid;

use super::*;

/// The note `number` of the second `created_at`.
fn entry(number: u128, created_at: u64, text: &str) -> Entry {
    Entry {
        id: Uuid::from_u128(number),
        scope: Scope::Shared,
        source: Source::Person,
        created_at,
        created_at_nanos: None,
        name: None,
        description: None,
        text: text.into(),
    }
}

fn ids(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| note.preview.as_str()).collect()
}

#[test]
fn a_page_goes_on_after_the_last_note_also_when_notes_come_and_go() {
    let mut all = vec![
        entry(1, 10, "a"),
        entry(2, 20, "b"),
        entry(3, 20, "c"),
        entry(4, 30, "d"),
    ];
    let (first, next) = page(all.clone(), None, Some(2)).expect("a page");
    assert_eq!(ids(&first), ["d", "c"]);
    // The last note of the page goes, and another comes.
    all.remove(2);
    all.push(entry(5, 40, "e"));
    let (second, end) = page(all, next.as_deref(), Some(2)).expect("a page");
    assert_eq!((ids(&second), end), (vec!["b", "a"], None));
    assert!(page(Vec::new(), Some("2"), None).is_none());
}

#[test]
fn a_large_change_comes_in_pages_and_says_once_what_is_gone() {
    let many = |from: u128| Entries {
        entries: (from..from + 250).map(|n| entry(n, n as u64, "x")).collect(),
        skipped: 0,
    };
    let before = told(&many(0));
    let now = told(&many(250));
    let pages = changes(Some(&before), &now);
    let sizes: Vec<_> = pages
        .iter()
        .map(|page| (page.reset, page.more, page.notes.len(), page.removed.len()))
        .collect();
    assert_eq!(sizes, [(false, true, 200, 250), (false, false, 50, 0)]);
    assert!(changes(Some(&now), &now).is_empty());
    // A file that reads no more is news with no note of its own.
    let broken = Told {
        unreadable: 1,
        ..now.clone()
    };
    assert_eq!(changes(Some(&now), &broken).len(), 1);
}
