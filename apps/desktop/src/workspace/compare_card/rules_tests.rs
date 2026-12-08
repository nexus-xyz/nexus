use super::*;
use nexus_workbench::branch_changes::BranchChanges;

fn session(id: &str, parent: Option<&str>, group: Option<&str>, status: &str, created: i64) -> ThreadSummary {
    serde_json::from_value(
        serde_json::json!({"id":id,"projectId":"p","title":"Fix flaky checkout test",
        "agent":"claude","model":null,"permissionMode":"default","via":"nexus","status":status,"costUsd":0.0,
        "nexusSessions":[],"contextTokens":null,"contextWindow":null,"createdAt":created,"updatedAt":created,
        "archived":false,"parentThreadId":parent,"groupId":group,
        "worktree":{"path":"/w","branch":format!("nexus/{id}"),"base":"origin/main"}}),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

fn with_changes(mut session: ThreadSummary, added: u32, removed: u32, files: u32) -> ThreadSummary {
    if let Some(worktree) = session.worktree.as_mut() {
        worktree.changes = Some(BranchChanges {
            files: vec![],
            file_count: files,
            added,
            removed,
            uncommitted: false,
            seq: 1,
        });
    }
    session
}

fn result(id: &str, status: ResultStatus, text: &str, tests: Option<&str>) -> ReadResult {
    ReadResult {
        session_id: id.into(),
        title: "Fix flaky checkout test".into(),
        agent: SessionAgent::Claude,
        status,
        text: text.into(),
        report: false,
        branch: None,
        base: None,
        stat: None,
        tests: tests.map(str::to_string),
        files: vec![],
        more_files: 0,
    }
}

/// Board P4: three attempts, two done (one with its Tests line), one still running.
fn p4() -> (Vec<ThreadSummary>, HashMap<String, ReadResult>) {
    let sessions = vec![
        with_changes(session("a", Some("lead"), Some("turn-1"), "idle", 1), 14, 3, 1),
        with_changes(session("b", Some("lead"), Some("turn-1"), "idle", 2), 4, 1, 1),
        with_changes(session("c", Some("lead"), Some("turn-1"), "running", 3), 31, 22, 4),
        session("d", Some("lead"), Some("turn-2"), "idle", 4),
        session("e", Some("other"), Some("turn-1"), "idle", 5),
        session("lead", None, None, "idle", 0),
    ];
    let results = HashMap::from([
        (
            "a".to_string(),
            result(
                "a",
                ResultStatus::Completed,
                "\nAwaits the network idle state before asserting.\nTests: 50/50 ×20 runs",
                Some("Tests: 50/50 ×20 runs"),
            ),
        ),
        (
            "b".to_string(),
            result(
                "b",
                ResultStatus::Completed,
                "Raises the timeout to 10 s and retries once.",
                None,
            ),
        ),
    ]);
    (sessions, results)
}

fn fan_out(child: &str) -> Option<FanOut> {
    let (sessions, results) = p4();
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    fan_out_of("lead", child, &refs, &results)
}

#[test]
fn a_start_session_answer_names_the_session_it_started_for_any_agents_spelling() {
    let answer = r#"{"choice":"new","session_id":"t_1","branch":"nexus/x","status":"starting"}"#;
    assert_eq!(
        started_session("mcp__nexus_app__start_session", Some(answer)),
        Some("t_1".into())
    );
    assert_eq!(
        started_session("nexus_app.start_session", Some(answer)),
        Some("t_1".into())
    );
    assert_eq!(started_session("mcp__nexus_app__message_session", Some(answer)), None);
    assert_eq!(
        started_session("mcp__nexus_app__start_session", Some(r#"{"choice":"here"}"#)),
        None
    );
    assert_eq!(started_session("mcp__nexus_app__start_session", Some("not json")), None);
    assert_eq!(started_session("mcp__nexus_app__start_session", None), None);
}

#[test]
fn siblings_of_one_turn_make_one_card_on_the_first_attempts_row() {
    let card = fan_out("b").unwrap_or_else(|| panic!("no fan-out"));
    assert_eq!(card.group, "turn-1");
    let ids: Vec<&str> = card.attempts.iter().map(|attempt| attempt.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert!(matches!(slot(fan_out("a"), "a"), Some(CompareSlot::Card(_))));
    assert_eq!(slot(fan_out("b"), "b"), Some(CompareSlot::Folded));
    // A lone subsession of its turn, a root, and a session nobody knows have no card.
    assert_eq!(fan_out("d"), None);
    assert_eq!(fan_out("lead"), None);
    assert_eq!(fan_out("zzz"), None);
    assert_eq!(slot(None, "d"), None);
}

#[test]
fn the_header_counts_the_attempts_and_the_done_ones_and_stop_all_takes_the_running() {
    let card = fan_out("a").unwrap_or_else(|| panic!("no fan-out"));
    assert_eq!(card.header(), "Fix flaky checkout test · 3 attempts · 2 done");
    assert_eq!(card.stoppable(), vec!["c".to_string()]);
    let mut failed = card.clone();
    failed.attempts[1].state = AttemptState::Failed;
    failed.attempts[2].state = AttemptState::Done;
    assert_eq!(
        failed.header(),
        "Fix flaky checkout test · 3 attempts · 2 done · 1 failed"
    );
    assert!(failed.stoppable().is_empty());
}

#[test]
fn each_row_says_its_numbers_and_offers_what_its_state_allows() {
    let card = fan_out("a").unwrap_or_else(|| panic!("no fan-out"));
    let [a, b, c] = &card.attempts[..] else {
        panic!("three attempts")
    };
    assert_eq!(
        a.summary.as_deref(),
        Some("Awaits the network idle state before asserting.")
    );
    assert_eq!(
        a.stat_line().as_deref(),
        Some("+14 −3 · 1 file · Tests: 50/50 ×20 runs")
    );
    assert_eq!(b.stat_line().as_deref(), Some("+4 −1 · 1 file"));
    assert_eq!(c.stat_line().as_deref(), Some("+31 −22 so far"));
    assert_eq!(c.state_word(3 + 6 * 60_000), "running · 6m");
    assert_eq!(a.state_word(0), "");
    assert_eq!(a.actions(), [AttemptAction::Keep, AttemptAction::Diff]);
    assert_eq!(c.actions(), [AttemptAction::Open]);

    let mut failed = a.clone();
    failed.state = AttemptState::Failed;
    assert_eq!(failed.actions(), [AttemptAction::Diff]);
    failed.branch = None;
    assert_eq!(failed.actions(), [AttemptAction::Open]);
    let mut gone = a.clone();
    gone.state = AttemptState::Discarded;
    assert!(gone.actions().is_empty());
    assert_eq!(gone.state_word(0), "Discarded");
}

#[test]
fn an_attempts_state_follows_its_status_then_its_last_result() {
    let idle = session("a", Some("lead"), Some("g"), "idle", 1);
    let failed = result("a", ResultStatus::Failed, "x", None);
    let stopped = result("a", ResultStatus::Stopped, "x", None);
    assert_eq!(state_of(&idle, None), AttemptState::Done);
    assert_eq!(state_of(&idle, Some(&failed)), AttemptState::Failed);
    assert_eq!(state_of(&idle, Some(&stopped)), AttemptState::Stopped);
    assert_eq!(
        state_of(&session("a", None, None, "approval", 1), None),
        AttemptState::NeedsYou
    );
    assert_eq!(
        state_of(&session("a", None, None, "starting", 1), None),
        AttemptState::Running
    );
    assert_eq!(
        state_of(&session("a", None, None, "error", 1), None),
        AttemptState::Failed
    );
    assert_eq!(
        state_of(&session("a", None, None, "interrupted", 1), None),
        AttemptState::Stopped
    );
    let archived = ThreadSummary {
        archived: true,
        ..session("a", None, None, "running", 1)
    };
    assert_eq!(state_of(&archived, None), AttemptState::Discarded);
}
