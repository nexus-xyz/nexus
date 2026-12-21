//! The hover card's frame: a pinned head, a body that scrolls between it and the foot, and a pinned foot with the
//! pull request's action. The title and the card's one action stay in sight however far the body scrolls.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::sidebar::hint;
use crate::motion::{self, Tween, TweenExt as _};
use crate::palette::Palette;
use crate::workspace::glass::FloatingGround;

const WIDTH: f32 = 280.;
/// Pull requests get room for their titles and review text.
const WIDE: f32 = 384.;
/// The card's padding, and the gap between its lines.
const PAD: f32 = 12.;
const GAP: f32 = 8.;
/// The foot's padding over its button, under its rule.
const FOOT_TOP: f32 = 10.;

/// What the card shows, by zone.
pub(super) struct Zones {
    /// The title row, the state line and a cloud session's detail. It never scrolls.
    pub(super) head: Vec<AnyElement>,
    /// Everything else, in order. It scrolls once the card meets its height cap.
    pub(super) body: Vec<AnyElement>,
    /// The pull request's read time and open button, when the session has its own pull request.
    pub(super) foot: Option<AnyElement>,
}

/// The card's title row: the whole title, then its age when it is known.
pub(super) fn title_row(title: String, age: Option<String>, palette: Palette) -> Div {
    h_flex()
        .items_start()
        .gap(px(GAP))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.strong)
                .debug_selector(|| "session-peek-title".into())
                .child(title),
        )
        .children(age.map(|age| div().pt(px(1.)).child(hint(age, palette))))
}

/// The card around `zones`. `scroll` tracks the body, the card's only scroll target: the card itself never scrolls.
pub(super) fn frame(
    zones: Zones,
    wide: bool,
    scroll: &ScrollHandle,
    reduce_motion: bool,
    palette: Palette,
    window: &Window,
) -> Stateful<Div> {
    let width = if wide { WIDE } else { WIDTH };
    let viewport = window.viewport_size();
    let footed = zones.foot.is_some();
    // The head and the body each take half the gap between them, so together they keep the card's one gap.
    let head = v_flex()
        .relative()
        .flex_none()
        .w_full()
        .min_w(px(0.))
        .px(px(PAD))
        .pt(px(PAD))
        .pb(px(GAP / 2.))
        .gap(px(GAP))
        .children(zones.head)
        .children(head_rule(scroll, reduce_motion, palette));
    let body = v_flex()
        .id("session-peek-body")
        .flex_1()
        .min_h(px(0.))
        .w_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .debug_selector(|| "session-peek-body".into())
        .child(
            v_flex()
                .flex_none()
                .w_full()
                .min_w(px(0.))
                .px(px(PAD))
                .pt(px(GAP / 2.))
                // Over the foot, the gap the pull request's footer had above it.
                .pb(px(if footed { FOOT_TOP } else { PAD }))
                .gap(px(GAP))
                .children(zones.body),
        );
    let foot = zones.foot.map(|foot| {
        div()
            .flex_none()
            .w_full()
            .min_w(px(0.))
            .px(px(PAD))
            .pt(px(FOOT_TOP))
            .pb(px(PAD))
            .border_t_1()
            .border_color(palette.border)
            .child(foot)
    });
    v_flex()
        .id("session-peek-card")
        .relative()
        .w(px(width).min((viewport.width - px(16.)).max(px(0.))))
        .max_h(px(560.).min((viewport.height - px(16.)).max(px(0.))))
        // The body scrolls inside; the card clips it between the head and the foot.
        .overflow_hidden()
        // It floats over the open session: the wheel scrolls the card's body, never the session under it.
        .occlude()
        .whitespace_normal()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(palette.muted)
        .rounded(px(12.))
        // One glass under the three zones: the head and the foot need no fill of their own.
        .floating_ground(12., palette.menu, false, &palette)
        .shadow(palette.pop_shadow(palette.border))
        .debug_selector(|| "session-peek-card".into())
        .child(head)
        .child(body)
        .children(foot)
}

/// The rule under the head, while the body is scrolled from its top. It takes no room, so a card that does not scroll
/// looks as it did. It fades over `motion::HOVER`; with reduced motion it switches at once.
fn head_rule(scroll: &ScrollHandle, reduce_motion: bool, palette: Palette) -> Option<AnyElement> {
    let scrolled = scroll.offset().y < px(0.);
    let rule = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .border_b_1()
        .border_color(palette.border)
        .debug_selector(|| "session-peek-head-rule".into());
    if reduce_motion {
        return scrolled.then(|| rule.into_any_element());
    }
    // A tween starts at its target, so a card that opens at its top shows no rule fading out.
    Some(
        rule.with_tween(
            "session-peek-head-rule",
            if scrolled { 1. } else { 0. },
            Tween::new(motion::HOVER, motion::ease_out),
            |rule, opacity| rule.opacity(opacity),
        )
        .into_any_element(),
    )
}
