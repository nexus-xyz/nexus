//! The store's part of the Commands key is read once per store change (`CodeStore::local_source`). A write by another
//! connection still moves it on the next read.
use super::*;

fn now(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Key> {
    workspace.read_with(cx, |workspace, cx| workspace.commands_key(THREAD, cx))
}

#[gpui_kit::test]
fn a_store_write_by_another_connection_moves_the_remembered_commands_key(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let probe = Probe::new();
    let source = SourceStore::new(&probe);
    let (workspace, _, cx) = setup(cx, &probe, &source);
    let before = now(&workspace, cx).expect("original key");
    assert!(
        now(&workspace, cx).as_ref() == Some(&before),
        "the second read is the memo's"
    );
    Store::open(&source.data.join("workbench.sqlite3"))
        .expect("source writer")
        .delete_thread(THREAD)
        .expect("deletion");
    assert!(now(&workspace, cx).is_none(), "a deleted session has no key");
    source.insert(THREAD);
    assert!(now(&workspace, cx) == Some(before), "the restored row reads again");
}
