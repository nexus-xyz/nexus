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
use nexus_desktop_ui::palette::Palette;
pub use nexus_desktop_ui::spoken::{note_spoken, spoken_label, was_spoken};

use super::composer::Notice;
use super::composer_view::{self as view, CONTROL, SLOT};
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
    let call = live(call, cx);
    let in_call = call.is_some();
    let keyed = keyed();
    let id = |part: &str| SharedString::from(format!("{prefix}-{part}"));
    let mute = match call {
        Some(call) => {
            let call = call.clone();
            view::mute_button(id("mute"), call.read(cx).muted(), palette)
                .on_click(move |_, _, cx| call.update(cx, |call, cx| call.toggle_mute(cx)))
                .into_any_element()
        }
        None => view::mute_button(id("mute"), false, palette).into_any_element(),
    };
    let end = match call {
        Some(call) => {
            let dots = call.read(cx).dots();
            let call = call.clone();
            view::end_pill(id("end"), Some(dots), palette)
                .on_click(move |_, _, cx| call.update(cx, |call, cx| call.end(cx)))
                .into_any_element()
        }
        None => view::end_pill(id("end"), None, palette).into_any_element(),
    };
    let voice = view::voice_button(id("voice"), palette)
        .when(!in_call, |button| {
            button.on_click(move |_, window, cx| start(window, cx))
        })
        .into_any_element();
    let mic = mic.unwrap_or_else(|| div().into_any_element());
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

/// The hint's row under the composer for the whole call; its line shows only while Nexus speaks, so the row never
/// moves the box mid-call.
pub fn hint(prefix: &'static str, call: Option<&Entity<VoiceCall>>, palette: Palette, cx: &App) -> Option<AnyElement> {
    let call = live(call, cx)?;
    let shown = call.read(cx).hint();
    Some(view::hint(SharedString::from(format!("{prefix}-hint")), shown, palette).into_any_element())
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
