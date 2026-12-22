use serde_json::json;

use super::*;
use PermissionMode::{Auto, BypassPermissions, Default as Ask};

fn session(agent: SessionAgent, mode: PermissionMode) -> ThreadSummary {
    let mut summary = crate::store::test_record("s1", "org1").summary;
    summary.agent = agent;
    summary.permission_mode = mode;
    summary
}

/// The events one after another, at 1, 2, 3 and so on.
fn log(events: Vec<WbEvent>) -> Vec<StoredEvent> {
    let stored = |(at, event)| StoredEvent {
        thread_id: "s1".into(),
        seq: at,
        at,
        event,
    };
    (1..).zip(events).map(stored).collect()
}

fn call(id: &str, command: &str) -> WbEvent {
    WbEvent::Tool {
        id: id.into(),
        name: "Bash".into(),
        input: json!({ "command": command }),
        parent: None,
    }
}

fn ask(id: &str, request: &str) -> WbEvent {
    WbEvent::Approval {
        request_id: request.into(),
        tool_use_id: Some(id.into()),
        tool: "Bash".into(),
        input: json!({ "command": "rm x" }),
        description: None,
        suggestions: vec![],
        parent: None,
    }
}

fn answer(request: &str, decision: Decision) -> WbEvent {
    WbEvent::ApprovalResolved {
        request_id: request.into(),
        decision,
        message: None,
    }
}

fn result(id: &str, is_error: bool) -> WbEvent {
    WbEvent::ToolResult {
        id: id.into(),
        output: "the secret output".into(),
        images: vec![],
        is_error,
        truncated: false,
        parent: None,
    }
}

fn mode(agent: SessionAgent, mode: PermissionMode) -> WbEvent {
    WbEvent::ModeChanged {
        agent,
        mode,
        text: String::new(),
    }
}

/// Whether the person was asked, the answer, who gave it, and whether the call failed.
type Answer = (Option<bool>, Option<Decision>, Option<DecidedBy>, Option<bool>);

fn answers(actions: &[Action]) -> Vec<Answer> {
    let tool = |action: &Action| match &action.what {
        What::Tool {
            asked,
            decision,
            decided_by,
            failed,
            ..
        } => Some((*asked, *decision, *decided_by, *failed)),
        _ => None,
    };
    actions.iter().filter_map(tool).collect()
}

#[test]
fn each_call_is_one_action_with_its_answer_whichever_came_first() {
    let events = log(vec![
        call("a", "ls"),
        result("a", false),
        call("b", "rm x"),
        ask("b", "r1"),
        answer("r1", Decision::Allow),
        result("b", true),
        // The ask comes before the call, and a refused call never runs.
        ask("c", "r2"),
        answer("r2", Decision::Deny),
        call("c", "rm x"),
        ask("d", "r3"),
        answer("r3", Decision::Expired),
        ask("e", "r4"),
    ]);
    let actions = actions(&session(SessionAgent::Claude, Ask), &events, &[]);
    let person = Some(DecidedBy::Person);
    assert_eq!(
        answers(&actions),
        [
            (Some(false), None, None, Some(false)),
            (Some(true), Some(Decision::Allow), person, Some(true)),
            (Some(true), Some(Decision::Deny), person, None),
            (Some(true), Some(Decision::Expired), None, None),
            (Some(true), None, None, None),
        ]
    );
    assert_eq!(
        actions.iter().map(|action| action.at).collect::<Vec<_>>(),
        [1, 3, 7, 10, 12]
    );
}

#[test]
fn an_action_keeps_the_mode_and_the_agent_it_ran_in() {
    let limit = NoticeKind::OrgLimit {
        from: BypassPermissions,
        to: Ask,
    };
    let events = log(vec![
        call("a", "ls"),
        limit.notice("Your organization limits…"),
        call("b", "ls"),
        mode(SessionAgent::Claude, Auto),
        call("c", "ls"),
        WbEvent::AgentSwitched {
            from: SessionAgent::Claude,
            to: SessionAgent::Codex,
            text: String::new(),
            left: None,
        },
        call("d", "ls"),
    ]);
    let actions = actions(&session(SessionAgent::Codex, Ask), &events, &[]);
    let at = |index: usize| (actions[index].agent, actions[index].mode);
    assert_eq!(at(0), (SessionAgent::Claude, Some(BypassPermissions)));
    assert_eq!(
        actions[1].what,
        What::LimitApplied {
            from: BypassPermissions
        }
    );
    assert_eq!(at(1), (SessionAgent::Claude, Some(Ask)));
    assert_eq!(at(2), (SessionAgent::Claude, Some(Ask)));
    assert_eq!(at(4), (SessionAgent::Claude, Some(Auto)));
    assert_eq!(actions[6].agent, SessionAgent::Codex);
}

/// A mode change says what the mode became, not what it was.
#[test]
fn the_mode_before_the_first_change_is_unknown() {
    let events = log(vec![call("a", "ls"), mode(SessionAgent::Claude, Auto), call("b", "ls")]);
    let modes: Vec<_> = actions(&session(SessionAgent::Claude, Auto), &events, &[])
        .iter()
        .map(|action| action.mode)
        .collect();
    assert_eq!(modes, [None, Some(Auto), Some(Auto)]);
}

#[test]
fn an_ask_that_a_higher_mode_answered_is_not_the_persons() {
    let events = log(vec![
        call("a", "rm x"),
        ask("a", "r1"),
        mode(SessionAgent::Nexus, Auto),
        answer("r1", Decision::Allow),
    ]);
    let actions = actions(&session(SessionAgent::Nexus, Auto), &events, &[]);
    assert_eq!(
        answers(&actions),
        [(Some(true), Some(Decision::Allow), Some(DecidedBy::Mode), None)]
    );
}

#[test]
fn a_line_has_no_conversation_in_it() {
    let events = log(vec![
        WbEvent::Text {
            id: "t".into(),
            text: "the secret plan".into(),
            parent: None,
        },
        call("a", "ls"),
        result("a", false),
    ]);
    let mut summary = session(SessionAgent::Claude, Ask);
    summary.title = "the secret title".into();
    let actions = actions(&summary, &events, &[]);
    let lines = serde_json::to_value(&actions).expect("json");
    assert_eq!(
        lines,
        json!([{
            "at": 2, "session": "s1", "agent": "claude", "mode": "default", "event": "tool", "tool": "Bash",
            "asked": false, "decision": null, "decidedBy": null, "failed": false, "target": "ls",
        }])
    );
}

#[test]
fn a_target_reads_under_each_agents_name_for_it() {
    assert_eq!(
        target(&json!({ "command": ["git", "push"] })).as_deref(),
        Some("git push")
    );
    assert_eq!(
        target(&json!({ "file_path": "/a", "content": "x" })).as_deref(),
        Some("/a")
    );
    assert_eq!(
        target(&json!({ "url": "https://example.com" })).as_deref(),
        Some("https://example.com")
    );
    assert_eq!(target(&json!({ "todos": [] })), None);
}

/// A call to the shared terminal, as Claude Code names it.
fn terminal_call(id: &str, command: &str) -> WbEvent {
    WbEvent::Tool {
        id: id.into(),
        name: "mcp__nexus_app__terminal_run".into(),
        input: json!({ "command": command, "request_id": format!("request-{id}") }),
        parent: None,
    }
}

fn staged(id: &str, sent: &str, answer: TerminalAnswer) -> TerminalCommand {
    TerminalCommand {
        request_id: format!("request-{id}"),
        sent: sent.into(),
        command: sent.into(),
        shell: false,
        answer,
    }
}

/// The session log has no ask for these: Nexus allows Claude Code's own, because its terminal asks next.
#[test]
fn a_terminal_command_has_the_answer_the_person_gave_in_the_terminal() {
    use TerminalAnswer::*;
    let answers_to = [
        ("a", Run),
        ("b", Declined),
        ("c", Waiting),
        ("d", Cancelled),
        ("e", Refused),
        ("f", NotAsked),
    ];
    let events = log(answers_to.iter().map(|(id, _)| terminal_call(id, "make")).collect());
    let history: Vec<_> = answers_to
        .iter()
        .map(|(id, answer)| staged(id, "make", *answer))
        .collect();
    let person = Some(DecidedBy::Person);
    assert_eq!(
        answers(&actions(&session(SessionAgent::Claude, Ask), &events, &history)),
        [
            (Some(true), Some(Decision::Allow), person, None),
            (Some(true), Some(Decision::Deny), person, None),
            (Some(true), None, None, None),
            (Some(true), Some(Decision::Expired), None, None),
            (Some(false), Some(Decision::Deny), Some(DecidedBy::Mode), None),
            (Some(false), None, None, None),
        ]
    );
}

#[test]
fn a_terminal_command_that_its_history_does_not_have_is_unknown() {
    let events = log(vec![
        terminal_call("a", "make"),
        // Its id already named another command, so the terminal refused it.
        terminal_call("b", "make"),
        result("b", true),
    ]);
    let history = [staged("b", "rm x", TerminalAnswer::Run)];
    let read = |mode| answers(&actions(&session(SessionAgent::Claude, mode), &events, &history));
    assert_eq!(
        read(Ask),
        [(None, None, None, None), (Some(false), None, None, Some(true))]
    );
    // Auto starts a command without a question.
    assert_eq!(read(Auto)[0], (Some(false), None, None, None));
}

#[test]
fn a_command_the_person_edited_reads_as_it_ran() {
    let events = log(vec![terminal_call("a", "rm -r build")]);
    let mut edited = staged("a", "rm -r build", TerminalAnswer::Run);
    edited.command = "rm -r build/cache".into();
    let actions = actions(&session(SessionAgent::Claude, Ask), &events, &[edited]);
    assert!(matches!(&actions[0].what, What::Tool { target: Some(ran), .. } if ran == "rm -r build/cache"));
}

/// Nexus asks about these on a card and keeps no record of it, so the log must not say that nobody was asked.
#[test]
fn a_call_that_nexus_asks_about_on_a_card_does_not_read_as_not_asked() {
    let asked = |name: &str| {
        let call = WbEvent::Tool {
            id: "a".into(),
            name: name.into(),
            input: json!({}),
            parent: None,
        };
        let session = session(SessionAgent::Claude, Ask);
        answers(&actions(&session, &log(vec![call, result("a", false)]), &[]))[0].0
    };
    for card in [
        "mcp__nexus_app__start_session",
        "nexus_app_start_session",
        "mcp__nexus_app__do_app_action",
    ] {
        assert_eq!(asked(card), None, "{card}");
    }
    for other in ["mcp__nexus_app__list_sessions", "mcp__other__start_session", "Write"] {
        assert_eq!(asked(other), Some(false), "{other}");
    }
}

/// The switch to a mode that asks allows Claude Code's open ask, and the terminal asks instead.
#[test]
fn an_ask_that_moved_to_the_terminal_is_answered_there() {
    let ask = WbEvent::Approval {
        request_id: "r1".into(),
        tool_use_id: Some("a".into()),
        tool: "mcp__nexus_app__terminal_run".into(),
        input: json!({ "command": "make", "request_id": "request-a" }),
        description: None,
        suggestions: vec![],
        parent: None,
    };
    let events = log(vec![
        ask,
        mode(SessionAgent::Claude, Ask),
        answer("r1", Decision::Allow),
        terminal_call("a", "make"),
    ]);
    let read = |history: &[TerminalCommand]| answers(&actions(&session(SessionAgent::Claude, Ask), &events, history));
    assert_eq!(
        read(&[staged("a", "make", TerminalAnswer::Declined)]),
        [(Some(true), Some(Decision::Deny), Some(DecidedBy::Person), None)]
    );
}

#[test]
fn the_terminal_is_known_by_every_agents_name_for_it() {
    for name in [
        "terminal_run",
        "mcp__nexus_app__terminal_run",
        "nexus_app.terminal_run",
        "nexus_app/terminal_run",
        "nexus_app__terminal_run",
        "nexus_app_terminal_run",
    ] {
        assert_eq!(terminal_tool(name), Some("terminal_run"), "{name}");
    }
    for name in ["Bash", "mcp__custom__terminal_run", "my_terminal_run", "nexus_app_list"] {
        assert_eq!(terminal_tool(name), None, "{name}");
    }
}
