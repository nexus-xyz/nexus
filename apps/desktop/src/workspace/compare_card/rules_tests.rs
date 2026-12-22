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
    assert_eq!(
        a.actions(),
        [AttemptAction::Keep, AttemptAction::Diff, AttemptAction::Open]
    );
    assert_eq!(c.actions(), [AttemptAction::Open]);

    let mut failed = a.clone();
    failed.state = AttemptState::Failed;
    assert_eq!(failed.actions(), [AttemptAction::Diff, AttemptAction::Open]);
    failed.branch = None;
    assert_eq!(failed.actions(), [AttemptAction::Open]);
    let mut kept = a.clone();
    kept.state = AttemptState::Kept;
    assert_eq!(kept.actions(), [AttemptAction::Diff, AttemptAction::Open]);
    assert_eq!(kept.state_word(0), "Kept");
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

#[test]
fn runtime_state_keep_gating_undo_state_and_cost_visibility() {
    use nexus_workbench::event::{CompareKept, CompareUndone};

    let (mut sessions, results) = p4();
    sessions[0].updated_at = sessions[0].created_at + 42_000;
    sessions[0].cost_usd = 0.08;
    sessions[0].via = nexus_workbench::event::Via::Nexus;
    sessions[1].updated_at = sessions[1].created_at + 9_000;
    sessions[1].cost_usd = 0.12;
    sessions[1].via = nexus_workbench::event::Via::Subscription;
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    let mut card = fan_out_of("lead", "a", &refs, &results, same_prompt).expect("fan-out");
    assert!(card.is_single_task);
    assert!(card.can_discard_all(true, false));
    assert!(!card.can_discard_all(false, false));

    let a_stat = card.attempts[0].stat_line().expect("stat");
    assert!(a_stat.contains("42.0 s") && a_stat.contains("$0.08"), "{a_stat}");
    let b_stat = card.attempts[1].stat_line().expect("stat");
    assert!(b_stat.contains("9.0 s") && !b_stat.contains("$"), "{b_stat}");

    // Old host without checked-subsession-keep is blocked with the exact upgrade tooltip.
    let clean = PreviewLoad::Ready(MergePreview {
        parent_branch: Some("main".into()),
        child_snapshot: Some("reviewed".into()),
        parent_head: Some("h0".into()),
        child_head: Some("c1".into()),
        child_uncommitted: 0,
        parent_uncommitted: 0,
        status: MergePreviewStatus::Clean,
        summary: None,
        tests: None,
        result_status: None,
    });
    assert_eq!(
        keep_block_reason(false, false, Some(&clean)).as_deref(),
        Some(UPDATE_HOST_TO_KEEP)
    );
    assert!(keep_block_reason(true, true, Some(&clean)).is_some());
    assert!(keep_block_reason(true, false, None).is_some());
    assert_eq!(keep_block_reason(true, false, Some(&clean)), None);

    let conflict = PreviewLoad::Ready(MergePreview {
        status: MergePreviewStatus::Conflict {
            paths: vec!["src/file.rs".into()],
        },
        ..match clean.clone() {
            PreviewLoad::Ready(p) => p,
            _ => unreachable!(),
        }
    });
    assert!(
        keep_block_reason(true, false, Some(&conflict))
            .expect("reason")
            .contains("src/file.rs")
    );
    let uncommitted = PreviewLoad::Ready(MergePreview {
        parent_branch: Some("main".into()),
        child_snapshot: Some("reviewed".into()),
        parent_head: Some("h0".into()),
        child_head: Some("c1".into()),
        child_uncommitted: 2,
        parent_uncommitted: 0,
        status: MergePreviewStatus::ChildUncommitted { files: 2 },
        summary: None,
        tests: None,
        result_status: None,
    });
    assert_eq!(keep_block_reason(true, false, Some(&uncommitted)), None);
    assert_eq!(uncommitted_files(Some(&uncommitted)), Some(2));
    assert_eq!(commit_prompt_text(2), "Commit 2 uncommitted files and merge?");

    // Applying Keeping disables Discard all; replaying CompareKept + CompareUndone restores active state.
    apply_runtime_state(&mut card, Some("a"), None);
    assert_eq!(card.attempts[0].state, AttemptState::Keeping);
    assert_eq!(card.attempts[0].state_word(0), "Keeping…");
    assert!(!card.can_discard_all(true, false));

    let kept_a = CompareKept {
        child: "a".into(),
        branch: "nexus/a".into(),
        into: "main".into(),
        group: Some("turn-1".into()),
        before_head: "h0".into(),
        merge_commit: Some("m1".into()),
        discarded: vec!["b".into()],
    };
    let blocks = vec![
        Block::CompareResolution {
            text: "kept".into(),
            event: Box::new(CompareResolution::Kept(kept_a.clone())),
        },
        Block::CompareResolution {
            text: "undone".into(),
            event: Box::new(CompareResolution::Undone(CompareUndone {
                child: "a".into(),
                group: Some("turn-1".into()),
                before_head: "h0".into(),
                merge_commit: Some("m1".into()),
            })),
        },
    ];
    assert!(active_keeps_from_blocks(&blocks).is_empty());
    let active = active_keeps_from_blocks(&blocks[..1]);
    assert_eq!(active, vec![kept_a.clone()]);

    let mut resolved = fan_out_of("lead", "a", &refs, &results, same_prompt).expect("fan-out");
    let winner = matching_active_keep(&resolved, &active).cloned();
    apply_runtime_state(&mut resolved, None, winner.as_ref());
    assert_eq!(resolved.attempts[0].state, AttemptState::Kept);
    assert!(!resolved.can_discard_all(true, false));

    let at_merge = PreviewLoad::Ready(MergePreview {
        parent_branch: Some("main".into()),
        child_snapshot: Some("reviewed".into()),
        parent_head: Some("m1".into()),
        child_head: Some("c1".into()),
        child_uncommitted: 0,
        parent_uncommitted: 0,
        status: MergePreviewStatus::AlreadyKept { winner: "a".into() },
        summary: None,
        tests: None,
        result_status: None,
    });
    assert!(matches!(
        undo_state(&kept_a, Some(&at_merge), false),
        UndoState::Available(_)
    ));
    let resolution = CompareKept {
        merge_commit: None,
        ..kept_a.clone()
    };
    assert!(matches!(
        undo_state(&resolution, Some(&at_merge), false),
        UndoState::Available(KeepUndo { merge_commit: None, .. })
    ));
    let unavailable = PreviewLoad::Ready(MergePreview {
        status: MergePreviewStatus::Unavailable {
            reason: "settled".into(),
        },
        ..match at_merge.clone() {
            PreviewLoad::Ready(p) => p,
            _ => unreachable!(),
        }
    });
    assert_eq!(undo_state(&resolution, Some(&unavailable), false), UndoState::Hidden);
    let dirty_merge = PreviewLoad::Ready(MergePreview {
        parent_uncommitted: 1,
        ..match at_merge {
            PreviewLoad::Ready(p) => p,
            _ => unreachable!(),
        }
    });
    assert!(matches!(
        undo_state(&kept_a, Some(&dirty_merge), false),
        UndoState::Blocked { .. }
    ));
    let moved = PreviewLoad::Ready(MergePreview {
        parent_branch: Some("main".into()),
        child_snapshot: Some("reviewed".into()),
        parent_head: Some("m2".into()),
        child_head: Some("c1".into()),
        child_uncommitted: 0,
        parent_uncommitted: 0,
        status: MergePreviewStatus::AlreadyKept { winner: "a".into() },
        summary: None,
        tests: None,
        result_status: None,
    });
    assert_eq!(undo_state(&kept_a, Some(&moved), false), UndoState::Hidden);
}

#[test]
fn preview_fallback_populates_summary_tests_and_failed_status_for_quiet_compares() {
    let sessions = vec![
        session("a", Some("lead"), Some("cmp_1"), "idle", 1),
        session("b", Some("lead"), Some("cmp_1"), "idle", 2),
    ];
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    let started = nexus_workbench::event::CompareStarted {
        group: "cmp_1".into(),
        prompt: "Fix flaky test".into(),
        base: "abc".into(),
        attempts: vec!["a".into(), "b".into()],
    };
    let mut card = fan_out_from_started(&started, &refs, &HashMap::new());
    assert_eq!(card.attempts[0].summary, None);
    assert_eq!(card.attempts[1].state, AttemptState::Done);

    let previews = HashMap::from([
        (
            "a",
            PreviewLoad::Ready(MergePreview {
                parent_branch: Some("main".into()),
                child_snapshot: Some("reviewed".into()),
                parent_head: Some("h0".into()),
                child_head: Some("c1".into()),
                child_uncommitted: 0,
                parent_uncommitted: 0,
                status: MergePreviewStatus::Clean,
                summary: Some("Stabilized the checkout lock.".into()),
                tests: Some("Tests: cargo test (12 passed)".into()),
                result_status: Some(ResultStatus::Completed),
            }),
        ),
        (
            "b",
            PreviewLoad::Ready(MergePreview {
                parent_branch: Some("main".into()),
                child_snapshot: Some("reviewed".into()),
                parent_head: Some("h0".into()),
                child_head: Some("c2".into()),
                child_uncommitted: 0,
                parent_uncommitted: 0,
                status: MergePreviewStatus::UpToDate,
                summary: Some("Provider token expired.".into()),
                tests: None,
                result_status: Some(ResultStatus::Failed),
            }),
        ),
    ]);
    apply_preview_results(&mut card, |id| previews.get(id));
    assert_eq!(
        card.attempts[0].summary.as_deref(),
        Some("Stabilized the checkout lock.")
    );
    assert_eq!(card.attempts[0].tests.as_deref(), Some("Tests: cargo test (12 passed)"));
    assert_eq!(card.attempts[0].state, AttemptState::Done);
    assert!(
        card.attempts[0]
            .stat_line()
            .is_some_and(|line| line.contains("Tests: cargo test (12 passed)"))
    );
    assert_eq!(card.attempts[1].state, AttemptState::Failed);
    assert_eq!(card.attempts[1].summary.as_deref(), Some("Provider token expired."));
    assert!(card.header().contains("1 failed"), "{}", card.header());
}

#[test]
fn multi_task_agent_turn_card_is_not_single_task_and_started_card_preserves_order() {
    let (sessions, results) = p4();
    let refs: Vec<&ThreadSummary> = sessions.iter().collect();
    let task = |id: &str| Some(if id == "c" { "Other" } else { "Same" }.to_string());
    let pair = fan_out_of("lead", "a", &refs, &results, task).expect("pair");
    assert!(!pair.is_single_task);
    assert!(!pair.can_discard_all(true, false));

    let started = nexus_workbench::event::CompareStarted {
        group: "cmp_1".into(),
        prompt: "First line\nSecond line".into(),
        base: "abc".into(),
        attempts: vec!["b".into(), "a".into()],
    };
    let card = fan_out_from_started(&started, &refs, &results);
    assert!(card.is_single_task);
    let ids: Vec<&str> = card.attempts.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["b", "a"]);
}

#[test]
fn handoffs_keep_the_original_slot_and_settled_attempts_have_no_actions() {
    let mut original = session("a", Some("lead"), Some("cmp_1"), "idle", 1);
    original.archived = true;
    let mut next = session("a2", Some("lead"), Some("cmp_1"), "idle", 3);
    next.archived = true;
    let mut latest = session("a3", Some("lead"), Some("cmp_1"), "running", 4);
    for (item, id) in [(&mut next, "a"), (&mut latest, "a2")] {
        item.handoff_from = Some(nexus_workbench::event::HandoffFrom {
            thread_id: id.into(),
            title: id.into(),
            agent: SessionAgent::Claude,
        });
    }
    let mut other = session("b", Some("lead"), Some("cmp_1"), "idle", 2);
    other.aside.settled_at = Some(3);
    let started = nexus_workbench::event::CompareStarted {
        group: "cmp_1".into(),
        prompt: "Do this".into(),
        base: "head".into(),
        attempts: vec!["a".into(), "b".into()],
    };
    let card = fan_out_from_started(&started, &[&other, &next, &original, &latest], &HashMap::new());
    assert_eq!(
        card.attempts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["a3", "b"]
    );
    assert_eq!(card.stoppable(), ["a3"]);
    assert_eq!(card.attempts[1].state, AttemptState::Settled);
    assert!(card.attempts[1].actions().is_empty());
    assert!(!card.can_discard_all(true, false));
}

#[test]
fn only_a_running_codex_attempt_displays_the_retry_clock() {
    use nexus_desktop_sessions::runs::Retry;
    let mut attempt = fan_out("a").unwrap().attempts.remove(2);
    let waiting = || {
        Some(Retry {
            overloaded: true,
            deadline_ms: Some(311_000),
        })
    };
    assert_eq!(attempt.live_status(0, waiting), attempt.state_word(0));
    attempt.agent = SessionAgent::Codex;
    assert_eq!(attempt.live_status(0, waiting), "Model overloaded · Retrying in 5m 11s");
    assert_eq!(
        attempt.live_status(310_999, waiting),
        "Model overloaded · Retrying in 1s"
    );
    assert_eq!(attempt.live_status(311_001, waiting), "Model overloaded · Retrying");
    assert_eq!(
        attempt.live_status(0, || Some(Retry {
            overloaded: false,
            deadline_ms: None
        })),
        "Retrying"
    );
    assert_eq!(attempt.live_status(0, || None), attempt.state_word(0));
    for state in [AttemptState::Stopped, AttemptState::Failed, AttemptState::Done] {
        attempt.state = state;
        assert_eq!(attempt.live_status(0, waiting), attempt.state_word(0));
    }
}
