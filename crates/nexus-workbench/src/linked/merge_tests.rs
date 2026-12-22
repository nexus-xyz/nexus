//! The merge on real scratch repositories: a parent's folder on `main`, a subsession's worktree on its own branch.

use super::*;

/// A scratch repository on `main` with one commit, and a worktree beside it on `nexus/attempt-a1b2`, removed when
/// dropped.
struct Repos {
    root: PathBuf,
}

impl Repos {
    fn new(name: &str) -> Repos {
        let root = std::env::temp_dir().join(format!("nexus-merge-{name}-{}", uuid::Uuid::new_v4().simple()));
        let repos = Repos { root };
        std::fs::create_dir_all(repos.parent()).unwrap_or_else(|e| panic!("{e}"));
        let parent = repos.parent();
        run(&parent, &["init", "-q", "-b", "main"]);
        run(&parent, &["config", "user.name", "T"]);
        run(&parent, &["config", "user.email", "t@example.com"]);
        run(&parent, &["config", "commit.gpgsign", "false"]);
        write(&parent, "a.rs", "one\ntwo\nthree\n");
        run(&parent, &["add", "."]);
        run(&parent, &["commit", "-q", "-m", "base"]);
        let child = repos.child();
        run(
            &parent,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                BRANCH,
                child.to_str().unwrap_or_default(),
                "main",
            ],
        );
        repos
    }

    fn parent(&self) -> PathBuf {
        self.root.join("parent")
    }

    fn child(&self) -> PathBuf {
        self.root.join("child")
    }

    fn target(&self) -> Target {
        Target {
            dir: self.parent(),
            branch: BRANCH.into(),
            child_dir: Some(self.child()),
            title: "Fix the totals".into(),
        }
    }
}

impl Drop for Repos {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.root) {
            eprintln!("{error}");
        }
    }
}

const BRANCH: &str = "nexus/attempt-a1b2";

fn run(dir: &Path, args: &[&str]) -> String {
    git::git(dir, args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("{e}"));
}

fn commit(dir: &Path, name: &str, text: &str, message: &str) {
    write(dir, name, text);
    run(dir, &["add", "."]);
    run(dir, &["commit", "-q", "-m", message]);
}

#[test]
fn a_clean_branch_merges_with_a_commit_that_names_the_subsession() {
    let repos = Repos::new("clean");
    commit(&repos.child(), "b.rs", "new\n", "add b");
    let outcome = merge_into(&repos.target()).unwrap_or_else(|e| panic!("{e}"));
    let MergeOutcome::Merged { branch, into, commit } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!((branch.as_str(), into.as_str()), (BRANCH, "main"));
    assert_eq!(run(&repos.parent(), &["rev-parse", "HEAD"]), commit);
    assert_eq!(
        run(&repos.parent(), &["log", "-1", "--format=%s"]),
        "Merge subsession \"Fix the totals\" (nexus/attempt-a1b2)"
    );
    assert_eq!(
        run(&repos.parent(), &["rev-list", "--parents", "-1", "HEAD"])
            .split(' ')
            .count(),
        3
    );
    assert!(repos.parent().join("b.rs").exists());
    // Merged again: nothing left to merge.
    assert!(matches!(merge_into(&repos.target()), Ok(MergeOutcome::UpToDate { .. })));
}

#[test]
fn a_conflict_is_aborted_and_names_its_paths() {
    let repos = Repos::new("conflict");
    commit(&repos.child(), "a.rs", "one\nTWO\nthree\n", "child edit");
    commit(&repos.parent(), "a.rs", "one\n2\nthree\n", "parent edit");
    let head = run(&repos.parent(), &["rev-parse", "HEAD"]);
    let outcome = merge_into(&repos.target()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        outcome,
        MergeOutcome::Conflict {
            branch: BRANCH.into(),
            into: "main".into(),
            paths: vec!["a.rs".into()],
        }
    );
    // Never left mid-merge: same commit, no MERGE_HEAD, nothing uncommitted.
    assert!(!merging(&repos.parent()));
    assert_eq!(run(&repos.parent(), &["rev-parse", "HEAD"]), head);
    assert_eq!(run(&repos.parent(), &["status", "--porcelain"]), "");
}

#[test]
fn uncommitted_work_on_either_side_refuses_before_git_merges() {
    let repos = Repos::new("dirty");
    commit(&repos.child(), "b.rs", "new\n", "add b");
    // The child left a file it did not commit.
    write(&repos.child(), "c.rs", "left\n");
    let refused = merge_into(&repos.target()).err().unwrap_or_default();
    assert!(refused.contains("did not commit (1 file)"), "{refused}");
    std::fs::remove_file(repos.child().join("c.rs")).unwrap_or_else(|e| panic!("{e}"));
    // The parent's folder has a tracked change.
    write(&repos.parent(), "a.rs", "changed\n");
    let refused = merge_into(&repos.target()).err().unwrap_or_default();
    assert!(refused.contains("uncommitted changes in 1 file"), "{refused}");
    assert_eq!(run(&repos.parent(), &["log", "-1", "--format=%s"]), "base");
    // An untracked file the merge does not touch does not refuse it.
    run(&repos.parent(), &["checkout", "--", "a.rs"]);
    write(&repos.parent(), "scratch.txt", "mine\n");
    assert!(matches!(merge_into(&repos.target()), Ok(MergeOutcome::Merged { .. })));
}

#[test]
fn an_untracked_file_the_merge_would_overwrite_refuses_and_changes_nothing() {
    let repos = Repos::new("untracked");
    commit(&repos.child(), "b.rs", "theirs\n", "add b");
    write(&repos.parent(), "b.rs", "mine\n");
    let refused = merge_into(&repos.target()).err().unwrap_or_default();
    assert!(refused.starts_with("git refused the merge"), "{refused}");
    assert!(!merging(&repos.parent()));
    assert_eq!(
        std::fs::read_to_string(repos.parent().join("b.rs")).unwrap_or_default(),
        "mine\n"
    );
    assert_eq!(run(&repos.parent(), &["log", "-1", "--format=%s"]), "base");
}

#[test]
fn a_detached_head_a_merge_under_way_or_a_missing_branch_refuses() {
    let repos = Repos::new("refusals");
    commit(&repos.child(), "b.rs", "new\n", "add b");
    let gone = Target {
        branch: "nexus/gone-0000".into(),
        child_dir: None,
        ..repos.target()
    };
    assert_eq!(
        merge_into(&gone).err().as_deref(),
        Some("The branch nexus/gone-0000 is gone.")
    );
    let bad = Target {
        branch: "-x".into(),
        ..repos.target()
    };
    assert!(merge_into(&bad).is_err());
    run(&repos.parent(), &["checkout", "-q", "--detach"]);
    let refused = merge_into(&repos.target()).err().unwrap_or_default();
    assert!(refused.contains("detached HEAD"), "{refused}");
}

fn summary(id: &str, parent: Option<&str>, group: Option<&str>, archived: bool) -> ThreadSummary {
    serde_json::from_value(
        serde_json::json!({"id":id,"projectId":"p","title":id,"agent":"claude","model":null,
        "permissionMode":"default","via":"nexus","status":"idle","costUsd":0.0,"nexusSessions":[],
        "contextTokens":null,"contextWindow":null,"createdAt":1,"updatedAt":2,"archived":archived,
        "parentThreadId":parent,"groupId":group}),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn siblings_share_the_parent_the_group_and_the_task_and_are_not_archived() {
    let kept = summary("a", Some("lead"), Some("turn-1"), false);
    let threads = [
        kept.clone(),
        summary("b", Some("lead"), Some("turn-1"), false),
        summary("c", Some("lead"), Some("turn-1"), true),
        summary("d", Some("lead"), Some("turn-2"), false),
        summary("e", Some("other"), Some("turn-1"), false),
        summary("g", Some("lead"), Some("turn-1"), false),
        summary("lead", None, None, false),
    ];
    // "g" came from the same turn on another task: not an attempt at "a"'s.
    let task = |id: &str| Some(String::from(if id == "g" { "Write the changelog" } else { "Fix it" }));
    assert_eq!(siblings(&threads, &kept, task), vec!["b".to_string()]);
    let alone = summary("f", Some("lead"), None, false);
    assert!(siblings(&threads, &alone, task).is_empty());
    // No task known (its first message isn't logged yet): no sibling is sure, so none.
    assert!(siblings(&threads, &kept, |_| None).is_empty());
}

#[test]
fn merge_tree_conflicts_reports_clean_conflicts_spaces_and_errors() {
    let repos = Repos::new("merge-tree");
    let base = run(&repos.parent(), &["rev-parse", "HEAD"]);
    assert_eq!(git::merge_tree_conflicts(&repos.parent(), &base, &base), Ok(vec![]));

    commit(&repos.child(), "b.rs", "new\n", "add b");
    let child_tip = run(&repos.child(), &["rev-parse", "HEAD"]);
    assert_eq!(
        git::merge_tree_conflicts(&repos.parent(), &base, &child_tip),
        Ok(vec![])
    );

    commit(&repos.child(), "a.rs", "one\nTWO\nthree\n", "child a");
    commit(&repos.child(), "with space.txt", "theirs\n", "child space");
    commit(&repos.parent(), "a.rs", "one\n2\nthree\n", "parent a");
    commit(&repos.parent(), "with space.txt", "ours\n", "parent space");
    let parent_tip = run(&repos.parent(), &["rev-parse", "HEAD"]);
    let child_tip = run(&repos.child(), &["rev-parse", "HEAD"]);
    let mut paths =
        git::merge_tree_conflicts(&repos.parent(), &parent_tip, &child_tip).unwrap_or_else(|e| panic!("{e}"));
    paths.sort();
    assert_eq!(paths, vec!["a.rs".to_string(), "with space.txt".to_string()]);
    assert!(!merging(&repos.parent()));
    assert_eq!(run(&repos.parent(), &["status", "--porcelain"]), "");

    assert!(git::merge_tree_conflicts(&repos.parent(), "-x", &child_tip).is_err());
    assert!(git::merge_tree_conflicts(&repos.parent(), &parent_tip, "refs/heads/missing").is_err());

    run(&repos.parent(), &["checkout", "-q", "--orphan", "orphan-branch"]);
    run(&repos.parent(), &["rm", "-rfq", "."]);
    commit(&repos.parent(), "orphan.txt", "alone\n", "orphan");
    let orphan_tip = run(&repos.parent(), &["rev-parse", "HEAD"]);
    assert!(git::merge_tree_conflicts(&repos.parent(), &orphan_tip, &child_tip).is_err());
}

#[test]
fn active_compare_keeps_replays_keep_undo_and_mismatched_undo() {
    use crate::event::{CompareKept, CompareUndone, NoticeKind};

    let kept_a = CompareKept {
        child: "a".into(),
        branch: "nexus/a".into(),
        into: "main".into(),
        group: Some("g1".into()),
        before_head: "h0".into(),
        merge_commit: Some("m1".into()),
        discarded: vec!["b".into()],
    };
    let kept_uptodate = CompareKept {
        child: "c".into(),
        branch: "nexus/c".into(),
        into: "main".into(),
        group: Some("g2".into()),
        before_head: "h0".into(),
        merge_commit: None,
        discarded: vec![],
    };
    let wrong_undo = CompareUndone {
        child: "a".into(),
        group: Some("g1".into()),
        before_head: "h0".into(),
        merge_commit: Some("m_other".into()),
    };
    let right_undo = CompareUndone {
        merge_commit: Some("m1".into()),
        ..wrong_undo.clone()
    };
    let kept_b = CompareKept {
        child: "b".into(),
        branch: "nexus/b".into(),
        into: "main".into(),
        group: Some("g1".into()),
        before_head: "h0".into(),
        merge_commit: Some("m2".into()),
        discarded: vec!["a".into()],
    };

    let active = active_compare_keeps([
        NoticeKind::Moved,
        NoticeKind::CompareKept(kept_a),
        NoticeKind::CompareKept(kept_uptodate.clone()),
        NoticeKind::CompareUndone(wrong_undo),
        NoticeKind::CompareUndone(right_undo),
        NoticeKind::CompareKept(kept_b.clone()),
    ]);
    assert_eq!(active, vec![kept_uptodate, kept_b]);
}

#[tokio::test]
async fn reverting_hold_blocks_preview_and_checked_keep_and_feature_is_advertised() {
    use std::sync::Arc;

    use futures::future::BoxFuture;

    use crate::event::Usage;
    use crate::store::{Store, ThreadRecord};
    use crate::{Config, Emit, Host, Launch, LaunchRequest, ProcessEnd, Reverting};

    struct Quiet;
    impl Host for Quiet {
        fn launch(&self, _: LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
            Box::pin(async { Err("no launches".into()) })
        }
        fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
            Box::pin(async { true })
        }
        fn price(&self, _: &str, _: &Usage) -> Option<f64> {
            None
        }
        fn emit(&self, _: Emit) {}
    }

    let repos = Repos::new("revert-hold");
    let config = Config {
        scope: "gw|org".into(),
        shell: crate::process::Shell::sh(),
        ..Config::default()
    };
    let wb = Workbench::new(Store::in_memory().expect("store"), Arc::new(Quiet), config).expect("workbench");
    assert!(wb.features().iter().any(|f| f == CHECKED_KEEP_FEATURE));
    let project = wb.add_project(&repos.parent()).expect("project");

    let make = |id: &str, parent: Option<&str>, worktree: serde_json::Value| ThreadRecord {
        summary: serde_json::from_value(serde_json::json!({
            "id": id, "projectId": project.id, "title": id, "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0, "nexusSessions": [],
            "contextTokens": null, "contextWindow": null, "createdAt": 1, "updatedAt": 1, "archived": false,
            "parentThreadId": parent, "worktree": worktree,
        }))
        .expect("summary"),
        native_id: id.into(),
        native_started: false,
        scope: "gw|org".into(),
        fork_from: None,
        seed: None,
        automatic_title: false,
        delivered_seq: 0,
        halt: None,
    };
    wb.store()
        .insert_thread(&make("t_lead", None, serde_json::Value::Null))
        .expect("lead");
    wb.store()
        .insert_thread(&make(
            "t_child",
            Some("t_lead"),
            serde_json::json!({ "path": repos.child(), "branch": BRANCH, "base": "main", "removed": false }),
        ))
        .expect("child");

    let head = run(&repos.parent(), &["rev-parse", "HEAD"]);
    let args = KeepCheckedArgs {
        expected_parent_branch: run(&repos.parent(), &["branch", "--show-current"]),
        expected_child_snapshot: None,
        expected_parent_head: head.clone(),
        expected_child_head: head,
        commit_uncommitted: false,
    };

    let hold_parent = Reverting::hold(&wb, "t_lead").expect("hold parent");
    assert_eq!(
        wb.preview_subsession_merge("t_child").await.expect("preview").status,
        MergePreviewStatus::ParentBusy
    );
    assert!(wb.keep_subsession_checked("t_child", args.clone()).await.is_err());
    drop(hold_parent);

    let hold_child = Reverting::hold(&wb, "t_child").expect("hold child");
    assert_eq!(
        wb.preview_subsession_merge("t_child").await.expect("preview").status,
        MergePreviewStatus::ChildBusy
    );
    assert!(wb.keep_subsession_checked("t_child", args).await.is_err());
    drop(hold_child);

    assert_eq!(
        wb.preview_subsession_merge("t_child").await.expect("preview").status,
        MergePreviewStatus::UpToDate
    );
    wb.shutdown().await;
}

#[test]
fn ignored_file_and_directory_collisions_preserve_private_data() {
    for (incoming, existing) in [("f", "f"), ("f", "f/local"), ("f/code", "f")] {
        let repos = Repos::new("ignored");
        let parent = repos.parent();
        let child = repos.child();
        write(&parent, ".git/info/exclude", "/f\n");
        std::fs::create_dir_all(child.join(incoming).parent().expect("directory")).expect("child directory");
        write(&child, incoming, "from attempt");
        run(&child, &["add", "-f", incoming]);
        run(&child, &["commit", "-qm", "add file"]);
        std::fs::create_dir_all(parent.join(existing).parent().expect("directory")).expect("parent directory");
        write(&parent, existing, "private");
        let head = run(&parent, &["rev-parse", "HEAD"]);
        let refused = merge_into(&repos.target()).expect_err("ignored collision");
        assert!(refused.contains("untracked file"), "{refused}");
        assert_eq!(run(&parent, &["rev-parse", "HEAD"]), head);
        assert_eq!(
            std::fs::read_to_string(parent.join(existing)).expect("local"),
            "private"
        );
    }
}

#[test]
fn tracked_count_refreshes_metadata_without_writing_the_index() {
    let repos = Repos::new("touch");
    let dir = repos.parent();
    let index = std::fs::read(dir.join(".git/index")).expect("index");
    std::fs::File::open(dir.join("a.rs"))
        .expect("tracked")
        .set_modified(std::time::UNIX_EPOCH)
        .expect("touch");
    assert_eq!(git::tracked_changed_count(&dir), Ok(0));
    assert_eq!(std::fs::read(dir.join(".git/index")).expect("index"), index);
}

#[test]
fn undo_locks_the_index_head_and_branch_through_checkout() {
    let repos = Repos::new("undo-races");
    let dir = repos.parent();
    let base = run(&dir, &["rev-parse", "HEAD"]);
    commit(&dir, "b.rs", "from merge", "change");
    let tip = run(&dir, &["rev-parse", "HEAD"]);
    run(&dir, &["branch", "other"]);
    write(&dir, "local", "local");
    git::checkout::undo(&dir, "main", &tip, &base, || {
        for args in [
            vec!["switch", "other"],
            vec!["add", "local"],
            vec!["commit", "--allow-empty", "-m", "late"],
            vec!["update-ref", "refs/heads/main", &base, &tip],
        ] {
            assert!(git::git(&dir, &args).is_err(), "unexpectedly ran {args:?}");
        }
        Ok(())
    })
    .expect("protected checkout");
    assert_eq!(run(&dir, &["rev-parse", "HEAD"]), base);
    assert_eq!(run(&dir, &["rev-parse", "other"]), tip);
    assert_eq!(run(&dir, &["status", "--porcelain"]), "?? local");
    assert!(git::checkout::undo(&dir, "main", &tip, &base, || Ok(())).is_err());
    run(&dir, &["switch", "other"]);
    assert!(git::checkout::undo(&dir, "main", &base, &tip, || Ok(())).is_err());
    run(&dir, &["add", "local"]);
    assert!(git::checkout::undo(&dir, "other", &tip, &base, || Ok(())).is_err());
    assert_eq!(run(&dir, &["show", ":local"]), "local");
}
