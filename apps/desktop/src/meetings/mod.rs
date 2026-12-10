//! Meeting capture (`nexus-desktop-meetings`) in the app: the tray's Take Notes, the pill, the notice, the calendar
//! offer and the auto-start. macOS only.
//!
//! Hidden unless the Gateway answers `GET /v1/meetings/status` with `enabled: true` for the signed-in person. It is read
//! at each sign-in and account change; nothing local can show the feature while the Gateway has it off.
//!
//! The capture runs on the Gateway's runtime. Its snapshots come here, on GPUI's main thread, and drive the pill window
//! and the menu-bar item's text. The pill opens before the capture creates the meeting and closes only when the person
//! closes an ended capture: nobody is recorded without it on screen. On quit the capture tries its end; GPUI waits
//! only briefly, and the Gateway's heartbeat timeout ends what it did not reach. A next launch resumes nothing.

mod offer;
mod windows;

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use nexus_client::meetings::MeetingsStatus;
use nexus_desktop_meetings::capture::{Note, State};
use nexus_desktop_meetings::live::LiveStreams;
use nexus_desktop_meetings::start::{self, Asked, Begin};
use nexus_desktop_meetings::{Capture, MeetingsApi, Plan, Shown, Snapshot, look};

/// The Gateway's meeting routes for the signed-in person, and the runtime they run on.
#[derive(Clone)]
pub struct Access {
    pub api: Arc<dyn MeetingsApi>,
    pub runtime: tokio::runtime::Handle,
}

/// What the tray shows for meetings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Row {
    /// Meetings are off, or this is not a Mac: no row.
    #[default]
    Hidden,
    /// Take Notes, and the notice.
    Ready,
    /// A capture or its countdown runs: Stop Taking Notes.
    Capturing,
}

#[derive(Default)]
struct Meetings {
    status: Option<MeetingsStatus>,
    email: Option<String>,
    capture: Option<Capture>,
    /// An auto-start counting down, or a capture waiting on the notice.
    waiting: Option<Plan>,
    pill: Option<windows::Pill>,
    notice: Option<windows::Notice>,
    notes: Option<UnboundedSender<Note>>,
    _status: Option<Task<()>>,
    _calendar: Option<Task<()>>,
    _snapshots: Option<Task<()>>,
    _clock: Option<Task<()>>,
}

impl Global for Meetings {}

/// Whether `start` ran. Before it (and in windows tested without it), every entry point does nothing.
fn started(cx: &App) -> bool {
    cx.has_global::<Meetings>()
}

fn access(cx: &App) -> Option<Access> {
    crate::windows::gateway(cx).meetings()
}

/// Whether meetings show: a Mac, and the Gateway says on.
pub fn enabled(cx: &App) -> bool {
    cfg!(target_os = "macos")
        && cx
            .try_global::<Meetings>()
            .and_then(|meetings| meetings.status.as_ref())
            .is_some_and(|status| status.enabled)
}

pub fn row(cx: &App) -> Row {
    let Some(meetings) = cx.try_global::<Meetings>() else {
        return Row::Hidden;
    };
    if meetings.pill.is_some() && (meetings.waiting.is_some() || capturing(cx)) {
        return Row::Capturing;
    }
    if enabled(cx) { Row::Ready } else { Row::Hidden }
}

fn capturing(cx: &App) -> bool {
    cx.try_global::<Meetings>()
        .and_then(|meetings| meetings.capture.as_ref())
        .is_some_and(|capture| capture.snapshot().state.captures())
}

/// At launch: the notifications a capture sends, and the end on quit.
pub fn start(cx: &mut App) {
    let (notes, mut noted) = unbounded::<Note>();
    cx.set_global(Meetings {
        notes: Some(notes),
        ..Meetings::default()
    });
    cx.spawn(async move |cx| {
        while let Some(note) = noted.next().await {
            cx.update(|cx| notify(note, cx));
        }
    })
    .detach();
    cx.on_app_quit(|cx| {
        let quit = cx
            .try_global::<Meetings>()
            .and_then(|meetings| meetings.capture.as_ref())
            .map(Capture::quit);
        async move {
            if let Some(quit) = quit
                && quit.await.is_err()
            {
                log::warn!("meetings: the capture did not answer the quit");
            }
        }
    })
    .detach();
}

fn notify(note: Note, cx: &mut App) {
    let (title, body) = match note {
        Note::Recording => ("Nexus is taking notes", "Stop from the pill or the menu bar."),
        Note::SystemAudioLost => ("Call audio stopped", look::LOST),
    };
    cx.show_system_notification(SystemNotification {
        tag: "meeting-note".into(),
        title: title.into(),
        body: body.into(),
        actions: Vec::new(),
    });
}

/// The account changed (signed in, or switched): read whether meetings are on for it.
pub fn account(email: Option<String>, cx: &mut App) {
    if !cfg!(target_os = "macos") || !started(cx) {
        return;
    }
    let Some(access) = access(cx) else {
        return;
    };
    let asked = access.runtime.spawn(access.api.status());
    let task = cx.spawn(async move |cx| {
        let status = match asked.await {
            Ok(Ok(status)) => Some(status),
            Ok(Err(error)) => {
                log::info!("meetings: off ({error:?})");
                None
            }
            Err(error) => {
                log::warn!("meetings: the status read stopped ({error})");
                None
            }
        };
        cx.update(|cx| {
            let meetings = cx.global_mut::<Meetings>();
            meetings.status = status;
            meetings.email = email;
            meetings._calendar = None;
            if enabled(cx) {
                offer::watch(cx);
            }
            crate::tray::refresh(cx);
        });
    });
    cx.global_mut::<Meetings>()._status = Some(task);
}

/// Signed out: no meetings, and a capture in progress stops.
pub fn signed_out(cx: &mut App) {
    if !started(cx) {
        return;
    }
    if let Some(meetings) = cx.try_global::<Meetings>()
        && let Some(capture) = &meetings.capture
    {
        capture.stop();
    }
    let meetings = cx.global_mut::<Meetings>();
    meetings.status = None;
    meetings._calendar = None;
    meetings._status = None;
    crate::tray::refresh(cx);
}

/// Take Notes: for the calendar event under way, or titled "Meeting" without one.
pub fn take_notes(cx: &mut App) {
    if !enabled(cx) || row(cx) == Row::Capturing {
        return;
    }
    offer::under_way(cx);
}

/// A capture the person or an auto-start asked for: begins now, after the notice, after the countdown, or asks.
fn begin(asked: Asked, plan: Plan, outsiders: bool, cx: &mut App) {
    let seen = crate::desktop_settings::load().meeting_notice_seen.unwrap_or(false);
    match start::begin(asked, seen, outsiders) {
        Begin::Now => run(plan, cx),
        Begin::Notice => {
            cx.global_mut::<Meetings>().waiting = Some(plan);
            windows::open_notice(true, cx);
        }
        Begin::Countdown => {
            let shown = Shown::Countdown {
                title: plan.title().into(),
                since: Instant::now(),
            };
            cx.global_mut::<Meetings>().waiting = Some(plan);
            // The capture's own notification says it started; the pill counts down first.
            windows::show_pill(shown, cx);
            follow_clock(cx);
        }
        Begin::Ask => offer::ask(plan, cx),
    }
    crate::tray::refresh(cx);
}

/// The notice: Take Notes starts what waits on it, and the notice is not shown first again.
fn notice_continued(cx: &mut App) {
    if let Err(error) = crate::desktop_settings::update(|settings| {
        settings.meeting_notice_seen = Some(true);
        Ok(())
    }) {
        log::warn!("meetings: the notice was not saved as read ({error})");
    }
    if let Some(plan) = cx.global_mut::<Meetings>().waiting.take() {
        run(plan, cx);
    }
}

fn notice_dismissed(cx: &mut App) {
    cx.global_mut::<Meetings>().waiting = None;
    crate::tray::refresh(cx);
}

/// The notice from the menu, to read again.
pub fn show_notice(cx: &mut App) {
    if !started(cx) {
        return;
    }
    windows::open_notice(false, cx);
}

/// Start the capture: the pill shows first, then the capture runs and its snapshots drive it.
fn run(plan: Plan, cx: &mut App) {
    let Some(access) = access(cx) else { return };
    let Some(notes) = cx.global::<Meetings>().notes.clone() else {
        return;
    };
    let notify: Arc<dyn Fn(Note) + Send + Sync> = Arc::new(move |note| {
        notes.unbounded_send(note).ok();
    });
    let streams = LiveStreams::shared(access.runtime.clone(), access.api.clone());
    let capture = Capture::start(&access.runtime, access.api, streams, plan, notify);
    let mut snapshots = capture.watch();
    windows::show_pill(Shown::Capture(capture.snapshot()), cx);
    let task = cx.spawn(async move |cx| {
        while snapshots.changed().await.is_ok() {
            let snapshot = snapshots.borrow().clone();
            cx.update(|cx| shown(snapshot, cx));
        }
    });
    let meetings = cx.global_mut::<Meetings>();
    meetings.waiting = None;
    meetings.capture = Some(capture);
    meetings._snapshots = Some(task);
    follow_clock(cx);
    crate::tray::refresh(cx);
}

/// A new snapshot: the pill follows it; idle again, the capture and its pill go.
fn shown(snapshot: Snapshot, cx: &mut App) {
    if matches!(snapshot.state, State::Idle) {
        let meetings = cx.global_mut::<Meetings>();
        meetings.capture = None;
        meetings._snapshots = None;
        windows::close_pill(cx);
    } else {
        windows::show_pill(Shown::Capture(snapshot), cx);
    }
    crate::tray::refresh(cx);
}

/// The menu-bar item's text, once a second while the pill counts.
fn follow_clock(cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        loop {
            let title = cx.update(|cx| windows::pill_look(cx).and_then(|look| look::menu_bar_title(&look)));
            cx.update(|cx| crate::tray::set_title(cx, title.as_deref()));
            if title.is_none() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(1)).await;
        }
    });
    cx.global_mut::<Meetings>()._clock = Some(task);
}

/// Stop: the countdown cancels with nothing created; a capture stops.
pub fn stop(cx: &mut App) {
    if !started(cx) {
        return;
    }
    let meetings = cx.global_mut::<Meetings>();
    let counting = meetings.capture.is_none() && meetings.waiting.take().is_some();
    if let Some(capture) = &meetings.capture {
        capture.stop();
    }
    if counting {
        windows::close_pill(cx);
    }
    crate::tray::refresh(cx);
}

/// The countdown ran out: the capture starts.
fn countdown_done(cx: &mut App) {
    if let Some(plan) = cx.global_mut::<Meetings>().waiting.take() {
        run(plan, cx);
    }
}

/// Close an ended or failed capture.
fn close(cx: &mut App) {
    match cx.global::<Meetings>().capture.as_ref() {
        Some(capture) => capture.dismiss(),
        None => windows::close_pill(cx),
    }
}

/// A meeting notification's button. True when the notification was a meeting's.
pub fn answer(tag: &str, action: Option<&str>, cx: &mut App) -> bool {
    offer::answer(tag, action, cx)
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use nexus_client::meetings::MeetingsStatus;

    use super::{Meetings, Row, account, enabled, row, show_notice, signed_out, stop, take_notes};

    /// The sign-in reader and the tray reach these in windows that never ran `start`, as the app's tests open them.
    #[gpui_kit::test]
    fn before_start_every_entry_point_does_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            signed_out(cx);
            account(Some("ana@example.com".into()), cx);
            take_notes(cx);
            stop(cx);
            show_notice(cx);
            assert!(!cx.has_global::<Meetings>());
            assert_eq!(row(cx), Row::Hidden);
        });
    }

    #[gpui_kit::test]
    fn without_the_gateways_word_meetings_stay_hidden(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Meetings::default());
            assert!(!enabled(cx));
            assert_eq!(row(cx), Row::Hidden);
            cx.global_mut::<Meetings>().status = Some(MeetingsStatus {
                enabled: false,
                ask_before_externals: false,
                max_seconds: 14_400,
                heartbeat_timeout_seconds: 120,
                recording: None,
            });
            assert_eq!(row(cx), Row::Hidden, "the Gateway says off");
            cx.global_mut::<Meetings>().status.as_mut().expect("status").enabled = true;
            let shown = if cfg!(target_os = "macos") {
                Row::Ready
            } else {
                Row::Hidden
            };
            assert_eq!(row(cx), shown);
        });
    }
}
