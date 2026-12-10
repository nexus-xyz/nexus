//! The recording pill: a small view, always on screen while a capture runs, in its own floating window that the app
//! opens. It draws [`Look`] (`look.rs`): the red dot, the title, the time and Stop; the countdown before an auto-start;
//! what became of the capture, with Close. It redraws once a second while its clock runs, and not otherwise.

use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::look::{self, Look};
use crate::session::Snapshot;

/// The pill's size, for the window the app opens around it.
pub const WIDTH: f32 = 320.;
pub const HEIGHT: f32 = 44.;
pub const HEIGHT_WITH_NOTE: f32 = 76.;

/// What the pill shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// An auto-start counts down for `title` since `since`.
    Countdown {
        title: String,
        since: Instant,
    },
    Capture(Snapshot),
}

/// A press on the pill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillEvent {
    /// Stop the capture, or cancel the countdown.
    Stop,
    /// The countdown ran out: start the capture.
    CountdownDone,
    /// Close an ended or failed capture.
    Close,
}

pub struct MeetingPill {
    shown: Shown,
    _clock: Option<Task<()>>,
}

impl EventEmitter<PillEvent> for MeetingPill {}

impl MeetingPill {
    pub fn new(shown: Shown, cx: &mut Context<Self>) -> MeetingPill {
        let mut pill = MeetingPill { shown, _clock: None };
        pill.follow_clock(cx);
        pill
    }

    pub fn show(&mut self, shown: Shown, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            self.follow_clock(cx);
            cx.notify();
        }
    }

    /// What the pill draws now.
    pub fn look(&self, now: Instant) -> Option<Look> {
        match &self.shown {
            Shown::Countdown { title, since } => look::countdown(title, now - *since),
            Shown::Capture(snapshot) => look::look(snapshot, now),
        }
    }

    fn ticking(&self) -> bool {
        match &self.shown {
            Shown::Countdown { .. } => true,
            Shown::Capture(snapshot) => snapshot.state.captures(),
        }
    }

    /// A one-second clock while the time or the countdown shows; none otherwise.
    fn follow_clock(&mut self, cx: &mut Context<Self>) {
        if !self.ticking() {
            self._clock = None;
            return;
        }
        if self._clock.is_some() {
            return;
        }
        self._clock = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let going = this.update(cx, |pill, cx| {
                    if let Shown::Countdown { .. } = pill.shown
                        && pill.look(Instant::now()).is_none()
                    {
                        cx.emit(PillEvent::CountdownDone);
                    }
                    cx.notify();
                    pill.ticking()
                });
                if !matches!(going, Ok(true)) {
                    break;
                }
            }
        }));
    }
}

fn button(id: &'static str, text: &'static str, palette: nexus_desktop_ui::palette::Palette) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .px(px(10.))
        .py(px(3.))
        .rounded_full()
        .bg(palette.control_fill(false))
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(palette.control_fill(true)))
        .child(text)
}

impl Render for MeetingPill {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = nexus_desktop_ui::palette::current(cx);
        let Some(look) = self.look(Instant::now()) else {
            return div().id("meeting-pill-empty");
        };
        let dot = |color| div().size(px(8.)).flex_none().rounded_full().bg(color);
        let title = |title: String| div().flex_1().min_w_0().truncate().child(title);
        let line = div().flex().items_center().gap(px(8.)).w_full();
        let (row, note) = match look {
            Look::Countdown { title: name, left } => (
                line.child(dot(palette.destructive))
                    .child(title(format!("{name} · notes in {left}")))
                    .child(
                        button("meeting-pill-stop", "Stop", palette)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PillEvent::Stop))),
                    ),
                None,
            ),
            Look::Recording {
                title: name,
                clock,
                note,
            } => (
                line.child(dot(palette.destructive))
                    .child(title(name))
                    .child(div().text_color(palette.secondary).child(clock))
                    .child(
                        button("meeting-pill-stop", "Stop", palette)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PillEvent::Stop))),
                    ),
                note,
            ),
            Look::Stopping { title: name } => (
                line.child(dot(palette.faint))
                    .child(title(format!("{name} · saving the last words…"))),
                None,
            ),
            Look::Over { text, failed } => (
                line.child(dot(if failed { palette.warning } else { palette.faint }))
                    .child(title(text))
                    .child(
                        button("meeting-pill-close", "Close", palette)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PillEvent::Close))),
                    ),
                None,
            ),
        };
        div()
            .id("meeting-pill")
            .debug_selector(|| "meeting-pill".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .w(px(WIDTH))
            .px(px(14.))
            .py(px(8.))
            .rounded(px(22.))
            .bg(palette.menu)
            .border_1()
            .border_color(palette.border)
            .text_size(px(13.))
            .text_color(palette.foreground)
            .child(row)
            .children(note.map(|note| {
                div()
                    .id("meeting-pill-note")
                    .debug_selector(|| "meeting-pill-note".into())
                    .text_size(px(11.))
                    .text_color(palette.secondary)
                    .child(note)
            }))
    }
}

#[cfg(test)]
#[path = "pill_tests.rs"]
mod tests;
