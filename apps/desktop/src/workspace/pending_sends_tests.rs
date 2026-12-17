//! A message sent to the open session shows in its transcript, with the now line under it, until the log has it.
use core::prelude::v1::test;

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::cloud::CloudState;
use crate::code::Block;
use crate::code::cloud_children::tests;
use crate::workspace::cloud_outgoing::last_logged;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::{Auth, View, Workspace};

/// Session `t_1` open with its log loaded; `machines` are the cloud machines the window knows.
fn open_session(
    cx: &mut TestAppContext,
    machines: Vec<crate::machines::CloudView>,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.auth = Auth::SignedIn;
        workspace.cloud_machines = machines;
        let mut view = crate::workspace::code_view::new_code_view("t_1".into(), window, cx);
        view.loaded = true;
        workspace.view = View::Code(view);
        workspace
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn send(workspace: &Entity<Workspace>, cx: &mut VisualTestContext, text: &str) {
    workspace.update(cx, |workspace, cx| {
        let View::Code(view) = &workspace.view else {
            unreachable!()
        };
        let after = last_logged(view.loaded, &view.blocks);
        workspace.cloud_ui.outgoing.sent("t_1", text.into(), after);
        workspace.start_send_clock();
        cx.notify();
    });
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector).is_some()
}

fn user(seq: i64, text: &str) -> Block {
    Block::User {
        seq,
        at: 0,
        text: text.into(),
        from: None,
        rewound: false,
        images: 0,
        image_data: Vec::new(),
    }
}

#[gpui_kit::test]
fn a_sent_message_shows_with_the_now_line_until_the_log_has_it(cx: &mut TestAppContext) {
    let (workspace, cx) = open_session(cx, Vec::new());
    assert!(!drawn(cx, "code-working-line"), "an idle session has no now line");
    send(&workspace, cx, "Now open a PR and link the issue.");
    assert!(drawn(cx, "pending-send-0"), "the message shows at once");
    assert!(drawn(cx, "code-working-line"), "the now line starts with the send");

    // The log has the message: its own row takes the bubble's place, and the line goes on until the turn begins.
    workspace.update(cx, |workspace, cx| {
        if let View::Code(view) = &mut workspace.view {
            view.blocks.push(user(3, "Now open a PR and link the issue."));
            // One row per block, then the tail, as a read of the log leaves the list.
            let rows = view.list.item_count();
            view.list.splice(0..rows, view.blocks.len() + 1);
        }
        cx.notify();
    });
    assert!(!drawn(cx, "pending-send-0"), "it never shows twice");
    assert!(drawn(cx, "code-working-line"), "still on its way to the agent");

    // The send ended with no turn running (a native command, say): the line leaves with it.
    workspace.update(cx, |workspace, cx| {
        workspace.cloud_ui.outgoing.answered("t_1");
        workspace.sync_working();
        cx.notify();
    });
    assert!(!drawn(cx, "code-working-line"), "nothing is on its way");
}

#[gpui_kit::test]
fn a_message_waiting_for_a_cloud_machine_shows_only_in_the_queue(cx: &mut TestAppContext) {
    let machine = tests::machine("cm_1", "t_1", CloudState::Starting);
    let (workspace, cx) = open_session(cx, vec![machine]);
    workspace.update(cx, |workspace, _| workspace.sending_to_cloud("t_1"));
    send(&workspace, cx, "Pick this up after the restart");
    assert!(
        drawn(cx, "on-queue-outgoing-0"),
        "the queue shows it while the machine wakes"
    );
    assert!(!drawn(cx, "pending-send-0"), "not in the transcript as well");
}
