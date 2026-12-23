//! The home's mark at a cold start. It spins in as the welcome mark does ([`super::spin`]), turns once in
//! [`super::spin::TURN`] while the window still loads, then eases onto its next resting angle over [`super::SLOW`] and
//! stays still. The brand turns the mark only while Nexus works: a window filling itself in is that work, and the mark
//! stops with it.
//!
//! Whoever knows what loads says when nothing waits any more ([`LaunchMark::busy`]); the mark settles at the next
//! check, and never turns past [`TURN_AT_MOST`]. Settled, it is the drawn mark with no animation, so it asks for no
//! frames. It is its own small view, so its frames redraw only the mark. Under less motion it stands still at its drawn
//! angle from the start.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::{
    Animation, AnimationExt as _, BackgroundExecutor, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Task, Window, div, px,
};

use super::spin::{SPIN_IN, layers, pose};

/// The longest the mark turns, whatever still loads: a read that never answers does not keep it moving.
pub const TURN_AT_MOST: Duration = Duration::from_secs(20);
/// How often the mark asks whether anything still loads.
const CHECK: Duration = Duration::from_millis(100);
/// The mark repeats every 60°: it rests on any multiple.
const REST_STEP: f32 = 60.;

/// The mark's angle, scale and light `elapsed` after it arrived, when it started to settle `settle` after it arrived
/// (None: it still turns). The second value says it is at rest for good.
pub fn launch_pose(elapsed: Duration, settle: Option<Duration>) -> ((f32, f32, f32), bool) {
    let Some(settle) = settle.filter(|settle| elapsed >= *settle) else {
        return (pose(elapsed), false);
    };
    // Settled before the spin-in ended: the spin-in itself lands on the drawn angle.
    if settle <= SPIN_IN {
        return if elapsed < SPIN_IN {
            (pose(elapsed), false)
        } else {
            ((0., 1., 1.), true)
        };
    }
    let (from, _, _) = pose(settle);
    let to = (from / REST_STEP).ceil() * REST_STEP;
    let t = (elapsed - settle).as_secs_f32() / super::SLOW.as_secs_f32();
    if t >= 1. {
        return ((0., 1., 1.), true);
    }
    ((from + (to - from) * super::ease_out(t), 1., 1.), false)
}

/// The home's mark at a cold start, `side` pixels, in the window's foreground ink.
pub struct LaunchMark {
    side: f32,
    since: Instant,
    /// When it started to settle, after `since`.
    settle: Option<Duration>,
    /// Set by whoever knows what loads: false once nothing waits.
    busy: Rc<Cell<bool>>,
    /// The executor's clock, which tests advance by hand.
    clock: BackgroundExecutor,
    _watch: Task<()>,
}

impl LaunchMark {
    /// A mark that spins in now and turns while `busy` holds.
    pub fn new(side: f32, busy: Rc<Cell<bool>>, cx: &mut Context<Self>) -> LaunchMark {
        let watch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CHECK).await;
                let Ok(done) = this.update(cx, |mark, cx| mark.check(cx)) else {
                    return;
                };
                if done {
                    return;
                }
            }
        });
        let clock = cx.background_executor().clone();
        LaunchMark {
            side,
            since: clock.now(),
            settle: None,
            busy,
            clock,
            _watch: watch,
        }
    }

    fn elapsed(&self) -> Duration {
        self.clock.now().saturating_duration_since(self.since)
    }

    /// Whether the mark is still or settling: true once nothing waits, or it turned for long enough.
    fn check(&mut self, cx: &mut Context<Self>) -> bool {
        let elapsed = self.elapsed();
        if self.settle.is_none() && (!self.busy.get() || elapsed >= TURN_AT_MOST) {
            self.settle = Some(elapsed);
        }
        let Some(settle) = self.settle else {
            return false;
        };
        // The last frame of the settle has drawn: draw the still mark, which asks for no more frames.
        let end = settle.max(SPIN_IN) + super::SLOW;
        if elapsed >= end {
            cx.notify();
            return true;
        }
        false
    }

    fn at_rest(&self) -> bool {
        self.settle
            .is_some_and(|settle| launch_pose(self.elapsed(), Some(settle)).1)
    }
}

impl Render for LaunchMark {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let color = cx
            .try_global::<crate::palette::Theme>()
            .map(|theme| theme.0.foreground)
            .unwrap_or_else(gpui_kit::white);
        let side = self.side;
        if cx.reduce_motion() || self.at_rest() {
            return layers(side, color, 0., 1., 1.).into_any_element();
        }
        let (since, settle, clock) = (self.since, self.settle, self.clock.clone());
        div()
            .size(px(side))
            .flex_none()
            .with_animation(
                ("launch-mark", settle.is_some() as usize),
                Animation::new(super::spin::TURN).repeat().with_max_fps(super::LOOP_FPS),
                move |frame, _| {
                    let elapsed = clock.now().saturating_duration_since(since);
                    let ((angle, scale, light), _) = launch_pose(elapsed, settle);
                    frame.child(layers(side, color, angle, scale, light))
                },
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_turns_while_the_window_loads() {
        let late = SPIN_IN + Duration::from_secs(3);
        assert_eq!(launch_pose(late, None), (pose(late), false));
    }

    #[test]
    fn it_settles_forward_onto_the_next_resting_angle() {
        let settle = SPIN_IN + Duration::from_secs(1);
        let (from, _, _) = pose(settle);
        assert!(from > 0. && from < REST_STEP, "{from}");
        let ((mid, _, _), done) = launch_pose(settle + super::super::SLOW / 2, Some(settle));
        assert!(!done);
        assert!(mid > from && mid < REST_STEP, "{mid} between {from} and {REST_STEP}");
        assert_eq!(
            launch_pose(settle + super::super::SLOW, Some(settle)),
            ((0., 1., 1.), true)
        );
    }

    #[test]
    fn settled_during_the_spin_in_it_rests_where_the_spin_in_lands() {
        let settle = SPIN_IN / 2;
        assert_eq!(launch_pose(SPIN_IN / 4, Some(settle)), (pose(SPIN_IN / 4), false));
        assert_eq!(
            launch_pose(SPIN_IN * 3 / 4, Some(settle)),
            (pose(SPIN_IN * 3 / 4), false)
        );
        assert_eq!(launch_pose(SPIN_IN, Some(settle)), ((0., 1., 1.), true));
    }

    /// A window with the mark, and a count of the times it asked to draw again.
    fn mark(
        busy: bool,
        cx: &mut gpui_kit::TestAppContext,
    ) -> (Rc<Cell<bool>>, Rc<Cell<usize>>, &mut gpui_kit::VisualTestContext) {
        let flag = Rc::new(Cell::new(busy));
        let shared = flag.clone();
        let (view, cx) = cx.add_window_view(|_, cx| LaunchMark::new(24., shared, cx));
        let asks = Rc::new(Cell::new(0));
        let count = asks.clone();
        cx.update(|_, cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)).detach());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (flag, asks, cx)
    }

    fn frames_over(asks: &Cell<usize>, span: Duration, cx: &mut gpui_kit::VisualTestContext) -> usize {
        let before = asks.get();
        let step = Duration::from_millis(10);
        let mut elapsed = Duration::ZERO;
        while elapsed < span {
            cx.executor().advance_clock(step);
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
            elapsed += step;
        }
        asks.get() - before
    }

    /// Once nothing waits, the mark settles and then asks for no frames: nothing moves while the app is idle.
    #[gpui_kit::test]
    fn once_nothing_waits_the_mark_stops_asking_for_frames(cx: &mut gpui_kit::TestAppContext) {
        let (busy, asks, cx) = mark(true, cx);
        assert!(
            frames_over(&asks, Duration::from_secs(2), cx) > 0,
            "it turns while busy"
        );
        busy.set(false);
        frames_over(&asks, Duration::from_secs(1), cx);
        assert_eq!(
            frames_over(&asks, Duration::from_secs(1), cx),
            0,
            "at rest it asks for none"
        );
    }

    #[gpui_kit::test]
    fn under_less_motion_the_launch_mark_stands_still(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let (_, asks, cx) = mark(true, cx);
        assert_eq!(frames_over(&asks, Duration::from_secs(1), cx), 0);
    }
}
