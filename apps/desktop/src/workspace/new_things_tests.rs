use super::*;
use core::prelude::v1::test;

fn thing(agents: &[&str], allowed: Option<bool>) -> TrustThing {
    TrustThing {
        id: Some("one".into()),
        kind: TrustKind::Hook,
        text: "./check.sh".into(),
        file: ".claude/settings.json".into(),
        agents: agents.iter().map(|agent| agent.to_string()).collect(),
        allowed,
    }
}

fn trust(things: Vec<TrustThing>) -> ProjectTrust {
    ProjectTrust {
        project: "p".into(),
        state: nexus_protocol::project_trust::TrustState::Trusted,
        by_organization: false,
        unconfirmed: false,
        things,
        more: 0,
        all_or_nothing: vec!["opencode".into()],
    }
}

/// OpenCode goes without the whole project's settings only while one of its own things is off.
#[test]
fn an_agent_that_takes_all_or_nothing_says_so_while_something_of_it_is_off() {
    let off = trust(vec![thing(&["opencode"], None)]);
    assert!(all_or_nothing(&off).is_some_and(|words| words.starts_with("OpenCode cannot")));
    assert_eq!(all_or_nothing(&trust(vec![thing(&["opencode"], Some(true))])), None);
    assert_eq!(all_or_nothing(&trust(vec![thing(&["claude"], None)])), None);
}
