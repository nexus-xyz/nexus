//! An open window reads the new-device notices at sign-in and once every poll after, from one loop.

use super::super::Workspace;
use super::POLL;
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};
use std::sync::Arc;

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            super::super::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn reads(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> usize {
    workspace.read_with(cx, |workspace, _| workspace.prompts.device_notice.reads)
}

/// Each poll reads once: the loop does not start another loop, so the reads grow by one a poll, not double.
#[gpui_kit::test]
fn each_poll_reads_once_from_one_loop(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let before = reads(&workspace, cx);
    workspace.update(cx, |workspace, cx| workspace.read_device_notices(cx));
    cx.run_until_parked();
    assert_eq!(reads(&workspace, cx), before + 1, "sign-in reads once");
    for tick in 1..=4 {
        cx.executor().advance_clock(POLL);
        cx.run_until_parked();
        assert_eq!(reads(&workspace, cx), before + 1 + tick, "poll {tick} reads once");
    }
}

/// A second sign-in in the same window reads at once and starts no second loop.
#[gpui_kit::test]
fn a_second_sign_in_starts_no_second_loop(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let before = reads(&workspace, cx);
    workspace.update(cx, |workspace, cx| workspace.read_device_notices(cx));
    workspace.update(cx, |workspace, cx| workspace.read_device_notices(cx));
    cx.run_until_parked();
    assert_eq!(reads(&workspace, cx), before + 2);
    cx.executor().advance_clock(POLL);
    cx.run_until_parked();
    assert_eq!(reads(&workspace, cx), before + 3, "one loop, so one read a poll");
}
