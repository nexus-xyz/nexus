use super::*;
use crate::event::SessionAgent;

fn listed(kind: &str, reach: &str) -> DirectoryEntry {
    DirectoryEntry {
        id: "s_9".into(),
        kind: kind.into(),
        title: "Port the parser".into(),
        status: Some("idle".into()),
        project_name: Some("nexus".into()),
        computer_id: Some("cmp_studio".into()),
        online: true,
        reach: reach.into(),
    }
}

fn child() -> CloudChild {
    CloudChild {
        id: "cs_9".into(),
        parent_id: "t_1".into(),
        key: "k".into(),
        title: "Port the lexer".into(),
        agent: SessionAgent::Codex,
        model: None,
        repo: Some("o/r".into()),
        depth: 1,
        created_at: 0,
        delivered_seq: 0,
        delivered_end: false,
    }
}

#[test]
fn a_refused_send_or_an_ended_session_is_out_of_reach() {
    assert_eq!(reach_of(false, Some("direct")), Reach::Unreachable);
    assert_eq!(reach_of(true, Some("ended")), Reach::Unreachable);
    assert_eq!(reach_of(true, Some("held")), Reach::Held);
    assert_eq!(reach_of(true, None), Reach::Direct);
}

#[test]
fn a_session_on_another_computer_takes_its_directory_entry() {
    let found = elsewhere("s_9", None, Some(listed("local", "direct"))).expect("listed");
    assert_eq!(found.place, Place::Computer("cmp_studio".into()));
    assert_eq!(
        (found.title.as_str(), found.status.as_deref(), found.project.as_deref()),
        ("Port the parser", Some("idle"), Some("nexus"))
    );
    let unnamed = DirectoryEntry {
        computer_id: None,
        ..listed("local", "direct")
    };
    assert_eq!(
        elsewhere("s_9", None, Some(unnamed)).expect("listed").place,
        Place::Computer(ANOTHER_COMPUTER.into())
    );
}

#[test]
fn a_cloud_child_keeps_its_own_title_and_takes_its_status_from_the_directory() {
    let alone = elsewhere("cs_9", Some(child()), None).expect("child");
    assert_eq!(alone.place, Place::Cloud);
    assert_eq!(
        (alone.agent.as_deref(), alone.status, alone.project.as_deref()),
        (Some("codex"), None, Some("o/r"))
    );
    let both = elsewhere("cs_9", Some(child()), Some(listed("cloud", "direct"))).expect("child");
    assert_eq!(
        (both.title.as_str(), both.status.as_deref()),
        ("Port the lexer", Some("idle"))
    );
}

#[test]
fn a_cloud_session_in_the_directory_runs_in_the_cloud_and_an_unknown_one_is_missing() {
    let found = elsewhere("s_9", None, Some(listed("cloud", "held"))).expect("listed");
    assert_eq!(found.place, Place::Cloud);
    assert_eq!(elsewhere("s_9", None, None), None);
}
