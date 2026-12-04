//! The rename form's events reach the window: Enter submits the trimmed title, leaving the field cancels, and a form
//! that is no longer the open one changes nothing. Headless: no Gateway, runner or agent processes.

use super::{RenameEvent, RenameTarget};
use crate::workspace::Workspace;
use crate::workspace::machine_source::MachineSource;
use gpui_kit::component::input::InputEvent;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};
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

#[gpui_kit::test]
fn the_rename_forms_events_reach_the_window(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    // Enter sends the trimmed title.
    let first = workspace.update_in(cx, |workspace, window, cx| {
        workspace.begin_rename("chat-1".into(), "  New title  ".into(), window, cx);
        let open = workspace.rename.as_ref().expect("the form is open");
        assert_eq!(open.target, RenameTarget::ChatRow("chat-1".into()));
        assert!(open.chat_row("chat-1").is_some());
        open.form.clone()
    });
    let sent = Rc::new(RefCell::new(Vec::new()));
    let _heard = cx.update({
        let sent = sent.clone();
        let heard = first.clone();
        move |_, cx| {
            cx.subscribe(&heard, move |_, event: &RenameEvent, _| {
                sent.borrow_mut().push(event.clone())
            })
        }
    });
    let input = first.read_with(cx, |form, _| form.input().clone());
    input.update(cx, |_, cx| {
        cx.emit(InputEvent::PressEnter {
            secondary: false,
            shift: false,
        })
    });
    cx.run_until_parked();
    assert_eq!(
        sent.borrow().as_slice(),
        [RenameEvent::Submit {
            title: "New title".into()
        }]
    );
    // The window closed the form on Submit.
    workspace.update(cx, |workspace, _| assert!(workspace.rename.is_none()));

    // A later rename replaces the earlier one, and the earlier form's Cancel leaves it open.
    let (stale, open) = workspace.update_in(cx, |workspace, window, cx| {
        workspace.begin_rename("chat-2".into(), "Two".into(), window, cx);
        let stale = workspace.rename.as_ref().unwrap().form.clone();
        workspace.begin_rename("chat-3".into(), "Three".into(), window, cx);
        (stale, workspace.rename.as_ref().unwrap().form.clone())
    });
    stale.update(cx, |_, cx| cx.emit(RenameEvent::Cancel));
    cx.run_until_parked();
    workspace.update(cx, |workspace, _| {
        let open = workspace.rename.as_ref().expect("the later form stays");
        assert_eq!(open.target, RenameTarget::ChatRow("chat-3".into()));
    });
    // Its own Cancel closes it.
    open.update(cx, |_, cx| cx.emit(RenameEvent::Cancel));
    cx.run_until_parked();
    workspace.update(cx, |workspace, _| assert!(workspace.rename.is_none()));
}
