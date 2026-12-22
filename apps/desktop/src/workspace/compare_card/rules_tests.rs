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
        turn_end: None,
        availability: Default::default(),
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

/// One task sent to every subsession, as P4's three attempts were.
fn same_prompt(_: &str) -> Option<String> {
    Some("Fix the flaky checkout test".into())
}

fn fan_out(child: &str) -> Option<FanOut> {
    let (sessions, results) = p4();
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    fan_out_of("lead", child, &refs, &results, same_prompt)
}

#[test]
fn one_turn_on_different_tasks_draws_no_compare_card() {
    // Board P2: a turn that starts a subsession per task leaves each its own subsession card.
    let (sessions, results) = p4();
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    let task = |id: &str| Some(format!("Task for {id}"));
    for child in ["a", "b", "c"] {
        assert_eq!(fan_out_of("lead", child, &refs, &results, task), None);
    }
    // An unknown prompt (its row not in this transcript) groups nothing.
    assert_eq!(fan_out_of("lead", "a", &refs, &results, |_| None), None);
}

#[test]
fn one_task_sent_three_times_draws_one_card_and_another_task_of_the_turn_stays_out() {
    let (sessions, results) = p4();
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    let card = fan_out_of("lead", "a", &refs, &results, same_prompt).unwrap_or_else(|| panic!("no fan-out"));
    assert_eq!(card.attempts.len(), 3);
    assert!(matches!(slot(Some(card), "a"), Some(CompareSlot::Card(_))));
    // "c" got another task in the same turn: "a" and "b" make the card, "c" keeps its own card.
    let task = |id: &str| Some(if id == "c" { "Write the changelog" } else { "Fix it" }.to_string());
    let pair = fan_out_of("lead", "b", &refs, &results, task).unwrap_or_else(|| panic!("no fan-out"));
    let ids: Vec<&str> = pair.attempts.iter().map(|attempt| attempt.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(fan_out_of("lead", "c", &refs, &results, task), None);
}

#[test]
fn the_prompt_is_read_from_the_start_session_input_trimmed() {
    assert_eq!(
        prompt_of(&serde_json::json!({"agent": "codex", "prompt": "  Fix it\n"})),
        Some("Fix it")
    );
    assert_eq!(prompt_of(&serde_json::json!({"prompt": "   "})), None);
    assert_eq!(prompt_of(&serde_json::json!({"agent": "codex"})), None);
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

fn checks(words: &[(&str, CheckWord)]) -> HashMap<String, AttemptCheck> {
    words
        .iter()
        .map(|(id, word)| {
            (
                id.to_string(),
                AttemptCheck {
                    thread_id: id.to_string(),
                    word: *word,
                    tested_commit: None,
                    head: None,
                    reason: None,
                    recommended: None,
                },
            )
        })
        .collect()
}

#[test]
fn with_verified_fan_out_on_the_verdict_moves_to_the_head_and_replaces_the_agents_tests_line() {
    let card = fan_out("a")
        .unwrap_or_else(|| panic!("no fan-out"))
        .with_checks(&checks(&[("a", CheckWord::Failed), ("b", CheckWord::Stale)]));
    let [a, b, c] = &card.attempts[..] else {
        panic!("three attempts")
    };
    // "a" claimed 50/50: Nexus's verdict is what the head says, and the numbers line keeps no claim.
    assert_eq!(a.stat_line().as_deref(), Some("+14 −3 · 1 file"));
    assert_eq!(a.head_word(0), ("Failed".to_string(), Tone::Failed));
    assert_eq!(b.head_word(0), ("Stale".to_string(), Tone::Stale));
    // Still working: its state word stays, and no verdict shows yet.
    assert_eq!(c.stat_line().as_deref(), Some("+31 −22 so far"));
    assert_eq!(c.head_word(3 + 6 * 60_000), ("running · 6m".to_string(), Tone::Faint));
    // Without the flag nothing changes: the claim stays (see the test above).
    let off = fan_out("a").unwrap_or_else(|| panic!("no fan-out"));
    assert_eq!(
        off.attempts[0].stat_line().as_deref(),
        Some("+14 −3 · 1 file · Tests: 50/50 ×20 runs")
    );
}

#[test]
fn check_all_queues_the_done_attempts_that_have_no_check_in_flight_or_passed_on_the_head() {
    let card = fan_out("a").unwrap_or_else(|| panic!("no fan-out"));
    // Nothing read yet: "a" and "b" are done, "c" still works.
    assert_eq!(card.clone().with_checks(&checks(&[])).checkable(), ["a", "b"]);
    let some = card.with_checks(&checks(&[("a", CheckWord::Passed), ("b", CheckWord::Checking)]));
    assert!(some.checkable().is_empty());
    assert_eq!(some.in_flight(), ["b"]);
    let stale = fan_out("a")
        .unwrap_or_else(|| panic!("no fan-out"))
        .with_checks(&checks(&[("a", CheckWord::Stale), ("b", CheckWord::CouldNotRun)]));
    assert_eq!(stale.checkable(), ["a", "b"]);
    assert!(stale.in_flight().is_empty());
}

#[test]
fn a_discarded_attempt_says_discarded_not_its_verdict() {
    let mut card = fan_out("a")
        .unwrap_or_else(|| panic!("no fan-out"))
        .with_checks(&checks(&[("b", CheckWord::Passed)]));
    for attempt in &mut card.attempts {
        attempt.state = AttemptState::Discarded;
    }
    assert_eq!(card.attempts[0].head_word(0), ("Discarded".to_string(), Tone::Faint));
    assert_eq!(card.attempts[1].head_word(0), ("Discarded".to_string(), Tone::Faint));
}

#[test]
fn the_judges_pick_shows_on_a_finished_attempt_only() {
    let pick = JudgePick {
        reason: "Smaller diff.".into(),
        judge: "Codex".into(),
    };
    let mut read = checks(&[("a", CheckWord::Passed), ("b", CheckWord::Passed)]);
    if let Some(check) = read.get_mut("b") {
        check.recommended = Some(pick.clone());
    }
    let mut card = fan_out("a").unwrap_or_else(|| panic!("no fan-out")).with_checks(&read);
    assert_eq!(card.attempts[0].judge_pick(), None);
    assert_eq!(card.attempts[1].judge_pick(), Some(&pick));
    // Once the sibling was kept, this one is discarded: nothing is offered any more.
    card.attempts[1].state = AttemptState::Discarded;
    assert_eq!(card.attempts[1].judge_pick(), None);
    // A read with no pick (it went stale, or none was asked) clears it.
    let card = card.with_checks(&checks(&[("b", CheckWord::Passed)]));
    assert_eq!(card.attempts[1].recommended, None);
}

#[test]
fn only_the_attempts_of_a_fan_out_with_a_branch_of_their_own_are_read() {
    let (mut sessions, _) = p4();
    // "d" is alone in its turn and "e" belongs to another parent. "b" reviews a pull request: nothing of its own.
    if let Some(worktree) = sessions[1].worktree.as_mut() {
        worktree.review = Some(nexus_workbench::event::Review {
            number: 7,
            url: "https://example.test/pull/7".into(),
        });
    }
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    assert_eq!(fan_out_members("lead", &refs), ["a", "c"]);
    assert!(fan_out_members("nobody", &refs).is_empty());
}

#[test]
fn an_attempt_no_check_has_seen_reads_as_not_checked() {
    let card = fan_out("a")
        .unwrap_or_else(|| panic!("no fan-out"))
        .with_checks(&checks(&[]));
    assert_eq!(card.attempts[0].head_word(0), ("Not checked".to_string(), Tone::Faint));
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
