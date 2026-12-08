//! A Code session's transcript fades out above its dock, in every Transparency mode, on the same ground as the rest
//! of the pane.
//!
//! On an opaque window the fade is the page's own color laid over the text, from clear to solid.
//!
//! A see-through window's pane lets the desktop through its wash and veil (`frost.rs`), so any fill laid over the text
//! is denser than the ground around it, and shows as a band. There, the wash and the veil leave out the strip at the
//! transcript's foot ([`mark`], [`paint_ground`]), and the strip paints the ground itself in two layers of the same
//! color: one under the text and one over it ([`layer`]). Together they let exactly as much of the desktop through as
//! the wash and veil do, so the ground matches the pane's, row by row. The layer over the text can take at most the
//! pane's whole cover (`Look::pane_cover`, 0.9 to 0.96), so the text fades to a few percent rather than to nothing. It
//! gets there a few pixels above the dock, so where the dock clips the text, the text is already that faint.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::{Bounds, ContentMask, Hsla, IntoElement, Pixels, Styled, Window, canvas, fill, point, px, size};

use crate::frost::Look;

/// The fade's height, from clear to the dock's edge.
pub(super) const HEIGHT: f32 = 24.;

/// The share of the strip, from its top, over which the fade rises; below it the text stays at its faintest.
const RISE: f32 = 0.8;

/// How the transcript's foot meets the dock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Foot {
    /// Opaque: the ground's color over the text, from clear to solid.
    Fade(Hsla),
    /// See-through, over the window's wash and veil: they are cut out of the strip, and their color at the pane's whole
    /// cover (the alpha here) is painted under and over the text.
    Split(Hsla),
    /// See-through with no veil of the window's to cut (the IDE layout): any fill would show as a band, so the text
    /// meets the dock's edge plainly.
    Plain,
}

/// How the foot fades in `look`. `ide`: the IDE layout, where the window paints no veil over the pane
/// (`Workspace::render`).
pub(super) fn foot(look: &Look, ide: bool) -> Foot {
    if look.veil.a >= 1. {
        Foot::Fade(look.veil)
    } else if !ide && look.wash != look.veil {
        // The wash and the veil are one color (`Look::at`), so the two of them are that color at the pane's cover.
        Foot::Split(Hsla {
            a: look.pane_cover(),
            ..look.veil
        })
    } else {
        Foot::Plain
    }
}

/// How far the fade has risen at `along`: from 0 at the strip's top, easing in and out, to 1 at [`RISE`] and below.
fn rise(along: f32) -> f32 {
    let x = (along / RISE).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

/// The alphas of the layers under and over the text at `along` (0 at the strip's top, 1 at the dock's edge). Split, for
/// a ground of `cover` alpha: the two let through what the ground alone does, `(1 - under) * (1 - over) = 1 - cover`,
/// from the ground all under the text at the top to all over it where the fade has risen.
pub(super) fn alphas(foot: Foot, along: f32) -> (f32, f32) {
    let rise = rise(along.clamp(0., 1.));
    match foot {
        Foot::Fade(_) => (0., rise),
        Foot::Split(ground) => {
            let over = ground.a * rise;
            let under = 1. - (1. - ground.a) / (1. - over);
            (under.clamp(0., 1.), over)
        }
        Foot::Plain => (0., 0.),
    }
}

#[derive(Clone, Copy)]
pub(super) enum Layer {
    /// Before the transcript's list: under its text.
    Under,
    /// After the list: over its text.
    Over,
}

/// One of the strip's layers, at the foot of the `relative` transcript box. It paints in rows of device pixels, so
/// each row takes its exact alpha and no row's edge is antialiased into a seam.
pub(super) fn layer(foot: Foot, which: Layer) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let color = match foot {
                Foot::Fade(color) | Foot::Split(color) => color,
                Foot::Plain => return,
            };
            let scale = window.scale_factor();
            let rows = snapped(bounds, scale);
            let count = rows.len();
            for (row, band) in rows.into_iter().enumerate() {
                let (under, over) = alphas(foot, (row as f32 + 0.5) / count as f32);
                let alpha = match which {
                    Layer::Under => under,
                    Layer::Over => over,
                };
                if alpha > 0. {
                    window.paint_quad(fill(band, Hsla { a: alpha, ..color }));
                }
            }
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .bottom_0()
    .h(px(HEIGHT))
}

/// `bounds` on the device's pixel grid, as one band per row of pixels.
fn snapped(bounds: Bounds<Pixels>, scale: f32) -> Vec<Bounds<Pixels>> {
    let snap = |value: Pixels| (f32::from(value) * scale).round();
    let (left, right) = (snap(bounds.left()) / scale, snap(bounds.right()) / scale);
    let (top, bottom) = (snap(bounds.top()), snap(bounds.bottom()));
    let count = (bottom - top).max(0.) as usize;
    (0..count)
        .map(|row| {
            let y = (top + row as f32) / scale;
            Bounds::from_corners(
                point(px(left), px(y)),
                point(px(right), px((top + row as f32 + 1.) / scale)),
            )
        })
        .collect()
}

thread_local! {
    /// The strip the window's veil leaves out in this frame, in each window. The dock under it marks it as it is laid
    /// out ([`mark`]); the window clears it as it renders ([`clear`]), so a frame without a Code session has none. Every
    /// element is laid out before any paints, so the veil, painted first, reads this frame's strip.
    static STRIPS: RefCell<HashMap<u64, Bounds<Pixels>>> = RefCell::new(HashMap::new());
}

fn window_key(window: &Window) -> u64 {
    window.window_handle().window_id().as_u64()
}

/// Forget the window's strip: call it as the window renders, before anything is laid out.
pub(super) fn clear(window: &Window) {
    STRIPS.with(|strips| strips.borrow_mut().remove(&window_key(window)));
}

/// Marks the strip above its box, as wide as it, for the window's wash and veil to leave out: put it first in the dock's
/// `relative` row, as wide as the transcript over it. Marks nothing unless the foot is split.
pub(super) fn mark(foot: Foot) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            if matches!(foot, Foot::Split(_)) {
                let strip = Bounds::new(
                    point(bounds.left(), bounds.top() - px(HEIGHT)),
                    size(bounds.size.width, px(HEIGHT)),
                );
                let rows = snapped(strip, window.scale_factor());
                if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
                    let strip = Bounds::from_corners(first.origin, last.bottom_right());
                    STRIPS.with(|strips| strips.borrow_mut().insert(window_key(window), strip));
                }
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Paint the window's wash or veil with `paint`, everywhere but this frame's strip.
pub(super) fn paint_ground(window: &mut Window, paint: impl Fn(&mut Window)) {
    let strip = STRIPS.with(|strips| strips.borrow().get(&window_key(window)).copied());
    let Some(strip) = strip else {
        return paint(window);
    };
    let room = Bounds::new(point(px(0.), px(0.)), window.viewport_size());
    for part in around(room, strip) {
        window.with_content_mask(Some(ContentMask { bounds: part }), |window| paint(window));
    }
}

/// `room` without `hole`: up to four parts around it.
fn around(room: Bounds<Pixels>, hole: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let hole = hole.intersect(&room);
    if hole.is_empty() {
        return vec![room];
    }
    let part = |left: Pixels, top: Pixels, right: Pixels, bottom: Pixels| {
        Bounds::from_corners(point(left, top), point(right, bottom))
    };
    [
        part(room.left(), room.top(), room.right(), hole.top()),
        part(room.left(), hole.bottom(), room.right(), room.bottom()),
        part(room.left(), hole.top(), hole.left(), hole.bottom()),
        part(hole.right(), hole.top(), room.right(), hole.bottom()),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect()
}

#[cfg(test)]
#[path = "foot_fade_tests.rs"]
mod tests;
