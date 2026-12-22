//! A subsession's work back into its parent: merge its branch into the branch checked out where the parent works,
//! discard it, or keep one attempt of a fan-out and discard the others (linked/merge.rs). On a real repository: the
//! parent works in the project's folder on `main`, each subsession in a worktree on a branch of its own.

use crate::support;

use std::path::Path;
use std::time::Duration;

use nexus_workbench::event::{NoticeKind, SessionAgent, ThreadStatus, ThreadSummary, WbEvent};
use nexus_workbench::linked::merge::{
    KeepCheckedArgs, MergeOutcome, MergePreviewStatus, STALE_CHILD_HEAD, STALE_PARENT_HEAD, UndoKeepArgs,
    is_stale_head_error,
};
use nexus_workbench::linked::results::ResultStatus;
use nexus_workbench::{Limits, ThreadPatch, Wait, WaitMode};
use support::*;

/// The parent reads `child`'s result once it ended, so no automatic turn follows it.
async fn read_result(s: &Setup, parent: &str, child: &str) {
    s.workbench
        .wait_children(
            parent,
            Wait {
                session_ids: Some(vec![child.to_string()]),
                timeout: Duration::from_secs(60),
                mode: WaitMode::All,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

/// The project's folder, where the parent works, with an identity for the merge commit.
fn repo(s: &Setup) -> std::path::PathBuf {
    let repo = s.root.join("repo");
    git(&repo, &["config", "user.name", "T"]);
    git(&repo, &["config", "user.email", "t@example.com"]);
    repo
}

fn worktree_of(s: &Setup, id: &str) -> nexus_workbench::event::Worktree {
    thread(&s.workbench, id)
        .worktree
        .unwrap_or_else(|| panic!("{id} has no worktree"))
}

fn commit_in(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("{e}"));
    git(dir, &["add", name]);
    git(dir, &["commit", "--quiet", "-m", name]);
}

fn head_subject(dir: &Path) -> String {
    let out = nexus_workbench::process::command("git")
        .arg("-C")
        .arg(dir)
        .args(["log", "-1", "--format=%s"])
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Ends the lead's `relay` turn, and waits until nothing runs in it.
async fn end_turn(s: &Setup, lead: &str) {
    end_relay(s, lead).await;
    until("the lead is idle", || {
        thread(&s.workbench, lead).status == ThreadStatus::Idle
    })
    .await;
}

/// A lead mid-turn (`relay`) that started children `titles` in that one turn, each of whose result it read. The lead's
/// turn still runs.
async fn fan_out(s: &Setup, titles: &[&str]) -> (ThreadSummary, Vec<ThreadSummary>) {
    let lead = root_at_work(s, new_root(&s.project, "relay Plan the release")).await;
    let mut children = Vec::new();
    for title in titles {
        children.push(start(s, &lead.id, SessionAgent::Claude, title, "Count the notes").await);
    }
    for child in &children {
        read_result(s, &lead.id, &child.id).await;
    }
    (lead, children)
}

/// Refused while the parent's agent is in a turn and while the subsession left work uncommitted; once both are clear,
/// the branch merges into `main` with a commit that names the subsession, and the parent's log says so.
#[tokio::test]
async fn a_finished_subsession_merges_into_the_parents_branch_once_both_are_clear() {
    let s = setup("merge-clear", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Totals"]).await;
    let child = &children[0];
    let worktree = worktree_of(&s, &child.id);
    let dir = Path::new(&worktree.path);
    commit_in(dir, "totals.rs", "fn totals() {}\n");

    let refused = s.workbench.merge_subsession(&child.id).await.err().unwrap_or_default();
    assert!(refused.contains("parent's agent is in a turn"), "{refused}");
    end_turn(&s, &lead.id).await;

    std::fs::write(dir.join("left.txt"), "not committed\n").unwrap_or_else(|e| panic!("{e}"));
    let refused = s.workbench.merge_subsession(&child.id).await.err().unwrap_or_default();
    assert!(refused.contains("did not commit (1 file)"), "{refused}");
    std::fs::remove_file(dir.join("left.txt")).unwrap_or_else(|e| panic!("{e}"));

    let merged = s
        .workbench
        .merge_subsession(&child.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let MergeOutcome::Merged { branch, into, .. } = &merged else {
        panic!("{merged:?}");
    };
    assert_eq!((branch.as_str(), into.as_str()), (worktree.branch.as_str(), "main"));
    assert!(repo.join("totals.rs").exists());
    assert_eq!(
        head_subject(&repo),
        format!("Merge subsession \"Totals\" ({})", worktree.branch)
    );
    let notices: Vec<String> = s
        .workbench
        .events(&lead.id, 0)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| match e.event {
            WbEvent::Notice { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert!(
        notices.contains(&format!(
            "Merged subsession \"Totals\" ({}) into main.",
            worktree.branch
        )),
        "{notices:?}"
    );
    // A root is no subsession.
    assert!(s.workbench.merge_subsession(&lead.id).await.is_err());
    support::cross::done(s).await;
}

/// A conflict with what the parent's branch committed meanwhile is aborted: `main` is as it was, and the paths come
/// back.
#[tokio::test]
async fn a_conflict_comes_back_with_its_paths_and_leaves_the_parent_as_it_was() {
    let s = setup("merge-conflict", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Totals"]).await;
    end_turn(&s, &lead.id).await;
    let worktree = worktree_of(&s, &children[0].id);
    commit_in(Path::new(&worktree.path), "totals.rs", "theirs\n");
    commit_in(&repo, "totals.rs", "ours\n");
    let outcome = s
        .workbench
        .merge_subsession(&children[0].id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        outcome,
        MergeOutcome::Conflict {
            branch: worktree.branch.clone(),
            into: "main".into(),
            paths: vec!["totals.rs".into()],
        }
    );
    assert_eq!(head_subject(&repo), "totals.rs");
    assert!(!repo.join(".git").join("MERGE_HEAD").exists());
    assert_eq!(
        std::fs::read_to_string(repo.join("totals.rs")).unwrap_or_default(),
        "ours\n"
    );
    support::cross::done(s).await;
}

/// "Keep this one" merges the kept attempt and archives its sibling, whose branch stays for the cleanup rules. A
/// discard archives a subsession; a session that is not one is refused.
#[tokio::test]
async fn keeping_one_attempt_merges_it_and_archives_the_others() {
    let s = setup("merge-keep", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    // The same turn starts another subsession on another task: not an attempt at this one, so Keep leaves it.
    let other = start(&s, &lead.id, SessionAgent::Claude, "Changelog", "Write the changelog").await;
    read_result(&s, &lead.id, &other.id).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    assert!(thread(&s.workbench, &a.id).group_id.is_some());
    assert_eq!(
        thread(&s.workbench, &a.id).group_id,
        thread(&s.workbench, &b.id).group_id
    );
    assert_eq!(
        thread(&s.workbench, &a.id).group_id,
        thread(&s.workbench, &other.id).group_id
    );
    let (wa, wb) = (worktree_of(&s, &a.id), worktree_of(&s, &b.id));
    commit_in(Path::new(&wa.path), "a.rs", "a\n");
    commit_in(Path::new(&wb.path), "b.rs", "b\n");

    let kept = s
        .workbench
        .keep_subsession(&a.id)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(kept.merge, MergeOutcome::Merged { .. }), "{kept:?}");
    assert_eq!(kept.discarded, vec![b.id.clone()]);
    assert!(repo.join("a.rs").exists() && !repo.join("b.rs").exists());
    assert!(thread(&s.workbench, &b.id).archived);
    assert!(!thread(&s.workbench, &a.id).archived);
    assert!(!thread(&s.workbench, &other.id).archived);
    assert!(nexus_workbench::git::has_branch(&repo, &wb.branch));

    s.workbench.discard_subsession(&a.id).unwrap_or_else(|e| panic!("{e}"));
    assert!(thread(&s.workbench, &a.id).archived);
    until_stopped(&s.workbench, &a.id).await;
    assert!(s.workbench.discard_subsession(&lead.id).is_err());
    support::cross::done(s).await;
}

/// Regression for the double-keep race: two concurrent keeps on sibling attempts must merge only one and leave the
/// winner unarchived while the loser is archived.
#[tokio::test]
async fn concurrent_keep_on_two_attempts_merges_and_keeps_only_one() {
    let s = setup("merge-double-keep-race", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    commit_in(Path::new(&worktree_of(&s, &b.id).path), "b.rs", "b\n");

    let (ra, rb) = tokio::join!(s.workbench.keep_subsession(&a.id), s.workbench.keep_subsession(&b.id));
    let merged_count = [&ra, &rb]
        .iter()
        .filter(|res| matches!(res, Ok(kept) if matches!(kept.merge, MergeOutcome::Merged { .. })))
        .count();
    let files_merged = usize::from(repo.join("a.rs").exists()) + usize::from(repo.join("b.rs").exists());
    let a_archived = thread(&s.workbench, &a.id).archived;
    let b_archived = thread(&s.workbench, &b.id).archived;
    assert_eq!(merged_count, 1, "ra={ra:?}, rb={rb:?}");
    assert_eq!(
        files_merged,
        1,
        "a={} b={}",
        repo.join("a.rs").exists(),
        repo.join("b.rs").exists()
    );
    assert_ne!(
        a_archived, b_archived,
        "a_archived={a_archived}, b_archived={b_archived}"
    );
    assert_eq!(a_archived, !repo.join("a.rs").exists());
    support::cross::done(s).await;
}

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

fn compare_notices(s: &Setup, parent: &str) -> Vec<NoticeKind> {
    s.workbench
        .events(parent, 0)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| e.event.notice_kind())
        .filter(|kind| matches!(kind, NoticeKind::CompareKept(_) | NoticeKind::CompareUndone(_)))
        .collect()
}

async fn keep_args_from_preview(s: &Setup, child: &str, commit_uncommitted: bool) -> KeepCheckedArgs {
    let preview = s
        .workbench
        .preview_subsession_merge(child)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    KeepCheckedArgs {
        expected_parent_branch: preview.parent_branch.clone().expect("branch"),
        expected_child_snapshot: preview.child_snapshot.clone(),
        expected_parent_head: preview
            .parent_head
            .clone()
            .unwrap_or_else(|| panic!("no parent_head: {preview:?}")),
        expected_child_head: preview
            .child_head
            .clone()
            .unwrap_or_else(|| panic!("no child_head: {preview:?}")),
        commit_uncommitted,
    }
}

/// Concurrent checked keeps with the same preview pick exactly one winner; the loser is refused and preview reports
/// `AlreadyKept` with the merge commit as `parent_head`.
#[tokio::test]
async fn concurrent_checked_keep_allows_only_one_winner() {
    let s = setup("merge-checked-race", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    commit_in(Path::new(&worktree_of(&s, &b.id).path), "b.rs", "b\n");

    let args_a = keep_args_from_preview(&s, &a.id, false).await;
    let args_b = keep_args_from_preview(&s, &b.id, false).await;
    let (ra, rb) = tokio::join!(
        s.workbench.keep_subsession_checked(&a.id, args_a),
        s.workbench.keep_subsession_checked(&b.id, args_b)
    );
    let (winner, loser, kept) = match (ra, rb) {
        (Ok(kept), Err(_)) => (a, b, kept),
        (Err(_), Ok(kept)) => (b, a, kept),
        (ra, rb) => panic!("expected one winner and one refusal: ra={ra:?}, rb={rb:?}"),
    };
    let MergeOutcome::Merged { ref commit, .. } = kept.merge else {
        panic!("expected merge: {kept:?}");
    };
    assert_eq!(kept.discarded, vec![loser.id.clone()]);
    assert!(kept.discard_errors.is_empty(), "{kept:?}");
    assert_eq!(
        kept.undo.as_ref().and_then(|u| u.merge_commit.as_deref()),
        Some(commit.as_str())
    );
    assert!(!thread(&s.workbench, &winner.id).archived);
    assert!(thread(&s.workbench, &loser.id).archived);
    assert_eq!(
        usize::from(repo.join("a.rs").exists()) + usize::from(repo.join("b.rs").exists()),
        1
    );

    let after = s.workbench.preview_subsession_merge(&loser.id).await.expect("preview");
    assert_eq!(
        after.status,
        MergePreviewStatus::AlreadyKept {
            winner: winner.id.clone()
        }
    );
    assert_eq!(after.parent_head.as_deref(), Some(commit.as_str()));
    assert_eq!(compare_notices(&s, &lead.id).len(), 1);
    support::cross::done(s).await;
}

/// Stale parent or child heads are refused without discarding siblings; uncommitted child edits commit only when
/// `commit_uncommitted` is true.
#[tokio::test]
async fn checked_keep_guards_stale_heads_and_uncommitted_child_consent() {
    let s = setup("merge-checked-guards", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    let wa = worktree_of(&s, &a.id);
    let child_dir = Path::new(&wa.path);
    commit_in(child_dir, "a.rs", "a\n");

    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert_eq!(preview.status, MergePreviewStatus::Clean);
    let stale_parent = keep_args_from_preview(&s, &a.id, false).await;

    commit_in(&repo, "parent.txt", "moved\n");
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, stale_parent)
        .await
        .expect_err("stale parent");
    assert_eq!(err, STALE_PARENT_HEAD);
    assert!(is_stale_head_error(&err));
    assert!(!thread(&s.workbench, &b.id).archived);

    let stale_child = keep_args_from_preview(&s, &a.id, false).await;
    commit_in(child_dir, "a2.rs", "a2\n");
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, stale_child)
        .await
        .expect_err("stale child");
    assert_eq!(err, STALE_CHILD_HEAD);
    assert!(is_stale_head_error(&err));

    std::fs::write(child_dir.join("wip.txt"), "draft\n").expect("write wip");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert_eq!(preview.status, MergePreviewStatus::ChildUncommitted { files: 1 });
    assert_eq!(preview.child_uncommitted, 1);

    let no_consent = KeepCheckedArgs {
        expected_parent_branch: preview.parent_branch.clone().expect("branch"),
        expected_child_snapshot: preview.child_snapshot.clone(),
        expected_parent_head: preview.parent_head.clone().expect("parent head"),
        expected_child_head: preview.child_head.clone().expect("child head"),
        commit_uncommitted: false,
    };
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, no_consent.clone())
        .await
        .expect_err("no consent");
    assert!(err.contains("did not commit (1 file)"), "{err}");
    assert!(!repo.join("wip.txt").exists());
    assert!(!thread(&s.workbench, &b.id).archived);

    let kept = s
        .workbench
        .keep_subsession_checked(
            &a.id,
            KeepCheckedArgs {
                commit_uncommitted: true,
                ..no_consent
            },
        )
        .await
        .expect("commit and keep");
    assert!(matches!(kept.merge, MergeOutcome::Merged { .. }), "{kept:?}");
    assert_eq!(std::fs::read_to_string(repo.join("wip.txt")).expect("wip"), "draft\n");
    assert!(thread(&s.workbench, &b.id).archived);
    support::cross::done(s).await;
}

/// A conflicting checked keep discards zero siblings and writes no `CompareKept` notice.
#[tokio::test]
async fn checked_keep_conflict_discards_nothing_and_writes_no_notice() {
    let s = setup("merge-checked-conflict", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "same.rs", "theirs\n");
    commit_in(&repo, "same.rs", "ours\n");

    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert_eq!(
        preview.status,
        MergePreviewStatus::Conflict {
            paths: vec!["same.rs".into()]
        }
    );

    let args = keep_args_from_preview(&s, &a.id, false).await;
    let kept = s
        .workbench
        .keep_subsession_checked(&a.id, args)
        .await
        .expect("conflict outcome");
    assert!(matches!(kept.merge, MergeOutcome::Conflict { .. }), "{kept:?}");
    assert!(kept.discarded.is_empty());
    assert!(kept.undo.is_none());
    assert!(!thread(&s.workbench, &b.id).archived);
    assert!(compare_notices(&s, &lead.id).is_empty());
    support::cross::done(s).await;
}

/// An up-to-date attempt produces `undo: None` and still archives its sibling.
#[tokio::test]
async fn checked_keep_up_to_date_produces_no_undo_token() {
    let s = setup("merge-checked-uptodate", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);

    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert_eq!(preview.status, MergePreviewStatus::UpToDate);
    let args = keep_args_from_preview(&s, &a.id, false).await;
    let kept = s.workbench.keep_subsession_checked(&a.id, args).await.expect("keep");
    assert!(matches!(kept.merge, MergeOutcome::UpToDate { .. }), "{kept:?}");
    assert!(kept.undo.is_none());
    assert_eq!(kept.discarded, vec![b.id.clone()]);
    assert!(thread(&s.workbench, &b.id).archived);
    let before_head = rev_parse(&repo, "HEAD");
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("database");
    db.execute_batch("CREATE TRIGGER reject_restore BEFORE UPDATE OF archived ON threads WHEN old.archived AND NOT new.archived BEGIN SELECT RAISE(ABORT,'restore failed'); END;").expect("trigger");
    let args = UndoKeepArgs {
        before_head: before_head.clone(),
        merge_commit: None,
    };
    assert!(s.workbench.undo_subsession_keep(&a.id, args.clone()).await.is_err());
    assert!(thread(&s.workbench, &b.id).archived);
    assert_eq!(compare_notices(&s, &lead.id).len(), 1);
    db.execute_batch("DROP TRIGGER reject_restore;").expect("drop trigger");
    let undone = s
        .workbench
        .undo_subsession_keep(&a.id, args)
        .await
        .expect("undo choice");
    assert_eq!(undone.restored, vec![b.id.clone()]);
    assert_eq!(rev_parse(&repo, "HEAD"), before_head);
    assert!(!thread(&s.workbench, &b.id).archived);
    assert_eq!(
        s.workbench
            .preview_subsession_merge(&b.id)
            .await
            .expect("preview")
            .status,
        MergePreviewStatus::UpToDate
    );
    support::cross::done(s).await;
}

/// Keeping a finished attempt while a sibling is still running succeeds and stops and archives that sibling.
#[tokio::test]
async fn checked_keep_while_sibling_runs_stops_and_archives_it() {
    let s = setup("merge-checked-running-sibling", Limits::default());
    let repo = repo(&s);
    let lead = root_at_work(&s, new_root(&s.project, "relay Compare")).await;
    let a = start(&s, &lead.id, SessionAgent::Claude, "Attempt A", "tool Build feature").await;
    let b = start(&s, &lead.id, SessionAgent::Claude, "Attempt B", "tool Build feature").await;
    let _ = approval(&s.workbench, &a.id).await;
    let _ = approval(&s.workbench, &b.id).await;
    s.workbench.stop(&a.id).expect("stop a");
    until_stopped(&s.workbench, &a.id).await;
    until("a idle", || !thread(&s.workbench, &a.id).status.busy()).await;
    read_result(&s, &lead.id, &a.id).await;
    end_turn(&s, &lead.id).await;
    assert!(s.workbench.is_live(&b.id));
    assert!(thread(&s.workbench, &b.id).status.busy());

    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    let args = keep_args_from_preview(&s, &a.id, false).await;
    let kept = s.workbench.keep_subsession_checked(&a.id, args).await.expect("keep");
    assert!(matches!(kept.merge, MergeOutcome::Merged { .. }), "{kept:?}");
    assert!(repo.join("a.rs").exists());
    assert_eq!(kept.discarded, vec![b.id.clone()]);
    assert!(thread(&s.workbench, &b.id).archived);
    until_stopped(&s.workbench, &b.id).await;
    support::cross::done(s).await;
}

/// Undo keep resets HEAD back to `before_head`, preserves unrelated untracked files, unarchives discarded siblings,
/// rejects duplicate undo, and lets the user keep another attempt.
#[tokio::test]
async fn undo_keep_restores_state_and_allows_switching_winner() {
    let s = setup("merge-checked-undo-switch", Limits::default());
    let repo = repo(&s);
    std::fs::write(repo.join("keep-me.txt"), "untracked\n").expect("write untracked");
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    commit_in(Path::new(&worktree_of(&s, &b.id).path), "b.rs", "b\n");
    let before_head = rev_parse(&repo, "HEAD");

    let args_a = keep_args_from_preview(&s, &a.id, false).await;
    let kept_a = s
        .workbench
        .keep_subsession_checked(&a.id, args_a)
        .await
        .expect("keep a");
    let undo = kept_a.undo.expect("undo token");
    assert_eq!(undo.before_head, before_head);
    assert!(repo.join("a.rs").exists());
    assert!(thread(&s.workbench, &b.id).archived);

    let undo_args = UndoKeepArgs {
        before_head: undo.before_head.clone(),
        merge_commit: undo.merge_commit.clone(),
    };
    let undone = s
        .workbench
        .undo_subsession_keep(&a.id, undo_args.clone())
        .await
        .expect("undo");
    assert_eq!(undone.head, before_head);
    assert_eq!(undone.restored, vec![b.id.clone()]);
    assert!(undone.restore_errors.is_empty());
    assert_eq!(rev_parse(&repo, "HEAD"), before_head);
    assert!(!repo.join("a.rs").exists());
    assert_eq!(
        std::fs::read_to_string(repo.join("keep-me.txt")).expect("keep-me"),
        "untracked\n"
    );
    assert!(!thread(&s.workbench, &b.id).archived);
    assert_eq!(compare_notices(&s, &lead.id).len(), 2);

    assert!(s.workbench.undo_subsession_keep(&a.id, undo_args).await.is_err());

    let args_b = keep_args_from_preview(&s, &b.id, false).await;
    let kept_b = s
        .workbench
        .keep_subsession_checked(&b.id, args_b)
        .await
        .expect("keep b");
    assert!(matches!(kept_b.merge, MergeOutcome::Merged { .. }));
    assert!(repo.join("b.rs").exists() && !repo.join("a.rs").exists());
    assert!(thread(&s.workbench, &a.id).archived);
    assert!(!thread(&s.workbench, &b.id).archived);
    support::cross::done(s).await;
}

/// Undo keep refuses when parent has tracked edits, moved past the merge commit, or has an untracked file that reset
/// would overwrite.
#[tokio::test]
async fn undo_keep_refuses_dirty_moved_or_colliding_parent() {
    let s = setup("merge-checked-undo-refuse", Limits::default());
    let repo = repo(&s);
    commit_in(&repo, "victim.txt", "original\n");
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    let wa = worktree_of(&s, &a.id);
    git(Path::new(&wa.path), &["rm", "-q", "victim.txt"]);
    git(Path::new(&wa.path), &["commit", "-q", "-m", "drop victim"]);
    commit_in(Path::new(&wa.path), "added.txt", "added\n");

    let args_a = keep_args_from_preview(&s, &a.id, false).await;
    let undo = s
        .workbench
        .keep_subsession_checked(&a.id, args_a)
        .await
        .expect("keep")
        .undo
        .expect("undo");
    let undo_args = UndoKeepArgs {
        before_head: undo.before_head.clone(),
        merge_commit: undo.merge_commit.clone(),
    };

    // Tracked edit in parent blocks undo.
    std::fs::write(repo.join("added.txt"), "edited\n").expect("edit");
    assert!(
        s.workbench
            .undo_subsession_keep(&a.id, undo_args.clone())
            .await
            .is_err()
    );
    git(&repo, &["checkout", "--", "added.txt"]);

    std::fs::write(repo.join(".git/info/exclude"), "/victim.txt\n").expect("exclude");
    // An ignored file colliding with the restored deleted file blocks undo without overwriting it.
    std::fs::write(repo.join("victim.txt"), "mine\n").expect("untracked collision");
    assert!(
        s.workbench
            .undo_subsession_keep(&a.id, undo_args.clone())
            .await
            .is_err()
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("victim.txt")).expect("victim"),
        "mine\n"
    );
    assert!(thread(&s.workbench, &b.id).archived);
    assert_eq!(compare_notices(&s, &lead.id).len(), 1);
    std::fs::remove_file(repo.join("victim.txt")).expect("remove collision");

    // Moving parent HEAD past the merge commit blocks undo permanently.
    commit_in(&repo, "later.txt", "later\n");
    let later = rev_parse(&repo, "HEAD");
    assert!(s.workbench.undo_subsession_keep(&a.id, undo_args).await.is_err());
    assert_eq!(rev_parse(&repo, "HEAD"), later);
    assert!(thread(&s.workbench, &b.id).archived);
    support::cross::done(s).await;
}

/// Preview and checked keep enforce org scope, side-chat activity, shared non-worktree folder activity, dirty parent,
/// and detached HEAD.
#[tokio::test]
async fn checked_keep_enforces_scope_side_chat_shared_folder_dirty_and_detached_head() {
    let s = setup("merge-checked-env-guards", Limits::default());
    let repo = repo(&s);
    commit_in(&repo, "tracked.txt", "base\n");
    let (lead, children) = fan_out(&s, &["Attempt A"]).await;
    end_turn(&s, &lead.id).await;
    let a = &children[0];
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    let args = keep_args_from_preview(&s, &a.id, false).await;

    // Wrong scope hides the sessions.
    s.workbench.set_scope("https://gateway.invalid|other-org");
    assert!(s.workbench.preview_subsession_merge(&a.id).await.is_err());
    assert!(s.workbench.keep_subsession_checked(&a.id, args.clone()).await.is_err());
    s.workbench.set_scope("gw|org");

    // Live side chat on parent blocks preview and keep.
    let side = s.workbench.side_chat(&lead.id).await.expect("side chat");
    s.workbench
        .send(&side.id, "relay Hold folder")
        .await
        .expect("send side");
    until("side chat live", || s.workbench.is_live(&side.id)).await;
    assert_eq!(
        s.workbench
            .preview_subsession_merge(&a.id)
            .await
            .expect("preview")
            .status,
        MergePreviewStatus::ParentBusy
    );
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, args.clone())
        .await
        .expect_err("side chat");
    assert!(err.contains("side chats"), "{err}");
    s.workbench.stop(&side.id).expect("stop side");
    until_stopped(&s.workbench, &side.id).await;

    // Another live non-idle session sharing the parent's project folder blocks preview and keep.
    let neighbor = root_at_work(&s, new_root(&s.project, "relay Sharing folder")).await;
    assert_eq!(
        s.workbench
            .preview_subsession_merge(&a.id)
            .await
            .expect("preview")
            .status,
        MergePreviewStatus::ParentBusy
    );
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, args.clone())
        .await
        .expect_err("shared folder");
    assert!(err.contains("Another session"), "{err}");
    end_turn(&s, &neighbor.id).await;

    // Tracked parent edit produces ParentDirty; unrelated untracked file stays Clean.
    std::fs::write(repo.join("tracked.txt"), "dirty\n").expect("dirty");
    assert_eq!(
        s.workbench
            .preview_subsession_merge(&a.id)
            .await
            .expect("preview")
            .status,
        MergePreviewStatus::ParentDirty { files: 1 }
    );
    git(&repo, &["checkout", "--", "tracked.txt"]);
    std::fs::write(repo.join("notes.tmp"), "untracked\n").expect("untracked");
    assert_eq!(
        s.workbench
            .preview_subsession_merge(&a.id)
            .await
            .expect("preview")
            .status,
        MergePreviewStatus::Clean
    );

    // Detached HEAD reports Unavailable and refuses keep.
    git(&repo, &["checkout", "-q", "--detach"]);
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert!(
        matches!(preview.status, MergePreviewStatus::Unavailable { ref reason } if reason.contains("detached HEAD")),
        "{preview:?}"
    );
    assert!(s.workbench.keep_subsession_checked(&a.id, args).await.is_err());
    support::cross::done(s).await;
}

#[tokio::test]
async fn checked_keep_and_undo_refuse_settled_parent_and_child() {
    let s = setup("merge-settled", Limits::default());
    let (lead, children) = fan_out(&s, &["Attempt A", "Attempt B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, _b) = (&children[0], &children[1]);
    let wt_a = worktree_of(&s, &a.id);
    commit_in(Path::new(&wt_a.path), "a.rs", "pub fn a() {}\n");

    let args = keep_args_from_preview(&s, &a.id, false).await;

    // A settled child cannot be previewed or kept until restored.
    s.workbench
        .update(
            &a.id,
            ThreadPatch {
                settled: Some(true),
                ..ThreadPatch::default()
            },
        )
        .expect("settle child");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert!(
        matches!(preview.status, MergePreviewStatus::Unavailable { ref reason } if reason.contains("settled")),
        "{preview:?}"
    );
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, args.clone())
        .await
        .expect_err("settled child");
    assert!(err.contains("settled"), "{err}");
    s.workbench
        .update(
            &a.id,
            ThreadPatch {
                settled: Some(false),
                ..ThreadPatch::default()
            },
        )
        .expect("restore child");

    // A settled parent blocks preview, legacy keep, and checked keep.
    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(true),
                ..ThreadPatch::default()
            },
        )
        .expect("settle parent");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert!(
        matches!(preview.status, MergePreviewStatus::Unavailable { ref reason } if reason.contains("settled")),
        "{preview:?}"
    );
    let err = s
        .workbench
        .keep_subsession_checked(&a.id, args.clone())
        .await
        .expect_err("settled parent keep");
    assert!(err.contains("settled"), "{err}");
    let err = s
        .workbench
        .keep_subsession(&a.id)
        .await
        .expect_err("settled parent legacy keep");
    assert!(err.contains("settled"), "{err}");
    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(false),
                ..ThreadPatch::default()
            },
        )
        .expect("restore parent");

    // After keeping A, settling the parent hides Undo in preview and blocks undo_subsession_keep until restored.
    let kept = s.workbench.keep_subsession_checked(&a.id, args).await.expect("keep");
    let undo = kept.undo.expect("undo token");
    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(true),
                ..ThreadPatch::default()
            },
        )
        .expect("settle parent after keep");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
    assert!(
        matches!(preview.status, MergePreviewStatus::Unavailable { ref reason } if reason.contains("settled")),
        "{preview:?}"
    );
    let err = s
        .workbench
        .undo_subsession_keep(
            &a.id,
            UndoKeepArgs {
                before_head: undo.before_head.clone(),
                merge_commit: undo.merge_commit.clone(),
            },
        )
        .await
        .expect_err("settled parent undo");
    assert!(err.contains("settled"), "{err}");

    s.workbench
        .update(
            &lead.id,
            ThreadPatch {
                settled: Some(false),
                ..ThreadPatch::default()
            },
        )
        .expect("restore parent for undo");
    s.workbench
        .undo_subsession_keep(
            &a.id,
            UndoKeepArgs {
                before_head: undo.before_head,
                merge_commit: undo.merge_commit,
            },
        )
        .await
        .expect("undo after restore");
    support::cross::done(s).await;
}

/// `preview_subsession_merge` attaches the child's settled 1-line summary, `Tests:` line, and `ResultStatus` without
/// waking the parent, so quiet person-started comparisons still display model summaries and test counts.
#[tokio::test]
async fn preview_carries_settled_summary_tests_and_result_status() {
    let s = setup("merge-preview-summary", Limits::default());
    let _repo = repo(&s);
    let lead = root_at_work(&s, new_root(&s.project, "relay Plan")).await;
    let child = start(
        &s,
        &lead.id,
        SessionAgent::Claude,
        "Summarize",
        "recall Fixed the retry bug.\nExtra detail.\nTests: cargo test (12 passed)",
    )
    .await;
    read_result(&s, &lead.id, &child.id).await;
    end_turn(&s, &lead.id).await;

    let preview = s.workbench.preview_subsession_merge(&child.id).await.expect("preview");
    assert_eq!(preview.result_status, Some(ResultStatus::Completed));
    assert!(
        preview
            .summary
            .as_deref()
            .is_some_and(|line| line.contains("Fixed the retry bug.") && !line.contains('\n')),
        "{:?}",
        preview.summary
    );
    assert_eq!(preview.tests.as_deref(), Some("Tests: cargo test (12 passed)"));
    support::cross::done(s).await;
}

#[path = "linked_merge_recovery.rs"]
mod recovery;
