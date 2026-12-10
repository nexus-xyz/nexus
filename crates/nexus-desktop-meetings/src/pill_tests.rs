//! The pill in a window with no display.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{MeetingPill, PillEvent, Shown};
use crate::capture::{Ending, Started, State, System};
use crate::session::Snapshot;

fn recording() -> Shown {
    Shown::Capture(Snapshot {
        state: State::Recording {
            meeting: Started {
                id: "mtg_0123456789ab".into(),
                title: "Daily".into(),
            },
            system: System::On,
        },
        since: Some(Instant::now()),
        unsent: 0,
    })
}

fn open(
    shown: Shown,
    cx: &mut TestAppContext,
) -> (Entity<MeetingPill>, Rc<RefCell<Vec<PillEvent>>>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(nexus_desktop_ui::palette::Theme(
            nexus_desktop_ui::palette::Palette::for_choice(
                nexus_desktop_ui::palette::ThemeChoice::Dark,
                gpui_kit::WindowAppearance::Dark,
            ),
        ));
    });
    let (pill, cx) = cx.add_window_view(move |_, cx| MeetingPill::new(shown, cx));
    let events = Rc::new(RefCell::new(Vec::new()));
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&pill, move |_, event: &PillEvent, _| seen.borrow_mut().push(*event))
            .detach()
    });
    cx.run_until_parked();
    (pill, events, cx)
}

fn shows(selector: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn a_recording_pill_shows_stop_and_stop_asks_to_stop(cx: &mut TestAppContext) {
    let (_pill, events, cx) = open(recording(), cx);
    assert!(shows("meeting-pill", cx));
    assert!(!shows("meeting-pill-note", cx), "system audio is on: nothing to say");
    let stop = cx.debug_bounds("meeting-pill-stop").expect("the stop button");
    cx.simulate_click(stop.center(), Modifiers::default());
    assert_eq!(events.borrow().as_slice(), [PillEvent::Stop]);
}

#[gpui_kit::test]
fn the_countdown_asks_to_start_when_it_runs_out(cx: &mut TestAppContext) {
    let since = Instant::now() - Duration::from_secs(6);
    let (_pill, events, cx) = open(
        Shown::Countdown {
            title: "Daily".into(),
            since,
        },
        cx,
    );
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(events.borrow().as_slice(), [PillEvent::CountdownDone]);
}

#[gpui_kit::test]
fn an_ended_capture_offers_close_and_stops_its_clock(cx: &mut TestAppContext) {
    let (pill, events, cx) = open(recording(), cx);
    let ended = Shown::Capture(Snapshot {
        state: State::Ended {
            meeting: Started {
                id: "mtg_0123456789ab".into(),
                title: "Daily".into(),
            },
            ending: Ending::ByGateway,
        },
        since: None,
        unsent: 0,
    });
    pill.update(cx, |pill, cx| pill.show(ended, cx));
    assert!(pill.read_with(cx, |pill, _| pill._clock.is_none()));
    assert!(!shows("meeting-pill-stop", cx));
    let close = cx.debug_bounds("meeting-pill-close").expect("close");
    cx.simulate_click(close.center(), Modifiers::default());
    assert_eq!(events.borrow().as_slice(), [PillEvent::Close]);
}

#[gpui_kit::test]
fn a_microphone_only_capture_says_why(cx: &mut TestAppContext) {
    let shown = Shown::Capture(Snapshot {
        state: State::Recording {
            meeting: Started {
                id: "mtg_0123456789ab".into(),
                title: "Daily".into(),
            },
            system: System::Off(crate::capture::SystemOff::Unsupported),
        },
        since: Some(Instant::now()),
        unsent: 0,
    });
    let (_pill, _events, cx) = open(shown, cx);
    assert!(shows("meeting-pill-note", cx));
}
