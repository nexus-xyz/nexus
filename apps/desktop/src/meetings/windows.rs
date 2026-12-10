//! The meeting windows: the pill, floating at the top right of the main display over other apps and on every Space, and
//! the notice, a small window in the middle. GPUI cannot hide a window, so each closes and opens again.

use gpui_kit::*;
use nexus_desktop_meetings::look::Look;
use nexus_desktop_meetings::notice::{self, NoticeEvent, NoticeSheet};
use nexus_desktop_meetings::pill::{self, MeetingPill, PillEvent, Shown};

use super::Meetings;

/// From the display's top and right edges.
const MARGIN: f32 = 12.;

pub(super) struct Pill {
    window: AnyWindowHandle,
    view: Entity<MeetingPill>,
    _events: Subscription,
}

pub(super) struct Notice {
    window: AnyWindowHandle,
    _events: Subscription,
}

fn floating(bounds: Bounds<Pixels>, focus: bool, cx: &App) -> WindowOptions {
    WindowOptions {
        titlebar: None,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        focus,
        show: true,
        // Over other apps, with no Dock or taskbar entry, as the panel (`panel.rs`).
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        display_id: cx.primary_display().map(|display| display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some(crate::app_id::get()),
        window_decorations: Some(WindowDecorations::Client),
        ..WindowOptions::default()
    }
}

fn pill_bounds(cx: &App) -> Bounds<Pixels> {
    let size = size(px(pill::WIDTH), px(pill::HEIGHT_WITH_NOTE));
    let origin = cx.primary_display().map_or(point(px(MARGIN), px(MARGIN)), |display| {
        let screen = display.bounds();
        point(
            screen.right() - size.width - px(MARGIN),
            screen.top() + px(MARGIN) + px(24.),
        )
    });
    Bounds { origin, size }
}

/// Show `shown` on the pill, opening it when it is not up.
pub(super) fn show_pill(shown: Shown, cx: &mut App) {
    if let Some(open) = cx.global::<Meetings>().pill.as_ref() {
        let view = open.view.clone();
        view.update(cx, |pill, cx| pill.show(shown, cx));
        return;
    }
    let options = floating(pill_bounds(cx), false, cx);
    let opened = gpui_kit::open_window(options, cx, |_, cx| cx.new(|cx| MeetingPill::new(shown, cx)));
    let (window, view) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            // No pill, no capture: nobody is recorded without it on screen.
            log::error!("meetings: the pill did not open ({error}); the capture stops");
            super::stop(cx);
            return;
        }
    };
    // Deferred: closing the pill drops this subscription, which must not happen inside its own callback.
    let events = cx.subscribe(&view, |_, event: &PillEvent, cx| {
        let event = *event;
        cx.defer(move |cx| match event {
            PillEvent::Stop => super::stop(cx),
            PillEvent::CountdownDone => super::countdown_done(cx),
            PillEvent::Close => super::close(cx),
        });
    });
    cx.global_mut::<Meetings>().pill = Some(Pill {
        window,
        view,
        _events: events,
    });
}

pub(super) fn close_pill(cx: &mut App) {
    if let Some(open) = cx.global_mut::<Meetings>().pill.take()
        && let Err(error) = open.window.update(cx, |_, window, _| window.remove_window())
    {
        log::warn!("meetings: the pill's window was already gone ({error})");
    }
}

/// What the pill draws now, while it is up.
pub(super) fn pill_look(cx: &App) -> Option<Look> {
    let open = cx.try_global::<Meetings>()?.pill.as_ref()?;
    open.view.read(cx).look(std::time::Instant::now())
}

/// The notice: before a capture (`before_capture`) with Take Notes and Cancel, or to read again with Close.
pub(super) fn open_notice(before_capture: bool, cx: &mut App) {
    close_notice(cx);
    let bounds = Bounds::centered(None, size(px(notice::WIDTH), px(notice::HEIGHT)), cx);
    let mut options = floating(bounds, true, cx);
    options.window_background = WindowBackgroundAppearance::Opaque;
    let opened = gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| NoticeSheet::new(before_capture)));
    let (window, view) = match opened {
        Ok(opened) => opened,
        Err(error) => {
            log::error!("meetings: the notice did not open ({error})");
            super::notice_dismissed(cx);
            return;
        }
    };
    // Deferred: closing the notice drops this subscription, which must not happen inside its own callback.
    let events = cx.subscribe(&view, |_, event: &NoticeEvent, cx| {
        let event = *event;
        cx.defer(move |cx| {
            close_notice(cx);
            match event {
                NoticeEvent::Continue => super::notice_continued(cx),
                NoticeEvent::Dismiss => super::notice_dismissed(cx),
            }
        });
    });
    cx.global_mut::<Meetings>().notice = Some(Notice {
        window,
        _events: events,
    });
}

fn close_notice(cx: &mut App) {
    if let Some(open) = cx.global_mut::<Meetings>().notice.take()
        && let Err(error) = open.window.update(cx, |_, window, _| window.remove_window())
    {
        log::warn!("meetings: the notice's window was already gone ({error})");
    }
}
