//! The composer's voice parts, as each place's composer draws them (`composer.rs` holds the rules):
//!
//! - [`voice_button`]: "Voice" with its waveform, which starts a call. It shares one fixed [`slot`] with the End call
//!   pill ([`end_pill`]), and the dictation mic shares one with the mute toggle ([`mute_button`]): they cross-fade, so
//!   nothing in the composer moves.
//! - [`state_word`]: the call's state in place of the placeholder, cross-fading over [`WORD`]; the old word rises 4 px
//!   as it goes, the new one rises from 4 px.
//! - [`hint`] under the box while Nexus speaks, and [`notice`] above it.
//!
//! Timings follow the call's motion board: a control enters over 200 ms on `cubic-bezier(0.32, 0.72, 0, 1)`, with
//! opacity 0 → 1 and scale [`FROM_SCALE`] → 1, and leaves over 150 ms back to both; notices 220 ms in and 160 ms out.
//! GPUI scales no box, so a control draws its own sizes at the scale ([`Scaled`]). Each value eases from where it is,
//! so a call that ends while its controls still enter turns them around in place. A change made from the keyboard
//! switches at once, and Reduce motion stills it all (`Tween` and GPUI's animations end at once under it).

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::motion::{Tween, TweenExt as _, cubic_bezier};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip::Tip as _;

use super::composer::{HINT, Notice, ShownWord, Word};
use super::dots::CallDots;

/// A control entering, and leaving.
pub const ENTER: Duration = Duration::from_millis(200);
pub const EXIT: Duration = Duration::from_millis(150);
/// The state word's cross-fade.
pub const WORD: Duration = Duration::from_millis(150);
/// The scale a control enters from and leaves to.
pub const FROM_SCALE: f32 = 0.96;
/// The mute icon's cross-fade.
pub const ICON: Duration = Duration::from_millis(150);
/// A notice arriving, and leaving.
pub const NOTICE_IN: Duration = Duration::from_millis(220);
pub const NOTICE_OUT: Duration = Duration::from_millis(160);
/// How far the state word travels, and a notice in and out.
const WORD_TRAVEL: f32 = 4.;
const NOTICE_RISE: f32 = 8.;
const NOTICE_FALL: f32 = 4.;

/// The Voice ⇄ End call slot's width: the wider of the two, so neither moves the controls beside it.
pub const SLOT: f32 = 104.;
/// The voice controls' height.
pub const CONTROL: f32 = nexus_desktop_ui::composer_parts::TOOL_SIZE + 4.;

/// `cubic-bezier(0.32, 0.72, 0, 1)`: what enters.
pub fn enter_curve(t: f32) -> f32 {
    cubic_bezier(0.32, 0.72, 0., 1., t)
}

/// `cubic-bezier(0.4, 0, 1, 1)`: a quiet exit.
pub fn exit_curve(t: f32) -> f32 {
    cubic_bezier(0.4, 0., 1., 1., t)
}

/// How something fades toward `shown`: in over [`ENTER`], out over [`EXIT`], at once from the keyboard.
pub fn fade_tween(shown: bool, keyed: bool) -> Tween {
    match (keyed, shown) {
        (true, _) => Tween::new(Duration::ZERO, enter_curve),
        (false, true) => Tween::new(ENTER, enter_curve),
        (false, false) => Tween::new(EXIT, exit_curve),
    }
}

/// A control drawn at a scale: 1 at rest, down to [`FROM_SCALE`] while it enters or leaves.
pub type Scaled = Box<dyn FnOnce(f32) -> AnyElement>;

/// The scale of a control at fade `value` (0 hidden, 1 shown).
pub fn scale_at(value: f32) -> f32 {
    FROM_SCALE + (1. - FROM_SCALE) * value
}

/// Two controls in one place of fixed `width`: `idle` outside a call, `live` in one, cross-fading and scaling. The one
/// shown is drawn last, so it takes the clicks; the hidden one is given none by its caller.
pub fn slot(id: impl Into<SharedString>, width: f32, in_call: bool, keyed: bool, idle: Scaled, live: Scaled) -> Div {
    let id: SharedString = id.into();
    let layer = |name: &str, child: Scaled, shown: bool| {
        h_flex()
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .justify_end()
            .with_tween(
                SharedString::from(format!("{id}-{name}")),
                if shown { 1. } else { 0. },
                fade_tween(shown, keyed),
                |layer, value| layer.opacity(value).child(child(scale_at(value))),
            )
            .into_any_element()
    };
    let (under, over) = if in_call {
        (layer("idle", idle, false), layer("live", live, true))
    } else {
        (layer("live", live, false), layer("idle", idle, true))
    };
    div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(CONTROL))
        .child(under)
        .child(over)
}

/// "Voice": starts a call. Quiet until hovered, as the composer's other tools. Drawn at `scale` ([`Scaled`]).
pub fn voice_button(id: SharedString, palette: Palette, scale: f32) -> Stateful<Div> {
    let at = |value: f32| px(value * scale);
    h_flex()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex_none()
        .h(at(CONTROL))
        // The icon's side 2px tighter, so the pill reads centred.
        .pl(at(10.))
        .pr(at(12.))
        .gap(at(6.))
        .rounded_full()
        .bg(palette.selected)
        .text_size(at(13.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .tip_icon_keys("Start a voice call", "cmd-shift-v")
        .child(
            Icon::new(Lucide::AudioLines)
                .size(at(15.))
                .text_color(palette.foreground),
        )
        .child("Voice")
}

/// "End call", with the call's dots before it. The pill leaving after its call is gone has none. Drawn at `scale`;
/// the dots keep their size, a fraction of a pixel.
pub fn end_pill(id: SharedString, dots: Option<Entity<CallDots>>, palette: Palette, scale: f32) -> Stateful<Div> {
    let at = |value: f32| px(value * scale);
    h_flex()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .flex_none()
        .h(at(CONTROL))
        .px(at(12.))
        .gap(at(8.))
        .rounded_full()
        .bg(palette.selected)
        .border_1()
        .border_color(palette.border)
        .text_size(at(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.foreground)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .tip_icon_keys("End the call", "escape")
        .children(dots)
        .child("End call")
}

/// The mic toggle during a call: the mic and the crossed-out mic cross-fade, the crossed one red, its scale from
/// 0.9. Drawn at `scale`.
pub fn mute_button(id: SharedString, muted: bool, palette: Palette, scale: f32) -> Stateful<Div> {
    let key = id.clone();
    let icon = |name: &'static str, glyph: Lucide, shown: bool, color: Hsla| {
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .with_tween(
                SharedString::from(format!("{key}-{name}")),
                if shown { 1. } else { 0. },
                Tween::new(ICON, nexus_desktop_ui::motion::ease_out),
                move |layer, value| {
                    let icon_scale = 0.9 + 0.1 * value;
                    layer.opacity(value).child(
                        Icon::new(glyph)
                            .size(px(16. * scale))
                            .text_color(color)
                            .transform(Transformation::scale(size(icon_scale, icon_scale))),
                    )
                },
            )
    };
    div()
        .id(id.clone())
        .debug_selector(move || id.to_string())
        .relative()
        .flex_none()
        .size(px(CONTROL * scale))
        .rounded_full()
        .bg(palette.selected)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .tip_icon(if muted { "Unmute" } else { "Mute" })
        .child(icon("on", Lucide::Mic, !muted, palette.foreground))
        .child(icon("off", Lucide::MicOff, muted, palette.status_failed))
}

/// The call's state in place of the placeholder, laid over the text box's first line while the box is empty: the word
/// from [`super::VoiceCall::word`].
pub fn state_word(
    id: impl Into<SharedString>,
    shown: ShownWord,
    keyed: bool,
    text_size: f32,
    palette: Palette,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let color = |word: Word| {
        if word.error {
            palette.status_failed
        } else {
            palette.muted
        }
    };
    let line = |word: Word| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .whitespace_nowrap()
            .text_ellipsis()
            .overflow_hidden()
            .text_size(px(text_size))
            .text_color(color(word))
            .child(word.text)
    };
    let moving = !keyed && shown.changed.elapsed() < WORD;
    div()
        .id(id.clone())
        .debug_selector(|| "voice-state-word".into())
        .relative()
        .w_full()
        .h(px(text_size * 1.45))
        .overflow_hidden()
        .when(moving, |stack| {
            stack.children(shown.previous.map(|previous| {
                line(previous).with_animation(
                    ElementId::NamedInteger(format!("{id}-out").into(), shown.epoch),
                    Animation::new(WORD).with_easing(exit_curve),
                    |line, t| line.opacity(1. - t).top(px(-WORD_TRAVEL * t)),
                )
            }))
        })
        .map(|stack| {
            if moving {
                stack.child(line(shown.word).with_animation(
                    ElementId::NamedInteger(format!("{id}-in").into(), shown.epoch),
                    Animation::new(WORD).with_easing(enter_curve),
                    |line, t| line.opacity(t).top(px(WORD_TRAVEL * (1. - t))),
                ))
            } else {
                stack.child(line(shown.word))
            }
        })
}

/// How tall the hint's line is.
pub const HINT_LINE: f32 = 18.;

/// The quiet line under the box while Nexus speaks. It fades in and out with the speech, at once from the keyboard
/// (Space).
pub fn hint(id: impl Into<SharedString>, shown: bool, keyed: bool, palette: Palette) -> impl IntoElement {
    div()
        .w_full()
        .h(px(HINT_LINE))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.))
        .text_color(palette.faint)
        .child(HINT)
        .with_tween(
            id.into(),
            if shown { 1. } else { 0. },
            fade_tween(shown, keyed),
            |line, value| line.opacity(value),
        )
}

/// A notice above the composer: its lead words, the line after them, and its offer, if any.
fn notice_row(notice: &Notice, action: Option<(&'static str, AnyElement)>, palette: Palette) -> Div {
    let (lead, line) = notice.text();
    h_flex()
        .w_full()
        .gap(px(12.))
        .px(px(16.))
        .py(px(10.))
        .rounded(px(nexus_desktop_ui::tokens::radius::CARD))
        .bg(palette.raised)
        .border_1()
        .border_color(palette.border)
        .text_size(px(13.))
        .text_color(palette.muted)
        .child(
            Icon::new(Lucide::CircleAlert)
                .size(px(15.))
                .text_color(palette.status_failed),
        )
        .when(!lead.is_empty(), |row| {
            row.child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.foreground)
                    .child(lead.to_string()),
            )
        })
        .child(div().flex_1().min_w(px(0.)).child(line.to_string()))
        .children(action.map(|(_, button)| button))
}

/// A notice's offer: a small bordered button.
pub fn notice_button(id: &'static str, label: &'static str, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex_none()
        .h(px(26.))
        .px(px(12.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .border_1()
        .border_color(palette.border)
        .bg(palette.selected)
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .child(label)
}

/// The notice above the composer of view `V`, kept on screen while it leaves. `key` names it in the view; `action`
/// is the offer the caller wires for this notice.
pub fn notice<V: 'static>(
    key: &'static str,
    notice: Option<Notice>,
    action: impl FnOnce(&Notice) -> Option<(&'static str, AnyElement)>,
    palette: Palette,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let (phase, notice) = nexus_desktop_ui::motion::presence_of_for(key, notice, NOTICE_OUT, cx)?;
    let open = phase.open();
    let action = if open { action(&notice) } else { None };
    // One value from where the notice is now, so a notice that comes back while it leaves turns around in place.
    let tween = if open {
        Tween::new(NOTICE_IN, enter_curve)
    } else {
        Tween::new(NOTICE_OUT, exit_curve)
    };
    let travel = if open { NOTICE_RISE } else { NOTICE_FALL };
    let element = div()
        .relative()
        .child(notice_row(&notice, action, palette))
        .when(!open, |row| {
            row.child(div().id("voice-notice-leaving").absolute().inset_0().occlude())
        })
        .with_tween(
            SharedString::from(key),
            if open { 1. } else { 0. },
            tween.from(0.),
            move |row, value| row.opacity(value).top(px(travel * (1. - value))),
        );
    Some(div().w_full().pb(px(8.)).child(element).into_any_element())
}

/// Something shown while `phase` says so: it fades in over [`ENTER`] and out over [`EXIT`], and takes no clicks while
/// it leaves. The top-bar pill of a call away from its session.
pub fn fade_presence(key: SharedString, phase: nexus_desktop_ui::motion::Phase, child: AnyElement) -> AnyElement {
    let open = phase.open();
    let tween = if open {
        Tween::new(ENTER, enter_curve)
    } else {
        Tween::new(EXIT, exit_curve)
    };
    div()
        .relative()
        .child(child)
        .when(!open, |frame| {
            frame.child(div().id("voice-leaving").absolute().inset_0().occlude())
        })
        .with_tween(key, if open { 1. } else { 0. }, tween.from(0.), |frame, value| {
            frame.opacity(value)
        })
        .into_any_element()
}

/// How long a spoken word takes to fade in, in the thread.
pub const WORD_FADE: Duration = Duration::from_millis(120);

/// Nexus's answer as its voice says it: each word fades in over [`WORD_FADE`] from when the voice began it, in
/// place. Whether a word still fades, so the caller asks for the next frame.
pub fn revealed(reveal: &super::live::Reveal, color: Hsla, reduce: bool) -> (StyledText, bool) {
    let text = reveal.text.clone();
    let mut fading = false;
    let mut highlights = Vec::new();
    let mut words = reveal.began.iter();
    let mut start = None;
    let mut push = |range: std::ops::Range<usize>, began: Option<&std::time::Instant>| {
        let Some(began) = began.filter(|_| !reduce) else { return };
        let t = began.elapsed().as_secs_f32() / WORD_FADE.as_secs_f32();
        if t < 1. {
            fading = true;
            let style = HighlightStyle {
                color: Some(color.opacity(t.max(0.))),
                ..HighlightStyle::default()
            };
            highlights.push((range, style));
        }
    };
    for (at, ch) in text.char_indices() {
        match (ch.is_whitespace(), start) {
            (false, None) => start = Some(at),
            (true, Some(from)) => {
                push(from..at, words.next());
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        push(from..text.len(), words.next());
    }
    (StyledText::new(text).with_highlights(highlights), fading)
}
