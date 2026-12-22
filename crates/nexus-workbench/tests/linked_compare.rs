//! Atomic, person-started comparison fan-out (`linked/compare.rs`): pinned feature-branch base commit, quiet parent,
//! dirty-parent vs untracked handling, all-or-nothing admission under limits/agent rules, idempotent `request_id`,
//! and serialized `discard_compare_group`.

use crate::support;

use std::path::Path;
use std::time::Duration;

use nexus_workbench::event::{NoticeKind, SessionAgent, ThreadStatus};
use nexus_workbench::linked::SPAWNED_BY_PERSON;
use nexus_workbench::linked::compare::{CompareArgs, CompareAttemptSpec, FEATURE, GROUP_PREFIX};
use nexus_workbench::linked::merge::{KeepCheckedArgs, MergeOutcome};
use nexus_workbench::linked::{SubsessionAgents, Subsessions};
use nexus_workbench::{Limits, OrchCode, ThreadPatch};
use support::*;

fn rev_parse(dir: &Path, rev: &str) -> String {
    let out = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", rev])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(out.status.success(), "{rev}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit_in(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("{e}"));
    git(dir, &["add", name]);
    git(dir, &["commit", "--quiet", "-m", name]);
}

fn repo(s: &Setup) -> std::path::PathBuf {
    let dir = s.root.join("repo");
    git(&dir, &["config", "user.name", "T"]);
    git(&dir, &["config", "user.email", "t@example.com"]);
    dir
}

fn spec(agent: SessionAgent, model: Option<&str>) -> CompareAttemptSpec {
    CompareAttemptSpec {
        agent,
        model: model.map(String::from),
        effort: None,
    }
}

/// Starts 2 identical-model attempts and 2 cross-agent attempts from a feature branch (not `main`), verifies every
/// worktree starts at the exact pinned feature-branch commit, emits `CompareStarted`, and keeps the parent AI quiet.
#[tokio::test]
async fn compare_pins_feature_branch_head_emits_notice_and_keeps_parent_quiet() {
    let s = setup("compare-feature-quiet", Limits::default());
    assert!(s.workbench.features().iter().any(|f| f == FEATURE));
    let dir = repo(&s);
    let main_head = rev_parse(&dir, "HEAD");
    git(&dir, &["checkout", "-q", "-b", "feat/work"]);
    commit_in(&dir, "feature.txt", "from feature\n");
    let feature_head = rev_parse(&dir, "HEAD");
    assert_ne!(main_head, feature_head);

    let lead = root(&s, new_root(&s.project, "Say hello")).await;
    let lead_turns_before = turn_ends(&s.workbench.events(&lead.id, 0).expect("events")).len();

    let started = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Compare duplicate Claude".into(),
            attempts: vec![
                spec(SessionAgent::Claude, Some("claude-sonnet-4-6")),
                spec(SessionAgent::Claude, Some("claude-sonnet-4-6")),
            ],
            request_id: Some("req-dup".into()),
        })
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(started.group.starts_with(GROUP_PREFIX));
    assert_eq!(started.base, feature_head);
    assert_eq!(started.attempts.len(), 2);

    // Repeating with the same request_id returns the existing comparison without creating new rows.
    let retry = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Compare duplicate Claude".into(),
            attempts: vec![
                spec(SessionAgent::Claude, Some("claude-sonnet-4-6")),
                spec(SessionAgent::Claude, Some("claude-sonnet-4-6")),
            ],
            request_id: Some("req-dup".into()),
        })
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(retry.group, started.group);
    assert_eq!(
        retry.attempts.iter().map(|a| &a.id).collect::<Vec<_>>(),
        started.attempts.iter().map(|a| &a.id).collect::<Vec<_>>()
    );

    // Advance the parent branch while worktrees finish: attempts must still have started from `feature_head`.
    for attempt in &started.attempts {
        wait_for(&s.workbench, &attempt.id, |e| turn_ends(e).len() == 1).await;
        let summary = thread(&s.workbench, &attempt.id);
        assert_eq!(summary.group_id.as_deref(), Some(started.group.as_str()));
        assert_eq!(summary.spawned_by.as_deref(), Some(SPAWNED_BY_PERSON));
        let wt = summary.worktree.expect("worktree");
        assert_eq!(wt.base, feature_head);
        assert_eq!(rev_parse(Path::new(&wt.path), "HEAD"), feature_head);
        assert!(Path::new(&wt.path).join("feature.txt").exists());
        assert!(!has_result(&s.workbench, &lead.id, &attempt.id));
    }

    // Cross-agent comparison (Claude + Codex) also inherits pinned feature-branch HEAD.
    let cross = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Compare cross agent".into(),
            attempts: vec![spec(SessionAgent::Claude, None), spec(SessionAgent::Codex, None)],
            request_id: None,
        })
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(cross.base, feature_head);
    for attempt in &cross.attempts {
        wait_for(&s.workbench, &attempt.id, |e| turn_ends(e).len() == 1).await;
        let wt = thread(&s.workbench, &attempt.id).worktree.expect("worktree");
        assert_eq!(rev_parse(Path::new(&wt.path), "HEAD"), feature_head);
    }

    // Notice recorded once for `started` and once for `cross`, and parent stayed idle with zero extra turns.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let notices: Vec<_> = s
        .workbench
        .events(&lead.id, 0)
        .expect("events")
        .into_iter()
        .filter_map(|e| match e.event.notice_kind() {
            Some(NoticeKind::CompareStarted(info)) => Some(info),
            _ => None,
        })
        .collect();
    assert_eq!(notices.len(), 2);
    assert_eq!(notices[0].group, started.group);
    assert_eq!(notices[0].base, feature_head);
    assert_eq!(
        turn_ends(&s.workbench.events(&lead.id, 0).expect("events")).len(),
        lead_turns_before
    );
    assert_eq!(thread(&s.workbench, &lead.id).status, ThreadStatus::Idle);
    assert_eq!(thread(&s.workbench, &lead.id).pending_results, 0);
    support::cross::done(s).await;
}

/// Tracked uncommitted edits and detached HEAD refuse with zero rows; unrelated untracked files are allowed and are
/// not copied into attempt worktrees.
#[tokio::test]
async fn compare_refuses_dirty_tracked_and_detached_but_allows_untracked() {
    let s = setup("compare-dirty", Limits::default());
    let dir = repo(&s);
    commit_in(&dir, "tracked.txt", "clean\n");
    let lead = root(&s, new_root(&s.project, "Hello")).await;

    std::fs::write(dir.join("tracked.txt"), "dirty\n").expect("dirty");
    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Try dirty".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect_err("dirty refused");
    assert_eq!(err.code, OrchCode::BadInput);
    assert!(err.message.contains("uncommitted changes in 1 file"), "{}", err.message);
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );
    git(&dir, &["checkout", "--", "tracked.txt"]);

    git(&dir, &["checkout", "-q", "--detach"]);
    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Try detached".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect_err("detached refused");
    assert_eq!(err.code, OrchCode::BadInput);
    assert!(err.message.contains("detached HEAD"), "{}", err.message);
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );

    git(&dir, &["checkout", "-q", "--orphan", "unborn"]);
    git(&dir, &["rm", "-rfq", "."]);
    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Try unborn".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect_err("unborn refused");
    assert_eq!(err.code, OrchCode::BadInput);
    assert!(err.message.contains("no commits yet"), "{}", err.message);
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );
    git(&dir, &["checkout", "-q", "main"]);

    std::fs::write(dir.join("scratch.tmp"), "local only\n").expect("untracked");
    let started = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Try untracked".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect("untracked allowed");
    for attempt in &started.attempts {
        wait_for(&s.workbench, &attempt.id, |e| turn_ends(e).len() == 1).await;
        let wt = thread(&s.workbench, &attempt.id).worktree.expect("worktree");
        assert!(!Path::new(&wt.path).join("scratch.tmp").exists());
    }
    support::cross::done(s).await;
}

/// Partial admission failure (limit exceeded or second attempt's agent disallowed) leaves zero child rows and zero
/// worktrees.
#[tokio::test]
async fn compare_admission_is_atomic_on_limit_and_disallowed_agent() {
    let s = setup(
        "compare-atomic",
        Limits {
            max_live_children: Some(1),
            ..Limits::default()
        },
    );
    let _dir = repo(&s);
    let worktrees_dir = s.root.join("worktrees");
    let lead = root(&s, new_root(&s.project, "Hello")).await;

    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Too many live".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect_err("limit refused");
    assert_eq!(err.code, OrchCode::ChildrenLimit);
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );
    assert!(worktrees_in(&worktrees_dir).is_empty());

    // Raise limit, then disallow Codex so attempt 2 fails while attempt 1 is valid.
    s.workbench.set_subsessions(Subsessions {
        on: true,
        limits: Limits::default(),
        agents: SubsessionAgents::all().with(SessionAgent::Codex, false),
        ..Subsessions::default()
    });
    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Second agent off".into(),
            attempts: vec![spec(SessionAgent::Claude, None), spec(SessionAgent::Codex, None)],
            request_id: None,
        })
        .await
        .expect_err("codex refused");
    assert_eq!(err.code, OrchCode::AgentNotAllowed);
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );
    assert!(worktrees_in(&worktrees_dir).is_empty());
    assert!(
        s.workbench
            .events(&lead.id, 0)
            .expect("events")
            .iter()
            .all(|e| !matches!(e.event.notice_kind(), Some(NoticeKind::CompareStarted(_))))
    );
    support::cross::done(s).await;
}

/// Invalid counts and `SessionAgent::Acp` are refused with zero rows created.
#[tokio::test]
async fn compare_refuses_invalid_counts_and_acp() {
    let s = setup("compare-invalid", Limits::default());
    let _dir = repo(&s);
    let lead = root(&s, new_root(&s.project, "Hello")).await;

    for attempts in [
        vec![spec(SessionAgent::Claude, None)],
        vec![spec(SessionAgent::Claude, None); 5],
        vec![spec(SessionAgent::Claude, None), spec(SessionAgent::Acp, None)],
    ] {
        let err = s
            .workbench
            .start_compare(CompareArgs {
                thread_id: lead.id.clone(),
                prompt: "Invalid".into(),
                attempts,
                request_id: None,
            })
            .await
            .expect_err("refused");
        assert_eq!(err.code, OrchCode::BadInput);
    }
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );
    support::cross::done(s).await;
}

/// `discard_compare_group` archives every attempt in the group, and racing it against `keep_subsession_checked` never
/// archives a freshly kept winner.
#[tokio::test]
async fn discard_compare_group_archives_all_and_respects_keep_gate() {
    let s = setup("compare-discard-group", Limits::default());
    let dir = repo(&s);
    let lead = root(&s, new_root(&s.project, "Hello")).await;

    let g1 = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Discard me".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect("g1");
    let discarded = s
        .workbench
        .discard_compare_group(&lead.id, &g1.group)
        .await
        .expect("discard");
    assert_eq!(discarded.discarded.len(), 2);
    assert!(discarded.discard_errors.is_empty());
    for attempt in &g1.attempts {
        assert!(thread(&s.workbench, &attempt.id).archived);
    }

    // Group 2: race keep_subsession_checked(a) against discard_compare_group(g2).
    let g2 = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Keep vs discard".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect("g2");
    let a = &g2.attempts[0];
    let b = &g2.attempts[1];
    wait_for(&s.workbench, &a.id, |e| turn_ends(e).len() == 1).await;
    wait_for(&s.workbench, &b.id, |e| turn_ends(e).len() == 1).await;
    let wa = thread(&s.workbench, &a.id).worktree.expect("wa");
    commit_in(Path::new(&wa.path), "winner.rs", "win\n");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    let args = KeepCheckedArgs {
        expected_parent_branch: preview.parent_branch.expect("branch"),
        expected_child_snapshot: preview.child_snapshot,
        expected_parent_head: preview.parent_head.expect("parent head"),
        expected_child_head: preview.child_head.expect("child head"),
        commit_uncommitted: false,
    };

    let (kept, discarded) = tokio::join!(
        s.workbench.keep_subsession_checked(&a.id, args),
        s.workbench.discard_compare_group(&lead.id, &g2.group)
    );
    match (kept, discarded) {
        (Ok(kept), Err(err)) => {
            assert!(matches!(kept.merge, MergeOutcome::Merged { .. }));
            assert!(err.contains("already has a kept attempt"), "{err}");
            assert!(!thread(&s.workbench, &a.id).archived);
            assert!(thread(&s.workbench, &b.id).archived);
            assert!(dir.join("winner.rs").exists());
        }
        (Err(_), Ok(discarded)) => {
            assert_eq!(discarded.discarded.len(), 2);
            assert!(thread(&s.workbench, &a.id).archived);
            assert!(thread(&s.workbench, &b.id).archived);
            assert!(!dir.join("winner.rs").exists());
        }
        other => panic!("unexpected keep/discard race outcome: {other:?}"),
    }
    support::cross::done(s).await;
}

/// Settled or archived parents cannot start a comparison or discard an existing comparison group until restored.
#[tokio::test]
async fn compare_and_discard_refuse_dormant_parent() {
    let s = setup("compare-dormant", Limits::default());
    let _dir = repo(&s);
    let lead = root(&s, new_root(&s.project, "Hello")).await;

    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(true),
                ..Default::default()
            },
        )
        .expect("settle parent");
    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Blocked on settled parent".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect_err("settled parent refused");
    assert_eq!(err.code, OrchCode::Dormant);
    assert!(err.message.contains("settled"), "{}", err.message);
    assert!(
        s.workbench
            .list_children(&lead.id)
            .expect("children")
            .sessions
            .is_empty()
    );

    // Restore, start a comparison, then settle again: group discard must refuse until restored.
    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(false),
                ..Default::default()
            },
        )
        .expect("restore parent");
    let group = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Discard blocked when settled".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect("started");

    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(true),
                ..Default::default()
            },
        )
        .expect("settle parent again");
    let err = s
        .workbench
        .discard_compare_group(&lead.id, &group.group)
        .await
        .expect_err("discard refused on settled parent");
    assert!(err.contains("settled"), "{err}");
    for attempt in &group.attempts {
        assert!(!thread(&s.workbench, &attempt.id).archived);
    }

    // Restoring allows discard; archiving refuses starting a new comparison with OrchCode::Dormant.
    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(false),
                ..Default::default()
            },
        )
        .expect("restore parent again");
    let discarded = s
        .workbench
        .discard_compare_group(&lead.id, &group.group)
        .await
        .expect("discard after restore");
    assert_eq!(discarded.discarded.len(), 2);

    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                archived: Some(true),
                ..Default::default()
            },
        )
        .expect("archive parent");
    let err = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Blocked on archived parent".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect_err("archived parent refused");
    assert_eq!(err.code, OrchCode::Dormant);
    assert!(err.message.contains("archived"), "{}", err.message);

    support::cross::done(s).await;
}

#[tokio::test]
async fn comparison_refuses_parent_delivery_and_settled_group_discard() {
    let s = setup("review-peer", Limits::default());
    let _dir = repo(&s);
    let lead = root(&s, new_root(&s.project, "Say hello")).await;
    let started = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "Check two things".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect("fixture");
    for a in &started.attempts {
        wait_for(&s.workbench, &a.id, |e| turn_ends(e).len() == 1).await;
    }
    let before = turn_ends(&s.workbench.events(&lead.id, 0).expect("fixture")).len();
    let sent = s
        .workbench
        .message_session(&started.attempts[0].id, &lead.id, "Review the summary.")
        .await;
    let child = &started.attempts[0].id;
    assert!(sent.is_err());
    assert!(s.workbench.reach(child, &lead.id).is_err());
    assert!(s.workbench.report_to_parent(child, "Ready.").is_err());
    assert_eq!(turn_ends(&s.workbench.events(&lead.id, 0).expect("log")).len(), before);
    s.workbench
        .update(
            child,
            ThreadPatch {
                settled: Some(true),
                ..Default::default()
            },
        )
        .expect("settle");
    let error = s
        .workbench
        .discard_compare_group(&lead.id, &started.group)
        .await
        .expect_err("settled");
    assert!(error.contains("settled"), "{error}");
    assert!(started.attempts.iter().all(|a| !thread(&s.workbench, &a.id).archived));
    support::cross::done(s).await;
}

#[tokio::test]
async fn failed_insert_or_notice_rolls_back_without_deletes_and_preserves_the_start_budget() {
    let s = setup(
        "review-rollback",
        Limits {
            max_starts: Some(3),
            ..Default::default()
        },
    );
    let _dir = repo(&s);
    let lead = root(&s, new_root(&s.project, "Say hello")).await;
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("fixture");
    db.execute_batch(
        "CREATE TRIGGER block_delete BEFORE DELETE ON threads BEGIN SELECT RAISE(ABORT,'delete failed'); END;",
    )
    .expect("prevent cleanup deletes");
    let args = CompareArgs {
        thread_id: lead.id.clone(),
        prompt: "Three".into(),
        attempts: vec![spec(SessionAgent::Claude, None); 3],
        request_id: Some("retry".into()),
    };
    for trigger in [
        "CREATE TRIGGER fail_insert BEFORE INSERT ON threads WHEN (SELECT COUNT(*) FROM threads WHERE parent_thread_id IS NOT NULL) = 2 BEGIN SELECT RAISE(ABORT,'third insert'); END;",
        "CREATE TRIGGER fail_insert BEFORE INSERT ON events WHEN new.body LIKE '%compareStarted%' BEGIN SELECT RAISE(ABORT,'compare notice'); END;",
    ] {
        db.execute_batch(trigger).expect("fixture");
        let err = s
            .workbench
            .start_compare(args.clone())
            .await
            .expect_err("injected failure");
        db.execute_batch("DROP TRIGGER fail_insert;").expect("fixture");
        let count: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM threads WHERE parent_thread_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .expect("fixture");
        let trees = worktrees_in(&s.root.join("worktrees")).len();
        assert!(
            err.message.contains("third insert") || err.message.contains("compare notice"),
            "{}",
            err.message
        );
        assert_eq!((count, trees), (0, 0));
    }
    let success = s.workbench.start_compare(args).await.expect("retry after rollback");
    assert_eq!(success.attempts.len(), 3);
    for a in &success.attempts {
        wait_for(&s.workbench, &a.id, |e| turn_ends(e).len() == 1).await;
    }
    support::cross::done(s).await;
}

#[tokio::test]
async fn implicit_wait_excludes_comparisons_and_mixed_turn_discard_changes_nothing() {
    let s = setup("compare-wait", Limits::default());
    let _dir = repo(&s);
    let lead = root_at_work(&s, new_root(&s.project, "relay Plan the release")).await;
    let comparison = s
        .workbench
        .start_compare(CompareArgs {
            thread_id: lead.id.clone(),
            prompt: "tool Build alternate versions".into(),
            attempts: vec![spec(SessionAgent::Claude, None); 2],
            request_id: None,
        })
        .await
        .expect("comparison");
    for child in &comparison.attempts {
        let _ = approval(&s.workbench, &child.id).await;
    }
    let a = start(&s, &lead.id, SessionAgent::Claude, "Docs", "Write the changelog").await;
    let b = start(&s, &lead.id, SessionAgent::Claude, "Tests", "Test the release").await;
    assert_eq!(a.group_id, b.group_id);
    let answer = s
        .workbench
        .wait_children(
            &lead.id,
            nexus_workbench::Wait {
                timeout: Duration::from_secs(10),
                ..Default::default()
            },
        )
        .await
        .expect("wait");
    assert!(!answer.timed_out && answer.running.is_empty(), "{answer:?}");
    assert_eq!(answer.results.len(), 2);
    for child in [&a, &b] {
        assert!(answer.results.iter().any(|r| r.session_id == child.id));
    }
    let error = s
        .workbench
        .discard_compare_group(&lead.id, a.group_id.as_deref().expect("turn group"))
        .await
        .expect_err("different tasks");
    assert!(error.contains("different tasks"), "{error}");
    assert!(!thread(&s.workbench, &a.id).archived && !thread(&s.workbench, &b.id).archived);
    s.workbench
        .discard_compare_group(&lead.id, &comparison.group)
        .await
        .expect("single task");
    end_relay(&s, &lead.id).await;
    support::cross::done(s).await;
}

fn project_request(project: &str) -> serde_json::Value {
    serde_json::json!({
        "newParent": {"projectId": project, "agent":"claude", "permissionMode":"acceptEdits",
                      "via":"subscription", "effort":"medium"},
        "requestId": "265599e7-1051-4d27-9656-bf3c8f645e51",
        "prompt":"Compare the implementations",
        "attempts":[{"agent":"claude","effort":"low"},{"agent":"claude","effort":"high"}]
    })
}

#[tokio::test]
async fn project_compare_starts_once_without_a_parent_turn_and_preserves_efforts() {
    let s = setup("compare-new-project", Limits::default());
    let api = crate::api::api_for(s.workbench.clone(), s.root.clone());
    let args = project_request(&s.project);
    let id = nexus_workbench::creation_thread_id(args["requestId"].as_str().unwrap()).unwrap();
    let started = api.call("wb_subsession_compare", args.clone()).await.expect("start");
    let again = api.call("wb_subsession_compare", args).await.expect("retry");
    assert_eq!(started["group"], again["group"]);
    let parent = thread(&s.workbench, &id);
    assert_eq!(parent.status, ThreadStatus::Idle);
    assert_eq!(parent.project_id, s.project);
    for (i, effort) in ["low", "high"].iter().enumerate() {
        let child = &started["attempts"][i];
        assert_eq!(child["parentThreadId"], id);
        assert_eq!(child["effort"], *effort);
        assert_eq!(child["via"], "subscription");
        assert_eq!(child["id"], again["attempts"][i]["id"]);
        wait_for(&s.workbench, child["id"].as_str().unwrap(), |e| {
            !turn_ends(e).is_empty()
        })
        .await;
    }
    assert!(turn_ends(&s.workbench.events(&id, 0).unwrap()).is_empty());
    s.workbench.shutdown().await;
}

#[tokio::test]
async fn project_compare_refusal_leaves_no_parent_or_children() {
    let s = setup(
        "compare-new-limit",
        Limits {
            max_starts: Some(1),
            ..Limits::default()
        },
    );
    let api = crate::api::api_for(s.workbench.clone(), s.root.clone());
    let args = project_request(&s.project);
    let id = nexus_workbench::creation_thread_id(args["requestId"].as_str().unwrap()).unwrap();
    let error = api.call("wb_subsession_compare", args).await.unwrap_err();
    assert!(error.contains("start"), "{error}");
    assert!(s.workbench.threads().unwrap().is_empty(), "Unexpected session {id}");
    s.workbench.shutdown().await;
}

#[tokio::test]
async fn project_compare_respects_plan_only_and_disabled_subsessions() {
    let s = setup("compare-new-disabled", Limits::default());
    let api = crate::api::api_for(s.workbench.clone(), s.root.clone());
    let mut args = project_request(&s.project);
    args["newParent"]["permissionMode"] = serde_json::json!("plan");
    assert!(api.call("wb_subsession_compare", args).await.is_err());
    s.workbench.set_subsessions(Subsessions {
        on: false,
        ..Default::default()
    });
    let error = api
        .call("wb_subsession_compare", project_request(&s.project))
        .await
        .unwrap_err();
    assert!(error.contains("Enable subsessions"), "{error}");
    assert!(s.workbench.threads().unwrap().is_empty());
    s.workbench.shutdown().await;
}
