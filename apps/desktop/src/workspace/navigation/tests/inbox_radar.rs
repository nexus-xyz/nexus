//! The open Inbox keeps comparing the sessions' branches.
use super::{BackendProbe, fixture};
use gpui_kit::TestAppContext;
use nexus_workbench::conflict_radar::Clash;
use std::time::Duration;

#[gpui_kit::test]
fn the_open_inbox_compares_the_branches_again(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(vec![]);
    let backend = BackendProbe::new();
    let (workspace, cx) = fixture(cx, &backend);
    let data = tempfile::tempdir().unwrap();
    let (runner, _events) = crate::code_run::test_runner(data.path().into(), "|");
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.runner = Some(std::rc::Rc::new(runner));
        workspace.open_inbox(window, cx);
    });
    cx.run_until_parked();
    // An answer that no longer holds: no session exists, so the next comparison clears it.
    workspace.update(cx, |workspace, _| {
        workspace.clashes = vec![Clash {
            first: "a".into(),
            second: "b".into(),
            files: vec!["contact.txt".into()],
        }];
    });
    cx.executor().advance_clock(Duration::from_secs(60));
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, _| assert_eq!(workspace.clashes, Vec::new()));
}
