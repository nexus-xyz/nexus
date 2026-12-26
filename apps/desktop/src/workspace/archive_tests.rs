//! Headless: archiving and settling a Code session from the sidebar, through a deferred fixture transport. The row
//! leaves first, the call goes once it has folded, and a failed call brings the row back.
use core::prelude::v1::test;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::channel::oneshot;
use gpui_kit::{Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::row_exit::{self, Frame};
use crate::workspace::machine_source::MachineSource;
use crate::workspace::runs::{Runs, Source};
use crate::workspace::{Auth, Workspace};

const ID: &str = "leaving-row";

type Reply = oneshot::Sender<Result<Value, String>>;

/// A call asked for: its name, its arguments and where its answer goes.
type Call = (&'static str, Value, Reply);

/// The updates and deletes asked for, each answered when the test says.
#[derive(Clone, Default)]
struct Rpc {
    updates: Arc<Mutex<Vec<Call>>>,
}

impl Rpc {
    fn runs(&self) -> Runs {
        let rpc = self.clone();
        Runs::deferred_source(
            Source::Local {
                data: "fixture-store".into(),
                scope: "fixture-org".into(),
            },
            Arc::new(move |name, args| {
                let (send, receive) = oneshot::channel();
                match name {
                    "wb_thread_update" | "wb_thread_delete" => rpc.updates.lock().unwrap().push((name, args, send)),
                    _ => drop(send.send(Err("Not in this fixture".into()))),
                }
                receive
            }),
        )
    }

    fn asked(&self) -> usize {
        self.updates.lock().unwrap().len()
    }

    fn answer(&self, answer: Result<Value, String>) -> Value {
        self.answer_call(answer).1
    }

    /// The last call's name and arguments, once answered with `answer`.
    fn answer_call(&self, answer: Result<Value, String>) -> (&'static str, Value) {
        let (name, args, reply) = self.updates.lock().unwrap().pop().expect("a call was asked for");
        reply.send(answer).unwrap();
        (name, args)
    }
}

fn fixture<'a>(cx: &'a mut TestAppContext, rpc: &Rpc) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    fixture_with(cx, rpc, ID)
}

/// The sidebar with one session `id` on this computer, which `rpc` answers for.
fn fixture_with<'a>(cx: &'a mut TestAppContext, rpc: &Rpc, id: &str) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = Auth::SignedIn;
        workspace
    });
    cx.run_until_parked();
    let runs = rpc.runs();
    workspace.update_in(cx, |workspace, _, _| {
        let mut session = crate::workspace::session_keys::tests::session(id);
        session.project_id = "proj".into();
        session.title = "Fix the build".into();
        workspace.projects = vec![crate::code::CodeProject {
            id: "proj".into(),
            name: "proj".into(),
            branch: Some("main".into()),
            pinned: false,
            remotes: Vec::new(),
            sessions: vec![session],
            machine: None,
            added_at: 0,
            empty_workspace: false,
        }];
        workspace.code_state.run_fixtures.insert(id.into(), runs);
    });
    (workspace, cx)
}

/// The row's frame once any motion has ended; `None` draws it as usual.
fn row(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<Frame> {
    let later = Instant::now() + Duration::from_secs(5);
    workspace.read_with(cx, |workspace, cx| {
        workspace.sidebar.state(cx).row_exits.frame(ID, later, false)
    })
}

fn notice(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Option<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace.notices.read(cx).current().map(|notice| notice.text.clone())
    })
}

#[gpui_kit::test]
fn a_settled_row_leaves_before_its_call_and_comes_back_when_it_fails(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = fixture(cx, &rpc);
    workspace.update_in(cx, |workspace, _, cx| workspace.settle_sessions(vec![ID.into()], cx));
    cx.run_until_parked();
    assert!(row(&workspace, cx).is_some_and(|frame| frame.leaving && frame.tint == 0.));
    assert_eq!(rpc.asked(), 0, "the call waits for the row to fold");
    cx.executor().advance_clock(row_exit::leave_length(false));
    cx.run_until_parked();
    let args = rpc.answer(Err("busy".into()));
    assert_eq!((&args["threadId"], &args["settled"]), (&json!(ID), &json!(true)));
    cx.run_until_parked();
    assert_eq!(row(&workspace, cx), None, "the row came back and rests");
}

#[gpui_kit::test]
fn an_archived_row_leaves_before_its_call_and_offers_undo(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = fixture(cx, &rpc);
    workspace.update_in(cx, |workspace, _, cx| workspace.archive_with_undo(vec![ID.into()], cx));
    cx.run_until_parked();
    assert!(row(&workspace, cx).is_some_and(|frame| frame.leaving && frame.tint == 0.));
    assert_eq!(rpc.asked(), 0, "the call waits for the row to fold");
    cx.executor().advance_clock(row_exit::leave_length(false));
    cx.run_until_parked();
    let args = rpc.answer(Ok(Value::Null));
    assert_eq!((&args["threadId"], &args["archived"]), (&json!(ID), &json!(true)));
    cx.run_until_parked();
    assert!(notice(&workspace, cx).is_some_and(|text| text.contains("Fix the build")));
    // Undo shows the row at once.
    workspace.update_in(cx, |workspace, _, cx| workspace.restore_sessions(vec![ID.into()], cx));
    assert_eq!(row(&workspace, cx), None);
}

/// A cloud child whose machine is gone has no session to archive: Archive forgets its row, as Delete does, with no Undo.
#[gpui_kit::test]
fn archiving_a_cloud_child_with_no_machine_forgets_it(cx: &mut TestAppContext) {
    const CHILD: &str = "cs_0123456789abcdef0123456789abcdef01234567";
    let rpc = Rpc::default();
    let (workspace, cx) = fixture_with(cx, &rpc, CHILD);
    workspace.update_in(cx, |workspace, _, cx| {
        workspace.archive_with_undo(vec![CHILD.into()], cx)
    });
    cx.run_until_parked();
    cx.executor().advance_clock(row_exit::leave_length(false));
    cx.run_until_parked();
    let (name, args) = rpc.answer_call(Ok(Value::Null));
    assert_eq!((name, &args["threadId"]), ("wb_thread_delete", &json!(CHILD)));
    cx.run_until_parked();
    let shown = workspace.read_with(cx, |workspace, cx| {
        workspace
            .notices
            .read(cx)
            .current()
            .map(|notice| (notice.text.clone(), notice.action.is_some()))
    });
    assert_eq!(shown, Some((row_exit::deleted_text("Fix the build"), false)));
}

/// The moving marks the sidebar's overlay draws, once the row has left `since` ago.
fn spinners_after_leave(
    workspace: &Entity<Workspace>,
    since: Instant,
    cx: &mut VisualTestContext,
) -> Vec<(gpui_kit::SharedString, crate::code::Status)> {
    workspace.update(cx, |workspace, cx| {
        workspace.sidebar.edit(cx, |sidebar, cx| {
            sidebar.row_exits.start(ID, row_exit::Leave::Delete, since);
            cx.notify();
        });
    });
    cx.run_until_parked();
    workspace.read_with(cx, |workspace, cx| workspace.sidebar.state(cx).marks.shown())
}

/// A running row that leaves takes its spinner with it. The spinner was drawn over the list, so it stayed in full
/// light while the row faded, and after the row folded, until a slow cloud delete answered.
#[gpui_kit::test]
fn a_leaving_rows_spinner_leaves_with_it(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = fixture(cx, &rpc);
    workspace.update(cx, |workspace, cx| {
        workspace.projects[0].sessions[0].activity.status = nexus_workbench::event::ThreadStatus::Running;
        cx.notify();
    });
    cx.run_until_parked();
    let spins = |shown: &[(gpui_kit::SharedString, crate::code::Status)]| shown.iter().any(|(id, _)| id == ID);
    let shown = workspace.read_with(cx, |workspace, cx| workspace.sidebar.state(cx).marks.shown());
    assert!(spins(&shown), "a running row spins over the list: {shown:?}");
    let fading = spinners_after_leave(&workspace, Instant::now(), cx);
    assert!(!spins(&fading), "a fading row's spinner fades with it: {fading:?}");
    let folded = Instant::now() - row_exit::leave_length(false) - Duration::from_secs(1);
    let folded = spinners_after_leave(&workspace, folded, cx);
    assert!(!spins(&folded), "a folded row shows no spinner: {folded:?}");
}

const CLOUD: &str = "cs_1";

/// The sidebar with session [`ID`] on this computer and [`CLOUD`] on a sleeping cloud machine.
fn cloud_fixture<'a>(cx: &'a mut TestAppContext, rpc: &Rpc) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (workspace, cx) = fixture(cx, rpc);
    workspace.update(cx, |workspace, cx| {
        let mut machine =
            crate::code::cloud_children::tests::machine("cm_1", CLOUD, crate::cloud::CloudState::Sleeping);
        machine.read = false;
        machine.info.title = Some("Fix login redirect".into());
        workspace.set_cloud_machines(vec![machine]);
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn drawn(cx: &mut VisualTestContext, selector: &'static str) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = drawn(cx, selector)
        .unwrap_or_else(|| panic!("{selector} is drawn"))
        .center();
    cx.simulate_click(at, gpui_kit::Modifiers::none());
    cx.run_until_parked();
}

/// Whether the cloud session's end went on. No cloud runs in this fixture, and only [`Workspace::end_cloud`] says so.
fn ended(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .composer
            .state(cx)
            .note
            .as_ref()
            .is_some_and(|note| note.as_ref() == crate::machines::NOT_HERE)
    })
}

/// The row's menu asks before a cloud session archives, and Cancel keeps it.
#[gpui_kit::test]
fn the_menus_archive_asks_before_it_deletes_a_cloud_session(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = cloud_fixture(cx, &rpc);
    let open = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.toggle_session_menu(CLOUD, false, window, cx)
        });
        click(cx, "session-archive-cs_1");
    };
    open(&workspace, cx);
    assert!(drawn(cx, "archive-ask").is_some(), "it asks");
    assert!(!ended(&workspace, cx), "nothing ends before the answer");
    click(cx, "archive-ask-cancel");
    assert!(drawn(cx, "archive-ask").is_none());
    assert!(!ended(&workspace, cx), "Cancel keeps it");

    open(&workspace, cx);
    click(cx, "archive-ask-go");
    assert!(drawn(cx, "archive-ask").is_none());
    assert!(ended(&workspace, cx), "the yes ends it");
}

/// Enter, down and up: a focused button answers when the key comes up.
fn enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").expect("a key"),
    });
    cx.run_until_parked();
}

/// Enter alone deletes nothing: the focus starts on Cancel. Tab reaches the other button.
#[gpui_kit::test]
fn the_question_keeps_the_session_on_a_bare_enter(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = cloud_fixture(cx, &rpc);
    let ask = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.archive_sessions(vec![CLOUD.into()], window, cx)
        });
        assert!(drawn(cx, "archive-ask").is_some(), "it asks");
    };
    ask(&workspace, cx);
    enter(cx);
    assert!(drawn(cx, "archive-ask").is_none(), "Enter answers");
    assert!(!ended(&workspace, cx), "with Cancel");

    ask(&workspace, cx);
    cx.simulate_keystrokes("tab");
    cx.run_until_parked();
    enter(cx);
    assert!(drawn(cx, "archive-ask").is_none());
    assert!(ended(&workspace, cx));
}

/// One question covers the whole archive: a session on this computer waits for the answer with the cloud one, and
/// Cancel keeps both.
#[gpui_kit::test]
fn a_mixed_archive_waits_for_the_answer(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = cloud_fixture(cx, &rpc);
    let archive = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.archive_sessions(vec![ID.into(), CLOUD.into()], window, cx)
        });
    };
    archive(&workspace, cx);
    click(cx, "archive-ask-cancel");
    cx.executor().advance_clock(row_exit::leave_length(false));
    cx.run_until_parked();
    assert_eq!((row(&workspace, cx), rpc.asked()), (None, 0), "both stay");

    archive(&workspace, cx);
    assert_eq!(row(&workspace, cx), None, "it waits for the answer");
    click(cx, "archive-ask-go");
    cx.executor().advance_clock(row_exit::leave_length(false));
    cx.run_until_parked();
    let args = rpc.answer(Ok(Value::Null));
    assert_eq!((&args["threadId"], &args["archived"]), (&json!(ID), &json!(true)));
    assert!(ended(&workspace, cx));
}

/// An archive on this computer has Undo, so it asks nothing.
#[gpui_kit::test]
fn an_archive_with_no_cloud_session_asks_nothing(cx: &mut TestAppContext) {
    let rpc = Rpc::default();
    let (workspace, cx) = cloud_fixture(cx, &rpc);
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.archive_sessions(vec![ID.into()], window, cx)
    });
    assert!(drawn(cx, "archive-ask").is_none());
    assert!(
        row(&workspace, cx).is_some_and(|frame| frame.leaving),
        "it leaves at once"
    );
}
