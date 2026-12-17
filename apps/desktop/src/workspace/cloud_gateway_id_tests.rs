//! A cloud session that its machine no longer holds as its latest, opened by Gateway's id (`cs_…`). Its sidebar row
//! opened with "Its messages show here once you send one.", and a message to it went to this computer's runner, which
//! answered "No session cs_…".

use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use crate::cloud::CloudState;
use crate::code::cloud_children::tests;
use crate::workspace::machine_source::MachineSource;
use crate::workspace::{Auth, Workspace};

/// Machine `cm_1` runs a later session (`2`) now; Gateway's row names session `1`, its thread `t_1` and the machine.
fn workspace(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _) = crate::gateway::Gateway::start();
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    cx.add_window_view(|window, cx| {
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
        workspace.cloud_machines = vec![tests::machine("cm_1", &tests::id(2), CloudState::Sleeping)];
        let row = serde_json::json!({
            "id": tests::id(1), "threadId": "t_1", "state": "running", "depth": 0, "machine": { "id": "cm_1" }
        });
        let row = serde_json::from_value(row).expect("a Gateway session");
        workspace.code_state.gateway_tree.answered(Some(vec![row]));
        workspace
    })
}

#[gpui_kit::test]
fn an_earlier_session_opens_by_its_thread_and_sends_to_its_machine(cx: &mut TestAppContext) {
    let (workspace, cx) = workspace(cx);
    workspace.read_with(cx, |workspace, _| {
        let id = tests::id(1);
        // Its history is kept under the thread: by Gateway's id it opened empty.
        assert_eq!(workspace.change_target(&id), "t_1");
        let machine = workspace
            .cloud_machine_of_session("t_1")
            .map(|machine| machine.id.as_str());
        assert_eq!(machine, Some("cm_1"), "the open session finds its sleeping machine");
        for id in [id.as_str(), "t_1"] {
            assert!(
                matches!(workspace.runs(id), Some(crate::workspace::runs::Runs::There(_))),
                "{id}: a message goes to the machine, not this computer's runner"
            );
        }
    });
}
