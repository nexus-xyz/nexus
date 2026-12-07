//! The store's part of the Files key is read once per store change (`CodeStore::local_source`). Each input of the key
//! still moves it on the next read: a store write, a sign-out, a revoked account proof, an organization switch and a
//! session switch.
use super::*;
use crate::workspace::Auth;
use std::sync::atomic::Ordering;

fn now(workspace: &Entity<Workspace>, session: &str, cx: &mut VisualTestContext) -> Option<Key> {
    workspace.read_with(cx, |workspace, cx| workspace.files_key(session, cx))
}

/// Reads the key twice, so the second read comes from the memo.
fn warm(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Key {
    let first = key(workspace, cx);
    assert!(now(workspace, THREAD, cx).as_ref() == Some(&first));
    first
}

fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn a_store_write_by_another_connection_moves_the_remembered_files_key(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    let before = warm(&workspace, cx);
    let writer = Store::open(&source.data.join("workbench.sqlite3")).expect("source writer");
    let mut row = writer.thread(THREAD).expect("source row").expect("session");
    let moved = source.data.join("other worktree");
    std::fs::create_dir_all(&moved).expect("alternate directory");
    row.summary.worktree =
        Some(serde_json::from_value(json!({"path":moved,"branch":"fixture","base":"main"})).expect("worktree"));
    writer.save_thread(&row).expect("folder change");
    let after = now(&workspace, THREAD, cx).expect("still a stored session");
    assert_eq!(after.folder, moved, "the next read sees the new folder");
    assert_eq!(after.base.as_deref(), Some("main"));
    writer.delete_thread(THREAD).expect("deletion");
    assert!(now(&workspace, THREAD, cx).is_none(), "a deleted session has no key");
    source.insert(THREAD);
    assert!(
        now(&workspace, THREAD, cx) == Some(before),
        "the restored row reads again"
    );
}

#[gpui_kit::test]
fn a_sign_out_or_a_revoked_proof_drops_the_remembered_files_key(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    let before = warm(&workspace, cx);
    probe.epoch.fetch_add(1, Ordering::SeqCst);
    assert!(
        now(&workspace, THREAD, cx).is_none(),
        "a revoked account proof has no key"
    );
    probe.epoch.fetch_sub(1, Ordering::SeqCst);
    assert!(now(&workspace, THREAD, cx) == Some(before));
    // What the sign-out answer sets (`sign_in.rs`).
    workspace.update(cx, |workspace, _| workspace.auth = Auth::SignedOut { error: None });
    assert!(now(&workspace, THREAD, cx).is_none(), "a signed-out window has no key");
}

#[gpui_kit::test]
fn an_organization_switch_drops_the_remembered_files_key(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    warm(&workspace, cx);
    workspace.update(cx, |workspace, cx| workspace.leave_org(cx));
    assert!(now(&workspace, THREAD, cx).is_none(), "no organization, no key");
}

#[gpui_kit::test]
fn a_session_switch_reads_the_next_sessions_files_while_the_first_stays_detached(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let rpc = Rpc::default();
    let (workspace, _, cx) = setup(cx, &probe, &source, &rpc);
    detach(&workspace, cx);
    frame(cx);
    assert!(
        attached(&workspace, cx).is_none(),
        "the detached window holds this session's Files"
    );
    let other = now(&workspace, OTHER, cx).expect("the other session's key");
    assert_eq!(other.session, OTHER);
    workspace.update_in(cx, |workspace, window, cx| select(workspace, OTHER, window, cx));
    frame(cx);
    assert!(
        attached(&workspace, cx).is_some(),
        "the next frame opens the other session's Files here"
    );
}
