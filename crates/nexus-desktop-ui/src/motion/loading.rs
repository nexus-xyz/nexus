//! A part of a window that loads on its own (a sidebar list, the model chip, the usage gauge). Until its data comes it
//! shows a placeholder at its final size, so nothing moves when the content takes its place. The placeholder stays
//! still for [`HOLD_OFF`]: a read that answers sooner shows no loader at all. Then it breathes ([`BREATHE`], opacity
//! 1 to .62 and back), and stops after [`WAIT_AT_MOST`], when a loader would only say that something is stuck.
//!
//! The content arrives with [`land`]: it rises 4 px and fades in over [`UI_LONG`], each row [`STAGGER`] after the one
//! above it. Only content that was waiting moves, and only just after it landed: a part drawn again later, or one whose
//! data was there at once, shows in place. Under less motion both stand still (GPUI's one-shot animations end at once).

use std::time::Duration;

use web_time::Instant;

use gpui_kit::{Animation, AnimationExt as _, AnyElement, App, ElementId, IntoElement, Styled, px};

use super::{BREATHE, HOLD_OFF, LOOP_FPS, UI_LONG, ease_out};

/// How long after the row above it a row lands, in a list that lands at once.
pub const STAGGER: Duration = Duration::from_millis(30);
/// The rows that land one after another; the rest land with the last of them.
pub const STAGGER_ROWS: usize = 8;
/// How long a placeholder breathes before it stands still.
pub const WAIT_AT_MOST: Duration = Duration::from_secs(20);
/// How far a placeholder's light falls at the middle of a breath.
const BREATH_DEPTH: f32 = 0.38;
/// How long after its data landed a part still moves in: a frame drawn late still plays the whole motion.
const LANDING_WINDOW: Duration = Duration::from_millis(600);

/// A placeholder's opacity `elapsed` after it started to wait.
pub fn waiting_opacity(elapsed: Duration) -> f32 {
    if elapsed < HOLD_OFF || elapsed >= WAIT_AT_MOST {
        return 1.;
    }
    let phase = ((elapsed - HOLD_OFF).as_secs_f32() / BREATHE.as_secs_f32()).fract();
    1. - BREATH_DEPTH * (0.5 - 0.5 * (phase * std::f32::consts::TAU).cos())
}

/// `placeholder`, waiting since `since`: still, then breathing. The breath is one animation of [`WAIT_AT_MOST`], not
/// a repeating one: it ends by itself, at full light, and then asks for no frames even if nothing draws it again.
pub fn waiting<E: IntoElement + Styled + 'static>(
    placeholder: E,
    id: impl Into<ElementId>,
    since: Instant,
    cx: &App,
) -> AnyElement {
    if cx.reduce_motion() || since.elapsed() >= WAIT_AT_MOST {
        return placeholder.into_any_element();
    }
    placeholder
        .with_animation(
            id,
            Animation::new(WAIT_AT_MOST).with_max_fps(LOOP_FPS),
            move |placeholder, delta| {
                let light = if delta >= 1. {
                    1.
                } else {
                    waiting_opacity(since.elapsed())
                };
                placeholder.opacity(light)
            },
        )
        .into_any_element()
}

/// The delay of the `row`th row of a list that lands at once.
pub fn row_delay(row: usize) -> Duration {
    STAGGER * row.min(STAGGER_ROWS) as u32
}

/// Whether content that `landed` (None: it never waited) still moves in.
pub fn landing(landed: Option<Instant>) -> bool {
    landed.is_some_and(|at| at.elapsed() < LANDING_WINDOW)
}

/// `content`, the `row`th row of a part whose data `landed` (None: it never waited): it rises into place if it just
/// landed, else it shows in place.
pub fn land<E: IntoElement + Styled + 'static>(
    content: E,
    id: impl Into<ElementId>,
    landed: Option<Instant>,
    row: usize,
) -> AnyElement {
    if !landing(landed) {
        return content.into_any_element();
    }
    let delay = row_delay(row);
    let length = delay + UI_LONG;
    content
        .with_animation(id, Animation::new(length), move |content, delta| {
            let into = length.as_secs_f32() * delta - delay.as_secs_f32();
            let t = ease_out((into / UI_LONG.as_secs_f32()).clamp(0., 1.));
            content.opacity(t).relative().top(px(4. * (1. - t)))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_placeholder_is_still_until_the_hold_off_then_breathes() {
        assert_eq!(waiting_opacity(Duration::ZERO), 1.);
        assert_eq!(waiting_opacity(HOLD_OFF - Duration::from_millis(1)), 1.);
        let deepest = waiting_opacity(HOLD_OFF + BREATHE / 2);
        assert!((deepest - (1. - BREATH_DEPTH)).abs() < 1e-3, "{deepest}");
        assert!((waiting_opacity(HOLD_OFF + BREATHE) - 1.).abs() < 1e-3);
    }

    #[test]
    fn a_placeholder_stops_breathing_when_the_wait_is_long() {
        assert_eq!(waiting_opacity(WAIT_AT_MOST), 1.);
    }

    #[test]
    fn rows_land_one_after_another_up_to_the_cap() {
        assert_eq!(row_delay(0), Duration::ZERO);
        assert_eq!(row_delay(2), STAGGER * 2);
        assert_eq!(row_delay(STAGGER_ROWS + 5), row_delay(STAGGER_ROWS));
    }

    #[test]
    fn only_content_that_just_landed_moves() {
        assert!(landing(Some(Instant::now())));
        assert!(!landing(None), "data that was there at once shows in place");
        let earlier = Instant::now()
            .checked_sub(LANDING_WINDOW)
            .expect("a clock that far back");
        assert!(!landing(Some(earlier)), "drawn again later, it shows in place");
    }
}
