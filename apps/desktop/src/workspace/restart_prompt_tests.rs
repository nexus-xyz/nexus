//! The restart prompt's snapshot and events: it shows the agents taken when it opened, sends exactly those on
//! "Stop agents & restart", and the window keeps it open with the error when the install cannot start.
//! Headless: no updater, runner or agent processes.

use super::{RestartAgent, RestartEvent};
use crate::workspace::Workspace;
use crate::workspace::machine_source::MachineSource;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
use nexus_workbench::update_restart::Session;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    cx.add_window_view(|window, cx| {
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
        workspace
    })
}

fn session(id: &str) -> Session {
    Session {
        id: id.into(),
        scope: "scope".into(),
        identity: "identity".into(),
        last_user: 1,
        last_turn_end: 2,
    }
}

#[gpui_kit::test]
fn the_restart_prompt_sends_its_snapshot_and_the_window_answers(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let prompt = workspace.update(cx, |workspace, cx| {
        workspace.ask_restart(vec![session("a"), session("b")], cx);
        workspace.prompts.restart_prompt.clone()
    });
    let agents = prompt.read_with(cx, |prompt, _| prompt.open.as_ref().map(|open| open.agents.clone()));
    assert_eq!(
        agents,
        Some(vec![
            RestartAgent {
                session: session("a"),
                title: "Saved agent".into()
            },
            RestartAgent {
                session: session("b"),
                title: "Saved agent".into()
            },
        ])
    );

    // "Stop agents & restart" sends exactly the snapshot.
    let sent = Rc::new(RefCell::new(Vec::new()));
    let _heard = cx.update({
        let sent = sent.clone();
        let heard = prompt.clone();
        move |_, cx| {
            cx.subscribe(&heard, move |_, event: &RestartEvent, _| {
                sent.borrow_mut().push(event.clone())
            })
        }
    });
    prompt.update(cx, |prompt, cx| prompt.confirm(cx));
    cx.run_until_parked();
    assert_eq!(
        sent.borrow().as_slice(),
        [RestartEvent::Restart {
            confirmed: vec![session("a"), session("b")]
        }]
    );
    // No update is ready here: the prompt stays open with the reason, on a fresh (empty) snapshot.
    prompt.read_with(cx, |prompt, _| {
        let open = prompt.open.as_ref().expect("the prompt stays open");
        assert_eq!(open.error.as_deref(), Some("This build has no updater."));
        assert!(open.agents.is_empty());
    });

    // Cancel closes it.
    prompt.update(cx, |_, cx| cx.emit(RestartEvent::Cancel));
    cx.run_until_parked();
    assert!(prompt.read_with(cx, |prompt, _| !prompt.is_open()));
}
