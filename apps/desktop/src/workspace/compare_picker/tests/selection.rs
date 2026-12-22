use super::*;
use core::prelude::v1::test;

#[gpui_kit::test]
fn obsolete_attempts_refuse_comments_and_writes_before_the_next_frame(cx: &mut TestAppContext) {
    let (workspace, cx) = crate::workspace::code_nav::tests::fixture(cx);
    workspace.update_in(cx, |ws, window, cx| {
        for change in ["archive", "settle", "disappear", "unlink", "reparent", "replace"] {
            let path = std::env::temp_dir().join(format!("nexus-diff-{}", uuid::Uuid::new_v4().simple()));
            let attempt = attempt_session(change, "nav-test", "claude", &path.to_string_lossy());
            let mut summary = attempt.linked.as_deref().expect("linked").clone();
            ws.projects[0].sessions.push(attempt);
            ws.review_subsession_diff(change.into(), window, cx);
            assert_eq!(ws.selected_compare_diff_child(), Some(change));
            let changes = ws
                .code_state
                .compare
                .selected_diff
                .as_ref()
                .expect("selection")
                .changes
                .clone();
            ws.projects[0].sessions.retain(|s| s.id != change);
            match change {
                "archive" => summary.archived = true,
                "settle" => summary.aside.settled_at = Some(4),
                "unlink" => summary.worktree.as_mut().expect("tree").removed = true,
                "replace" => summary.worktree.as_mut().expect("tree").path = "/other".into(),
                "reparent" => summary.parent_thread_id = Some("other".into()),
                _ => {}
            }
            if change == "archive" {
                ws.code_list.archived.push(crate::code::CodeSession::of(summary));
                ws.follow_side(true, window, cx);
                assert!(ws.code_state.compare.selected_diff.is_none());
            } else if change != "disappear" {
                ws.projects[0].sessions.push(crate::code::CodeSession::of(summary));
            }
            let comment = nexus_workbench::diff_comment::DiffComment {
                id: "stale".into(),
                path: "src/lib.rs".into(),
                range: "lines 1-2".into(),
                quote: "fn x() {}".into(),
                text: "stale".into(),
            };
            ws.on_changes_event(
                &changes,
                &crate::side::changes::ChangesEvent::Comment(comment),
                window,
                cx,
            );
            assert!(ws.code_state.compare.selected_diff.is_none(), "{change}");
            assert!(!ws.code_state.diff_comments.contains_key(change), "{change}");
            ws.on_changes_event(
                &changes,
                &crate::side::changes::ChangesEvent::Commit {
                    message: "stale".into(),
                    repo: None,
                },
                window,
                cx,
            );
            if change != "replace" {
                ws.review_subsession_diff(change.into(), window, cx);
                assert!(ws.code_state.compare.selected_diff.is_none());
            }
        }
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn late_commit_after_switching_attempts_refreshes_the_parent_only_on_success(cx: &mut TestAppContext) {
    let (workspace, cx) = crate::workspace::code_nav::tests::fixture(cx);
    workspace.update(cx, |ws, _| {
        for id in ["a", "b"] {
            let path = std::env::temp_dir().join(format!("nexus-diff-{}", uuid::Uuid::new_v4().simple()));
            ws.projects[0]
                .sessions
                .push(attempt_session(id, "nav-test", "claude", &path.to_string_lossy()));
        }
        if let View::Code(view) = &mut ws.view {
            view.blocks
                .push(nexus_desktop_models::code_blocks::Block::Compare(Box::new(
                    nexus_workbench::event::CompareStarted {
                        group: "cmp_test".into(),
                        prompt: "Do it".into(),
                        base: "head".into(),
                        attempts: vec!["a".into(), "b".into()],
                    },
                )));
            view.list.reset(view.blocks.len());
        }
    });
    for success in [false, true] {
        let (tx, rx) = futures::channel::oneshot::channel();
        let (old, before) = workspace.update_in(cx, |ws, window, cx| {
            ws.review_subsession_diff("a".into(), window, cx);
            let changes = ws
                .code_state
                .compare
                .selected_diff
                .as_ref()
                .expect("selection")
                .changes
                .clone();
            ws.observe_changes_commit(&changes, rx, window, cx);
            ws.review_subsession_diff("b".into(), window, cx);
            (changes.downgrade(), ws.code_state.compare.previews.generation())
        });
        cx.run_until_parked();
        assert!(old.upgrade().is_none());
        let result = if success {
            Ok(nexus_workbench::GitState {
                path: "fixture".into(),
                branch: Some("a".into()),
                branches: vec![],
                uncommitted: None,
                repos: None,
                upstream: None,
                base: None,
            })
        } else {
            Err("hook refused".into())
        };
        assert!(tx.send(result).is_ok());
        cx.run_until_parked();
        workspace.read_with(cx, |ws, _| {
            assert_eq!(ws.selected_compare_diff_child(), Some("b"));
            assert_eq!(ws.code_state.compare.previews.generation(), before + u64::from(success));
        });
    }
}
