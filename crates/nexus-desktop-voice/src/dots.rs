//! The End call pill's three dots, a view of their own so their frames redraw only the dots. `motion.rs` holds the
//! maths. They take frames only while they follow a voice, pulse, or ease to rest; still dots and a call that ended
//! take none. Under Reduce motion they stand still in their colour, and the state word carries the state.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::call::VoiceState;
use super::motion::{Dot, FRAME_MS, Mode, fade, moving, step, target};

/// A dot's diameter at rest, and the room between two dots.
const DOT: f32 = 5.;
const GAP: f32 = 3.;
/// The room the dots keep, so the loudest dot never moves the pill's label.
const ROOM: f32 = DOT * super::motion::MAX_SCALE;

pub struct CallDots {
    /// The voice's level, 0 to 1, as the call last set it. A spoken word's pulse fades here.
    level: Rc<Cell<f32>>,
    mode: Mode,
    dots: [Dot; 3],
    /// Ms the dots have moved, for Thinking's pulse.
    clock: f32,
    last: Option<Instant>,
    running: bool,
    _frames: Option<Task<()>>,
}

impl CallDots {
    pub fn new(level: Rc<Cell<f32>>) -> CallDots {
        CallDots {
            level,
            mode: Mode::Think,
            dots: [Dot::REST; 3],
            clock: 0.,
            last: None,
            running: false,
            _frames: None,
        }
    }

    /// The call moved: the dots ease to the new mode from where they are.
    pub fn set(&mut self, state: VoiceState, muted: bool, cx: &mut Context<Self>) {
        let mode = Mode::of(state, muted);
        if mode == self.mode {
            return;
        }
        self.mode = mode;
        self.wake(cx);
        cx.notify();
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Whether the dots take frames now.
    #[cfg(any(test, feature = "test-support"))]
    pub fn running(&self) -> bool {
        self.running
    }

    /// Start the frames, unless they run or have no reason to.
    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.running || !moving(self.mode, &self.dots, cx.reduce_motion()) {
            return;
        }
        self.running = true;
        self.last = Some(cx.background_executor().now());
        let interval = Duration::from_secs_f32(FRAME_MS / 1000.);
        self._frames = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let go = this.update(cx, |dots, cx| {
                    let moving = dots.tick(cx.background_executor().now(), cx.reduce_motion());
                    cx.notify();
                    dots.running = moving;
                    moving
                });
                if !go.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    /// Move the clock to `now` and each dot one frame on. Whether they still move.
    fn tick(&mut self, now: Instant, reduce: bool) -> bool {
        let dt = self.last.map_or(FRAME_MS, |last| {
            now.saturating_duration_since(last).as_secs_f32() * 1000.
        });
        self.last = Some(now);
        self.clock += dt;
        let level = self.level.get();
        if self.mode == Mode::Speak && level > 0. {
            self.level.set(fade(level, dt));
        }
        let (mode, clock) = (self.mode, self.clock);
        self.dots = std::array::from_fn(|k| {
            if reduce {
                Dot::REST
            } else {
                step(self.dots[k], target(mode, k, level, clock, reduce), dt)
            }
        });
        moving(self.mode, &self.dots, reduce)
    }
}

impl Render for CallDots {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = nexus_desktop_ui::palette::current(cx);
        let color = if self.mode.live() {
            palette.status_info
        } else {
            palette.faint
        };
        let dots = self.dots;
        div()
            .id("voice-dots")
            .debug_selector(|| "voice-dots".into())
            .flex_none()
            .w(px(3. * DOT + 2. * GAP + (ROOM - DOT)))
            .h(px(ROOM))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds: Bounds<Pixels>, _, window, _| {
                        let middle = bounds.center().y;
                        let left = bounds.origin.x + px((ROOM - DOT) / 2.);
                        for (k, dot) in dots.iter().enumerate() {
                            let r = DOT / 2. * dot.scale;
                            let centre = left + px(DOT / 2. + k as f32 * (DOT + GAP));
                            let at = point(centre - px(r), middle - px(r));
                            window.paint_quad(
                                fill(
                                    Bounds::new(at, size(px(2. * r), px(2. * r))),
                                    color.opacity(dot.opacity),
                                )
                                .corner_radii(Corners::all(px(r))),
                            );
                        }
                    },
                )
                .size_full(),
            )
    }
}
