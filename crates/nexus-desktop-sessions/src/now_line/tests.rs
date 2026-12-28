use super::*;

#[test]
fn a_session_being_made_says_its_step() {
    let new = |worktree: bool, review: Option<u64>, base: Option<&str>| NewSession {
        project_id: String::new(),
        agent: nexus_workbench::event::SessionAgent::Claude,
        model: None,
        permission_mode: "default".into(),
        effort: None,
        via: nexus_workbench::event::Via::Nexus,
        provider: None,
        worktree,
        review,
        base: base.map(String::from),
        text: "Fix the login".into(),
        attachments: Default::default(),
    };
    assert_eq!(
        start_words(&new(true, None, Some("origin/release")), false),
        "Creating a worktree from release…"
    );
    assert_eq!(
        start_words(&new(true, None, None), false),
        "Creating a worktree from main…"
    );
    assert_eq!(
        start_words(&new(true, Some(123), None), false),
        "Checking out pull request #123…"
    );
    assert_eq!(
        start_words(&new(false, None, None), true),
        "Starting the cloud machine…"
    );
    assert_eq!(start_words(&new(false, None, None), false), "Starting the session…");
}

#[test]
fn a_command_approval_row_uses_the_compact_input_and_counts_as_a_command() {
    use crate::code::{self, Block};
    use nexus_desktop_models::permission_rules::needs_label;
    use nexus_workbench::event::WbEvent;
    use serde_json::json;

    let input = json!({"args":["--version"]});
    let blocks = code::blocks([(
        1,
        WbEvent::Approval {
            request_id: "fixture".into(),
            tool_use_id: None,
            tool: "Bash".into(),
            input: input.clone(),
            description: Some("Build information".into()),
            suggestions: vec![],
            parent: None,
            feature: None,
        },
    )]);
    let [approval @ Block::Approval { summary, .. }] = blocks.as_slice() else {
        panic!("expected an approval row");
    };
    assert_eq!(
        (summary.as_str(), needs_label(&[approval])),
        (input.to_string().as_str(), "1 command needs permission".into())
    );
}
