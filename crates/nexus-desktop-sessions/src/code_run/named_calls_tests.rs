use super::*;

fn page() -> Value {
    json!({
        "projectId": "p_1", "agent": "claude", "model": "opus", "permissionMode": "plan", "effort": "high",
        "via": "nexus", "text": "Answer the comments", "images": [], "files": [], "worktree": null,
    })
}

/// What a page's comments ask for is a new session in the project's folder, with the choices of the form.
#[test]
fn a_named_start_keeps_each_choice() {
    let new = new_session(&page()).expect("a new session");
    assert_eq!((new.project_id.as_str(), new.agent), ("p_1", SessionAgent::Claude));
    assert_eq!((new.model.as_deref(), new.effort), (Some("opus"), Some(Effort::High)));
    assert_eq!((new.permission_mode.as_str(), new.via), ("plan", Via::Nexus));
    assert_eq!(new.text, "Answer the comments");
    assert!(!new.worktree);
}

/// A choice without a word in a new session is never dropped: the older way takes the whole call.
#[test]
fn a_named_start_that_asks_for_more_goes_the_older_way() {
    for (name, value) in [
        ("requestId", json!("r_1")),
        ("fast", json!(true)),
        ("orchestration", json!(true)),
        ("name", json!("docs")),
        ("worktree", json!({})),
        ("effort", json!("no such effort")),
        ("agent", json!("no such agent")),
    ] {
        let mut args = page();
        args[name] = value;
        assert!(new_session(&args).is_none(), "{name}");
    }
}
