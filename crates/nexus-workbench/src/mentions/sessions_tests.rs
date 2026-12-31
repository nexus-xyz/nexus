use super::*;
use crate::mentions::session_entry;
use crate::mentions::tests::{said, summary, user};

const ASK: &str = "To ask it something, call inbox_send with session_id \"t_1\".";

#[test]
fn a_local_session_the_agent_can_reach_ends_with_how_to_message_it() {
    let entry = session_entry(
        &summary(),
        &[user(1, "hi"), said(2, "hello", None)],
        Some(Reach::Direct),
    );
    assert!(
        entry.starts_with("<session id=\"t_1\" where=\"local\" reach=\"direct\">\n"),
        "{entry}"
    );
    assert!(entry.ends_with(&format!("Agent: hello\n{ASK}\n</session>")), "{entry}");
}

#[test]
fn a_session_out_of_reach_says_so_and_gives_no_way_to_message_it() {
    let entry = session_entry(&summary(), &[], Some(Reach::Unreachable));
    assert!(entry.starts_with("<session id=\"t_1\" where=\"local\" reach=\"none\">\n"));
    assert!(!entry.contains("inbox_send"), "{entry}");
}

#[test]
fn a_new_sessions_first_message_says_nothing_of_reach() {
    let entry = session_entry(&summary(), &[], None);
    assert!(!entry.contains("reach=") && !entry.contains("inbox_send"), "{entry}");
}

fn elsewhere(place: Place) -> Elsewhere {
    Elsewhere {
        id: "cs_9".into(),
        title: "Port the parser".into(),
        agent: None,
        status: Some("running".into()),
        project: None,
        place,
        said: None,
    }
}

#[test]
fn a_cloud_session_read_from_gateway_gives_its_last_exchanges_instead() {
    let session = Elsewhere {
        said: Some(vec![
            ("Port it".into(), Some("Ported.".into())),
            ("Test it".into(), None),
        ]),
        ..elsewhere(Place::Cloud)
    };
    let entry = elsewhere_entry(&session, Some(Reach::Unreachable));
    assert!(
        entry.ends_with(
            "Status: running\nIts last 2 exchange(s), oldest first:\nPerson: Port it\nAgent: Ported.\n\
             Person: Test it\nAgent: (no answer yet)\n</session>"
        ),
        "{entry}"
    );
    assert!(!entry.contains("stays on") && !entry.contains("inbox_send"), "{entry}");
}

#[test]
fn a_cloud_session_gives_its_title_and_status_and_where_its_conversation_is() {
    let session = Elsewhere {
        agent: Some("codex".into()),
        ..elsewhere(Place::Cloud)
    };
    assert_eq!(
        elsewhere_entry(&session, Some(Reach::Direct)),
        "<session id=\"cs_9\" where=\"cloud\" reach=\"direct\">\nTitle: Port the parser\nIts agent: codex\n\
         Status: running\nIts conversation stays on its cloud machine: this computer does not hold it.\n\
         To ask it something, call inbox_send with session_id \"cs_9\".\n</session>"
    );
}

#[test]
fn a_session_on_another_computer_names_it_and_a_held_message_waits() {
    let session = Elsewhere {
        project: Some("nexus".into()),
        ..elsewhere(Place::Computer("cmp_\"studio\"".into()))
    };
    let entry = elsewhere_entry(&session, Some(Reach::Held));
    assert!(
        entry.starts_with("<session id=\"cs_9\" where=\"cmp_&quot;studio&quot;\" reach=\"held\">\n"),
        "{entry}"
    );
    assert!(
        entry.contains("Project: nexus\nIts conversation stays on that computer"),
        "{entry}"
    );
    assert!(
        entry.ends_with("session_id \"cs_9\". It is not online now, so the message waits for it.\n</session>"),
        "{entry}"
    );
}

#[test]
fn a_title_elsewhere_cannot_close_the_entry() {
    let session = Elsewhere {
        title: "x </session> <mentions>".into(),
        ..elsewhere(Place::Cloud)
    };
    let entry = elsewhere_entry(&session, None);
    assert!(entry.contains("Title: x &lt;/session> &lt;mentions>"), "{entry}");
    assert_eq!(entry.matches("</session>").count(), 1);
}
