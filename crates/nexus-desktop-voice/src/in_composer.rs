//! What each place's composer calls to hold a call: the controls at its end ([`controls`]), the state word over its box
//! ([`overlay`]), the hint under it ([`hint`]), the notice above it ([`notice`]), its keys ([`key`]), and the "Spoken"
//! label under the person's spoken messages ([`spoken_label`]). A composer passes its call, or None outside one.
//!
//! Two facts outlive a call's entity, so they live here, on the UI thread: a change made from the keyboard (the
//! controls switch at once), and minutes used up (the notice stays after the call ended). Which messages were spoken is
//! `nexus_desktop_ui::spoken`, so every thread can ask.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::motion::TweenExt as _;
use nexus_desktop_ui::palette::Palette;
pub use nexus_desktop_ui::spoken::{note_spoken, spoken_label, was_spoken};

use super::composer::Notice;
use super::composer_view::{self as view, CONTROL, HINT_LINE, SLOT, Scaled};
use super::live::VoiceCall;

/// How long after a key a change still counts as made from the keyboard.
const KEYED_FOR: Duration = Duration::from_millis(400);
/// Where macOS lets the person allow the microphone.
const MIC_SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";

thread_local! {
    static KEYED: Cell<Option<Instant>> = const { Cell::new(None) };
    static USED_UP: Cell<bool> = const { Cell::new(false) };
}

/// The call started or ended from the keyboard (⇧⌘V, Esc): the controls switch without motion.
pub fn mark_keyed() {
    KEYED.with(|keyed| keyed.set(Some(Instant::now())));
}

/// Whether the last change came from the keyboard.
pub fn keyed() -> bool {
    KEYED.with(|keyed| keyed.get().is_some_and(|at| at.elapsed() < KEYED_FOR))
}

/// The call ended because the voice minutes ran out, or a new call starts (`false`).
pub fn set_used_up(used_up: bool) {
    USED_UP.with(|flag| flag.set(used_up));
}

/// The call while it is live: None once it ended.
fn live<'a>(call: Option<&'a Entity<VoiceCall>>, cx: &App) -> Option<&'a Entity<VoiceCall>> {
    call.filter(|call| !call.read(cx).ended())
}

/// The composer's call controls, before its send button: the dictation `mic` ⇄ mute, then Voice ⇄ End call. Each pair
/// shares one fixed place and cross-fades, so nothing beside them moves. `start` starts a call.
pub fn controls(
    prefix: &'static str,
    call: Option<&Entity<VoiceCall>>,
    mic: Option<AnyElement>,
    start: impl Fn(&mut Window, &mut App) + 'static,
    palette: Palette,
    cx: &App,
) -> Div {
    let call = live(call, cx).cloned();
    let in_call = call.is_some();
    let keyed = keyed();
    let id = |part: &str| SharedString::from(format!("{prefix}-{part}"));
    let (mute_id, end_id, voice_id) = (id("mute"), id("end"), id("voice"));
    let muted = call.as_ref().is_some_and(|call| call.read(cx).muted());
    let dots = call.as_ref().map(|call| call.read(cx).dots());
    let mute: Scaled = {
        let call = call.clone();
        Box::new(move |scale| {
            view::mute_button(mute_id, muted, palette, scale)
                .when_some(call, |button, call| {
                    button.on_click(move |_, _, cx| call.update(cx, |call, cx| call.toggle_mute(cx)))
                })
                .into_any_element()
        })
    };
    let end: Scaled = Box::new(move |scale| {
        view::end_pill(end_id, dots, palette, scale)
            .when_some(call, |pill, call| {
                pill.on_click(move |_, _, cx| call.update(cx, |call, cx| call.end(cx)))
            })
            .into_any_element()
    });
    let voice: Scaled = Box::new(move |scale| {
        view::voice_button(voice_id, palette, scale)
            .when(!in_call, |button| {
                button.on_click(move |_, window, cx| start(window, cx))
            })
            .into_any_element()
    });
    // The place's dictation mic is its own element: it fades, at its own size.
    let mic = mic.unwrap_or_else(|| div().into_any_element());
    let mic: Scaled = Box::new(move |_| mic);
    h_flex()
        .flex_none()
        .gap(px(8.))
        .child(view::slot(id("mic-slot"), CONTROL, in_call, keyed, mic, mute))
        .child(view::slot(id("voice-slot"), SLOT, in_call, keyed, voice, end))
}

/// The call's state word over the box's first line, while the box is empty. The composer clears its own placeholder
/// meanwhile.
pub fn overlay(
    call: Option<&Entity<VoiceCall>>,
    box_empty: bool,
    text_size: f32,
    palette: Palette,
    cx: &App,
) -> Option<AnyElement> {
    let call = live(call, cx).filter(|_| box_empty)?;
    let word = call.read(cx).word();
    Some(
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .child(view::state_word("voice-state", word, keyed(), text_size, palette))
            .into_any_element(),
    )
}

/// The hint under the composer during a call; its line shows only while Nexus speaks. It takes no room: the caller
/// lays it in room already there, so the box never moves.
pub fn hint(prefix: &'static str, call: Option<&Entity<VoiceCall>>, palette: Palette, cx: &App) -> Option<AnyElement> {
    let call = live(call, cx)?;
    let shown = call.read(cx).hint();
    Some(view::hint(SharedString::from(format!("{prefix}-hint")), shown, keyed(), palette).into_any_element())
}

/// What goes under a composer's box that has a `strip` there (where it runs, who runs it): the strip, and during a
/// call the hint laid over it. While Nexus speaks the strip fades out under the hint and takes no clicks; with no
/// strip the hint hangs in the room under the box. Either way the box keeps its height and place.
pub fn under_box(
    prefix: &'static str,
    call: Option<&Entity<VoiceCall>>,
    strip: Option<AnyElement>,
    palette: Palette,
    cx: &App,
) -> Option<AnyElement> {
    let Some(hint) = hint(prefix, call, palette, cx) else {
        return strip;
    };
    let shown = live(call, cx).is_some_and(|call| call.read(cx).hint());
    let Some(strip) = strip else {
        return Some(
            div()
                .relative()
                .w_full()
                .child(div().absolute().top_0().left_0().right_0().child(hint))
                .into_any_element(),
        );
    };
    let strip = div().w_full().child(strip).with_tween(
        SharedString::from(format!("{prefix}-strip")),
        if shown { 0. } else { 1. },
        view::fade_tween(!shown, keyed()),
        |strip, value| strip.opacity(value),
    );
    Some(
        div()
            .relative()
            .w_full()
            .child(strip)
            .when(shown, |row| {
                row.child(
                    div()
                        .id(SharedString::from(format!("{prefix}-strip-hidden")))
                        .absolute()
                        .inset_0()
                        .occlude(),
                )
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .min_h(px(HINT_LINE))
                    .child(hint),
            )
            .into_any_element(),
    )
}

/// The notice above the composer of view `V`, with its offer wired: Switch to text, Open System Settings, Try again,
/// or Dismiss once the minutes ran out.
pub fn notice<V: 'static>(
    key: &'static str,
    call: Option<&Entity<VoiceCall>>,
    palette: Palette,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let call = live(call, cx).cloned();
    let used_up = USED_UP.with(Cell::get);
    let shown = call
        .as_ref()
        .and_then(|call| call.read(cx).notice())
        .or(used_up.then_some(Notice::UsedUp));
    let dismiss = cx.listener(|_, _, _, cx| {
        set_used_up(false);
        cx.notify();
    });
    view::notice(
        key,
        shown,
        move |notice| {
            let button = |id, label| view::notice_button(id, label, palette);
            let element = match (notice, call) {
                (Notice::PoorConnection, Some(call)) => button("voice-switch-to-text", "Switch to text")
                    .on_click(move |_, _, cx| call.update(cx, |call, cx| call.switch_to_text(cx))),
                (Notice::MicDenied, _) => {
                    button("voice-open-settings", "Open System Settings").on_click(|_, _, cx| cx.open_url(MIC_SETTINGS))
                }
                (Notice::Problem(_), Some(call)) => button("voice-try-again", "Try again")
                    .on_click(move |_, _, cx| call.update(cx, |call, cx| call.retry(cx))),
                (Notice::UsedUp, _) => button("voice-dismiss", "Dismiss").on_click(dismiss),
                _ => return None,
            };
            Some(("", element.into_any_element()))
        },
        palette,
        cx,
    )
}

/// A key in the composer during a call: Esc ends it; Space, with nothing typed, talks over Nexus. True when the call
/// took the key, so the composer stops it.
pub fn key(call: Option<&Entity<VoiceCall>>, keystroke: &Keystroke, box_empty: bool, cx: &mut App) -> bool {
    let Some(call) = live(call, cx).cloned() else {
        return false;
    };
    call.update(cx, |call, cx| call.key(keystroke, box_empty, cx))
}

/// Typed words sent with Enter during a call go into it: true when the call took them.
pub fn type_words(call: Option<&Entity<VoiceCall>>, words: &str, cx: &mut App) -> bool {
    let Some(call) = live(call, cx).cloned() else {
        return false;
    };
    if words.trim().is_empty() {
        return false;
    }
    call.update(cx, |call, cx| call.type_words(words, cx));
    true
}
