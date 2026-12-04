//! The composer is a view of its own: typing draws it and not the window, and what it asks of the window arrives as
//! an event.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::composer::ComposerEvent;
use crate::workspace::pane::{Region, drawn};
use crate::workspace::{Auth, View, Workspace};
use gpui_kit::{Entity, Task, TestAppContext, VisualTestContext};

fn fixture(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    let (gateway, _gateway_events) = crate::gateway::Gateway::start();
    let (_send, events) = futures::channel::mpsc::unbounded();
    let (_arrive, arrivals) = futures::channel::mpsc::unbounded();
    let (workspace, cx) = cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            std::sync::Arc::new(gateway),
            events,
            arrivals,
            false,
            crate::workspace::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = Task::ready(());
        workspace
    });
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.auth = Auth::SignedIn;
        workspace.view = View::Chat;
        workspace.composer.text.update(cx, |text, cx| text.focus(window, cx));
        cx.notify();
    });
    cx.run_until_parked();
    (workspace, cx)
}

#[gpui_kit::test]
fn typing_draws_the_composer_and_not_the_window(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    // The first character starts a draft, and the sidebar marks the chat as drafted. Count from the second one.
    cx.simulate_input("h");
    cx.run_until_parked();
    let workspace_notifies = Rc::new(Cell::new(0));
    let _watch = cx.update(|_, cx| {
        let seen = workspace_notifies.clone();
        cx.observe(&workspace, move |_, _| seen.set(seen.get() + 1))
    });
    let composer_before = drawn::count(Region::Composer);
    let sidebar_before = drawn::count(Region::Sidebar);
    let transcript_before = drawn::count(Region::ChatTranscript);

    cx.simulate_input("e");
    cx.run_until_parked();
    cx.simulate_input("llo");
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        assert_eq!(workspace.composer.text.read(cx).value().as_ref(), "hello");
        assert!(!workspace.composer.state(cx).empty, "the composer knows it holds text");
    });
    assert!(
        drawn::count(Region::Composer) > composer_before,
        "the composer draws again"
    );
    assert_eq!(workspace_notifies.get(), 0, "the window around it is left be");
    assert_eq!(
        drawn::count(Region::Sidebar),
        sidebar_before,
        "the sidebar keeps its frame"
    );
    assert_eq!(
        drawn::count(Region::ChatTranscript),
        transcript_before,
        "the transcript keeps its frame"
    );
}

#[gpui_kit::test]
fn enter_in_the_composer_asks_the_window_to_send(cx: &mut TestAppContext) {
    let (workspace, cx) = fixture(cx);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let model = workspace.read_with(cx, |workspace, _| workspace.composer.model.clone());
    let _watch = cx.update(|_, cx| {
        let asked = asked.clone();
        cx.subscribe(&model, move |_, event: &ComposerEvent, _| {
            asked.borrow_mut().push(event.clone())
        })
    });

    cx.simulate_input("hi");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    let asked = asked.borrow();
    assert!(asked.contains(&ComposerEvent::Edited), "typing says the text changed");
    assert!(
        asked.contains(&ComposerEvent::Send { now: false }),
        "Enter asks the window to send: {asked:?}"
    );
}
