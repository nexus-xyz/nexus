use super::*;

#[tokio::test]
async fn branch_identity_and_winner_apply_to_both_keep_endpoints() {
    let s = setup("review-branch-winner", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["A", "B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    commit_in(Path::new(&worktree_of(&s, &b.id).path), "b.rs", "b\n");
    let args = keep_args_from_preview(&s, &a.id, false).await;
    git(&repo, &["branch", "other"]);
    s.workbench
        .switch_branch(&lead.id, None, "other")
        .await
        .expect("same SHA");
    assert_eq!(
        s.workbench
            .keep_subsession_checked(&a.id, args)
            .await
            .expect_err("wrong destination"),
        STALE_PARENT_HEAD
    );
    assert!(!repo.join("a.rs").exists());
    for legacy in [false, true] {
        let args = keep_args_from_preview(&s, &a.id, false).await;
        if legacy {
            s.workbench.keep_subsession(&a.id).await.expect("legacy winner");
        } else {
            s.workbench
                .keep_subsession_checked(&a.id, args.clone())
                .await
                .expect("checked winner");
        }
        s.workbench
            .update(
                &b.id,
                ThreadPatch {
                    archived: Some(false),
                    ..Default::default()
                },
            )
            .expect("restore B");
        let preview = s.workbench.preview_subsession_merge(&b.id).await.expect("preview");
        assert!(matches!(preview.status, MergePreviewStatus::AlreadyKept { .. }));
        assert!(s.workbench.keep_subsession(&b.id).await.is_err());
        let loser = keep_args_from_preview(&s, &b.id, false).await;
        assert!(s.workbench.keep_subsession_checked(&b.id, loser).await.is_err());
        assert!(repo.join("a.rs").exists() && !repo.join("b.rs").exists());
        s.workbench
            .undo_subsession_keep(
                &a.id,
                UndoKeepArgs {
                    before_head: args.expected_parent_head,
                    merge_commit: Some(rev_parse(&repo, "HEAD")),
                },
            )
            .await
            .expect("undo winner");
    }
    support::cross::done(s).await;
}

#[tokio::test]
async fn commit_requires_reviewed_content_and_undo_requires_active_winner() {
    let s = setup("review-consent", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["A", "B"]).await;
    end_turn(&s, &lead.id).await;
    let a = &children[0];
    let w = worktree_of(&s, &a.id);
    let dir = Path::new(&w.path);
    std::fs::write(dir.join("first"), "reviewed").expect("fixture");
    let args = keep_args_from_preview(&s, &a.id, true).await;
    std::fs::write(dir.join("extra"), "new after review").expect("fixture");
    for change in ["extra", "replacement", "restaged", "removed"] {
        let expected = match change {
            "extra" => args.clone(),
            "replacement" => {
                std::fs::remove_file(dir.join("extra")).expect("remove");
                std::fs::write(dir.join("first"), "replaced").expect("replace");
                args.clone()
            }
            "restaged" => {
                std::fs::write(dir.join("first"), "reviewed").expect("restore");
                git(dir, &["add", "first"]);
                args.clone()
            }
            _ => {
                git(dir, &["rm", "-f", "first"]);
                args.clone()
            }
        };
        assert_eq!(
            s.workbench
                .keep_subsession_checked(&a.id, expected)
                .await
                .expect_err(change),
            STALE_CHILD_HEAD
        );
        assert_eq!(rev_parse(dir, "HEAD"), args.expected_child_head);
    }
    assert!(!repo.join("first").exists());
    std::fs::write(dir.join("first"), "reviewed").expect("restore");
    let undo = s
        .workbench
        .keep_subsession_checked(&a.id, args)
        .await
        .expect("keep")
        .undo
        .expect("undo token");
    for patch in [
        ThreadPatch {
            settled: Some(true),
            ..Default::default()
        },
        ThreadPatch {
            settled: Some(false),
            archived: Some(true),
            ..Default::default()
        },
    ] {
        s.workbench.update(&a.id, patch).expect("dormant");
        let error = s
            .workbench
            .commit(&a.id, None, "stale pane", false)
            .await
            .expect_err("dormant commit");
        assert!(error.contains("Restore this subsession"), "{error}");
        let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("preview");
        assert!(matches!(preview.status, MergePreviewStatus::Unavailable { .. }));
        let args = UndoKeepArgs {
            before_head: undo.before_head.clone(),
            merge_commit: undo.merge_commit.clone(),
        };
        assert!(s.workbench.undo_subsession_keep(&a.id, args).await.is_err());
        assert_eq!(Some(rev_parse(&repo, "HEAD")), undo.merge_commit);
    }
    support::cross::done(s).await;
}

#[tokio::test]
async fn failed_keep_and_undo_notices_recover_atomically_on_preview() {
    let s = setup("review-notice", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["A", "B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    let args = keep_args_from_preview(&s, &a.id, false).await;
    let db = rusqlite::Connection::open(s.root.join("workbench.sqlite3")).expect("fixture");
    db.execute_batch("CREATE TRIGGER reject_notice BEFORE INSERT ON events WHEN new.body LIKE '%compareKept%' BEGIN SELECT RAISE(ABORT,'injected notice failure'); END;").expect("fixture");
    let error = s
        .workbench
        .keep_subsession_checked(&a.id, args)
        .await
        .expect_err("notice failure");
    assert!(error.contains("injected notice failure"), "{error}");
    assert!(
        repo.join("a.rs").exists() && !thread(&s.workbench, &b.id).archived && compare_notices(&s, &lead.id).is_empty()
    );
    assert!(s.workbench.keep_subsession(&b.id).await.is_err());
    db.execute_batch("DROP TRIGGER reject_notice;").expect("repair");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("replay keep");
    assert!(matches!(preview.status, MergePreviewStatus::AlreadyKept { .. }));
    assert!(thread(&s.workbench, &b.id).archived);
    assert_eq!(compare_notices(&s, &lead.id).len(), 1);
    db.execute_batch("CREATE TRIGGER reject_undo BEFORE INSERT ON events WHEN new.body LIKE '%compareUndone%' BEGIN SELECT RAISE(ABORT,'injected undo failure'); END;").expect("trigger");
    let args = UndoKeepArgs {
        before_head: rev_parse(&repo, "HEAD^1"),
        merge_commit: Some(rev_parse(&repo, "HEAD")),
    };
    let error = s
        .workbench
        .undo_subsession_keep(&a.id, args)
        .await
        .expect_err("undo failure");
    assert!(error.contains("injected undo failure"), "{error}");
    assert!(!repo.join("a.rs").exists() && thread(&s.workbench, &b.id).archived);
    db.execute_batch("DROP TRIGGER reject_undo;").expect("repair");
    let preview = s.workbench.preview_subsession_merge(&a.id).await.expect("replay undo");
    assert_eq!(preview.status, MergePreviewStatus::Clean);
    assert!(!thread(&s.workbench, &b.id).archived);
    assert_eq!(compare_notices(&s, &lead.id).len(), 2);
    support::cross::done(s).await;
}

#[cfg(unix)]
#[tokio::test]
async fn dropping_the_request_during_a_merge_hook_does_not_cancel_resolution() {
    use std::os::unix::fs::PermissionsExt;
    let s = setup("review-cancellation", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["A", "B"]).await;
    end_turn(&s, &lead.id).await;
    let (a, b) = (&children[0], &children[1]);
    commit_in(Path::new(&worktree_of(&s, &a.id).path), "a.rs", "a\n");
    let args = keep_args_from_preview(&s, &a.id, false).await;
    let hook = repo.join(".git/hooks/pre-merge-commit");
    std::fs::create_dir_all(hook.parent().expect("fixture")).expect("fixture");
    std::fs::write(&hook,"#!/bin/sh\ntouch .git/entered\nfor i in $(seq 1 200); do test -f .git/finish && exit 0; sleep 0.05; done\nexit 1\n").expect("fixture");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("fixture");
    git(&repo, &["config", "core.hooksPath", ".git/hooks"]);
    let wb = s.workbench.clone();
    let aid = a.id.clone();
    let call = nexus_task::spawn(async move { wb.keep_subsession_checked(&aid, args).await });
    for _ in 0..200 {
        if repo.join(".git/entered").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(repo.join(".git/entered").exists());
    call.abort();
    assert!(call.await.expect_err("cancelled request").is_cancelled());
    std::fs::write(repo.join(".git/finish"), "").expect("fixture");
    for _ in 0..200 {
        if head_subject(&repo).starts_with("Merge subsession") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    until("cancelled keep completed", || !compare_notices(&s, &lead.id).is_empty()).await;
    assert!(head_subject(&repo).starts_with("Merge subsession"));
    assert_eq!(compare_notices(&s, &lead.id).len(), 1);
    assert!(thread(&s.workbench, &b.id).archived);
    support::cross::done(s).await;
}

#[cfg(unix)]
#[tokio::test]
async fn child_commit_hook_switching_parent_cannot_redirect_a_reviewed_merge() {
    use std::os::unix::fs::PermissionsExt;
    let s = setup("merge-hook-switch", Limits::default());
    let repo = repo(&s);
    let (lead, children) = fan_out(&s, &["A", "B"]).await;
    end_turn(&s, &lead.id).await;
    git(&repo, &["branch", "other"]);
    let child = &children[0].id;
    let tree = worktree_of(&s, child);
    std::fs::write(Path::new(&tree.path).join("reviewed"), "local").expect("change");
    let args = keep_args_from_preview(&s, child, true).await;
    let hooks = repo.join(".git/hooks");
    std::fs::create_dir_all(&hooks).expect("hooks");
    git(
        &repo,
        &["config", "core.hooksPath", hooks.to_str().expect("hooks path")],
    );
    let hook = hooks.join("post-commit");
    std::fs::write(
        &hook,
        r#"#!/bin/sh
root=$(git rev-parse --path-format=absolute --git-common-dir)
unset GIT_INDEX_FILE GIT_DIR GIT_WORK_TREE GIT_PREFIX
git -C "$root/.." switch -q other
"#,
    )
    .expect("hook");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("mode");
    assert_eq!(
        s.workbench
            .keep_subsession_checked(child, args.clone())
            .await
            .expect_err("destination changed"),
        STALE_PARENT_HEAD
    );
    assert_eq!(rev_parse(&repo, "main"), args.expected_parent_head);
    assert_eq!(rev_parse(&repo, "other"), args.expected_parent_head);
    assert!(!repo.join("reviewed").exists());
    assert!(compare_notices(&s, &lead.id).is_empty());
    support::cross::done(s).await;
}
