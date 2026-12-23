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
