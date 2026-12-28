use nexus_session_types::event::{AppActionNotice, AppActionTarget};

use super::{Words, words};

fn notice(done: &str, targets: &[(&str, &str)]) -> AppActionNotice {
    AppActionNotice {
        action: "session.archive".into(),
        done: done.into(),
        targets: targets
            .iter()
            .map(|(id, title)| AppActionTarget {
                id: (*id).into(),
                title: (*title).into(),
            })
            .collect(),
        undo: Some("u_1".into()),
        undoes: None,
        at_ms: 1,
    }
}

#[test]
fn the_row_names_the_first_titles_and_counts_the_rest() {
    let archived = notice(
        "archived 5 sessions",
        &[
            ("a", "Fix login"),
            ("b", "Plan docs"),
            ("c", "Bump gpui"),
            ("d", "Sidebar"),
            ("e", "Gateway"),
        ],
    );
    let said = words(&archived, |_| None);
    assert_eq!(
        (said.verb.as_str(), said.names.as_str(), said.more.as_deref()),
        ("Archived 5 sessions", "Fix login, Plan docs, Bump gpui", Some("+2"))
    );
    assert_eq!(said.rows.len(), 5, "the open fold lists them all");
}

#[test]
fn a_title_comes_from_the_app_then_the_record_then_the_id() {
    let pinned = notice(
        "pinned 3 sessions",
        &[("t_renamed", "Old name"), ("t_kept", "Kept"), ("t_4aa1ff1ae829", "")],
    );
    let said = words(&pinned, |id| (id == "t_renamed").then(|| "New name".to_string()));
    assert_eq!(said.names, "New name, Kept, t_4aa1ff1a");
    assert_eq!(said.more, None);
}

#[test]
fn a_title_the_words_already_say_is_not_named_twice() {
    let renamed = notice("renamed a session to “Docs”", &[("a", "Docs")]);
    assert_eq!(
        words(&renamed, |_| None),
        Words {
            verb: "Renamed a session to “Docs”".into(),
            names: String::new(),
            more: None,
            rows: vec![("a".into(), "Docs".into())],
        }
    );
}
