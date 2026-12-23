//! The pieces of the Assistant's thread (brand v5 A1, A13, A22): the header, the bubbles on both sides, the time lines,
//! the lines under a reply, and the frame its cards share. The page places them.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use nexus_assistant::agent::{self as rules, Message};
use nexus_assistant::agent_cards as cards;
use nexus_desktop_settings::kit as ui;
pub use nexus_desktop_ui::motion::avatar;
use nexus_desktop_ui::palette::Palette;
pub use nexus_desktop_ui::palette::quiet_ink;

/// Nexus's avatar beside its bubbles, and in the expanded header (brand v5 A13·A).
pub const AVATAR: f32 = 28.;
pub const HEADER_AVATAR: f32 = 60.;
/// The condensed header's mark: under 24 px, the one-ink small cut (A13).
const BAR_AVATAR: f32 = 18.;
/// The space between the thread's rows (A22's desktop thread).
pub const ROW_GAP: f32 = 14.;

/// What the thread says while the agent service does not answer (A1·C·i).
pub const OFFLINE: &str = "You’re offline. Messages send when you’re back.";

/// Open a link of a reply in the browser: http and https only.
pub fn open_link(href: &str, cx: &mut App) {
    if let Some(url) = rules::safe_url(href) {
        nexus_desktop_ui::external_link::open(&url, cx);
    }
}

/// Whether a message of Nexus's reply is a bubble: a card only when it carries an action (A1·D).
pub fn is_bubble(message: &Message) -> bool {
    match message {
        Message::Answer { .. } | Message::Notice { .. } | Message::Memories { .. } | Message::Forgotten { .. } => true,
        Message::Insight { url, .. } => rules::safe_url(url).is_none(),
        _ => false,
    }
}

/// What a press on the header does.
pub type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The header at the top of the thread (A13·e, A22): the mark at 60 px, the Assistant's name at 17 px with a 12 px
/// chevron, and "Your assistant in <scope>" quietly under it (ASSISTANT.md §2). `press` opens its
/// contact card. Without one there is no chevron.
pub fn header(
    name: SharedString,
    scope: SharedString,
    thinking: bool,
    palette: Palette,
    press: Option<Press>,
) -> impl IntoElement {
    let opens = press.is_some();
    v_flex().w_full().items_center().child(
        v_flex()
            .id("agent-header")
            .items_center()
            .gap(px(10.))
            .pt(px(18.))
            .pb(px(8.))
            .when_some(press, |header, press| header.cursor_pointer().on_click(press))
            .child(avatar("agent-header-mark", HEADER_AVATAR, thinking, palette))
            .child(
                v_flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .child(div().text_size(px(17.)).text_color(palette.foreground).child(name))
                            .children(opens.then(|| {
                                Icon::new(Lucide::ChevronRight)
                                    .size(px(12.))
                                    .text_color(quiet_ink(palette))
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(quiet_ink(palette))
                            .child(cards::header_line(&scope)),
                    ),
            ),
    )
}

/// The header condensed into one 44 px line at the top, while the thread is scrolled (A13·e). `on_click` opens the card too.
pub fn condensed_header(
    name: SharedString,
    scope: SharedString,
    thinking: bool,
    palette: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    h_flex()
        .id("agent-condensed-header-bar")
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(44.))
        .px(px(20.))
        .gap(px(8.))
        .bg(nexus_desktop_ui::frost::cover(&palette))
        .border_b_1()
        .border_color(palette.border)
        .text_size(px(13.))
        .cursor_pointer()
        .on_click(on_click)
        .child(avatar("agent-bar-mark", BAR_AVATAR, thinking, palette))
        .child(div().text_color(palette.foreground).child(name))
        .child(div().text_color(palette.muted).child(format!("· {scope}")))
}

/// What Nexus says (A1·A): its 28 px avatar at the column's foot, 10 px from the column. `ix` is the reply's place in
/// the thread, which keeps its avatar's turn.
pub fn from_nexus(ix: usize, thinking: bool, column: impl IntoElement, palette: Palette) -> Div {
    h_flex()
        .w_full()
        .items_end()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .w(px(AVATAR))
                .child(avatar(("agent-avatar", ix), AVATAR, thinking, palette)),
        )
        .child(column)
}

/// The person's bubble (A1·D): raised with a hairline, radius 18 with its tail at the bottom right, at most 420 px.
pub fn person_bubble(text: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .max_w(px(420.))
        .px(px(14.))
        .py(px(8.))
        .rounded_tl(px(18.))
        .rounded_tr(px(18.))
        .rounded_bl(px(18.))
        .rounded_br(px(6.))
        .bg(palette.raised)
        .border_1()
        .border_color(palette.border)
        .text_size(px(14.5))
        .line_height(relative(1.45))
        .text_color(palette.foreground)
        .child(text.into())
}

/// Nexus's bubble (A1·D): the select tone, radius 18, with its 6 px tail at the bottom left when nothing follows it in
/// the reply, 14.5/1.45 text, at most 440 px.
pub fn bubble(palette: Palette, tail: bool) -> Div {
    div()
        .max_w(px(440.))
        .px(px(14.))
        .py(px(8.))
        .rounded_tl(px(18.))
        .rounded_tr(px(18.))
        .rounded_br(px(18.))
        .rounded_bl(px(if tail { 6. } else { 18. }))
        .bg(palette.selected)
        .text_size(px(14.5))
        .line_height(relative(1.45))
        .text_color(palette.foreground)
}

/// The time under a reply (A1·A): mono 11 px, quiet, 4 px in. A reply read back without a time shows its model, when
/// the answer has one, in its place. Never an amount (ASSISTANT.md §3).
pub fn reply_time(
    ix: usize,
    at: Option<chrono::DateTime<chrono::Local>>,
    footer: String,
    palette: Palette,
) -> Option<AnyElement> {
    let line = |text: String| {
        div()
            .id(("agent-reply-time", ix))
            .pl(px(4.))
            .font_family(ui::MONO)
            .text_size(px(11.))
            .text_color(quiet_ink(palette))
            .child(text)
    };
    match at {
        Some(at) => Some(line(at.format("%H:%M").to_string()).into_any_element()),
        None if !footer.is_empty() => Some(line(footer).into_any_element()),
        None => None,
    }
}

/// A centered time line (A1·C·j): "Today 07:58", 11.5 px, quiet.
pub fn time_line(label: String, palette: Palette) -> impl IntoElement {
    div()
        .w_full()
        .py(px(2.))
        .text_center()
        .text_size(px(11.5))
        .text_color(quiet_ink(palette))
        .child(label)
}

/// The line while the agent service does not answer (A1·C·i): the still mark and the words, centred and quiet.
pub fn offline_line(palette: Palette) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_center()
        .gap(px(8.))
        .text_size(px(12.))
        .text_color(quiet_ink(palette))
        .child(avatar("agent-offline-mark", 18., false, palette))
        .child(OFFLINE)
}

/// A note of the agent's that carries an action: raised, a hairline, never coloured (A1·D).
pub fn card(palette: Palette) -> Div {
    v_flex()
        .w_full()
        .max_w(px(440.))
        .gap(px(6.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(12.))
        .bg(palette.raised)
        .border_1()
        .border_color(palette.border)
}

pub fn card_title(text: &'static str, palette: Palette) -> Div {
    div()
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.muted)
        .child(text)
}

pub fn body(text: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .text_size(px(14.))
        .line_height(px(22.))
        .text_color(palette.foreground)
        .child(text.into())
}

/// The line under an answer.
pub fn meta(text: String, palette: Palette) -> Div {
    div().text_size(px(12.)).text_color(palette.faint).child(text)
}

/// A failure, as `.notice.error`.
pub fn notice_error(text: String, palette: Palette) -> Div {
    div()
        .w_full()
        .px(px(14.))
        .py(px(10.))
        .rounded(px(10.))
        .border_1()
        .border_color(palette.destructive.opacity(0.4))
        .text_size(px(13.))
        .text_color(palette.destructive)
        .child(text)
}

/// A link of a reply, opened in the browser.
pub fn link(id: impl Into<ElementId>, text: impl Into<SharedString>, url: String, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .text_size(px(13.))
        .text_color(palette.muted)
        .underline()
        .cursor_pointer()
        .hover(|style| style.text_color(palette.strong))
        .on_click(move |_, _, cx| open_link(&url, cx))
        .child(text.into())
}

/// The composer's 28px round button.
pub fn round_button(id: &'static str, _palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
}

/// The composer's box (A22), at most `width` wide.
pub fn composer_box(width: f32, palette: Palette) -> Div {
    v_flex()
        .relative()
        .w_full()
        .max_w(px(width))
        .gap(px(10.))
        .pt(px(12.))
        .pr(px(12.))
        .pb(px(10.))
        .pl(px(16.))
        .rounded(px(16.))
        .bg(palette.raised)
        .border_1()
        .border_color(palette.border)
}

/// Send: the round button in the ink, full once there is text (`enabled`).
pub fn send_button(enabled: bool, palette: Palette) -> Stateful<Div> {
    round_button("agent-send", palette)
        .bg(palette.primary)
        .when(!enabled, |button| button.opacity(0.4))
        .when(enabled, |button| {
            button.cursor_pointer().hover(|style| style.opacity(0.88))
        })
        .aria_label("Send")
        .child(
            Icon::new(Lucide::ArrowUp)
                .size(px(16.))
                .text_color(palette.primary_foreground),
        )
}

/// Stop, in Send's place while Nexus answers.
pub fn stop_button(palette: Palette) -> Stateful<Div> {
    round_button("agent-stop", palette)
        .border_1()
        .border_color(palette.border)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .child(
            div()
                .size(px(8.))
                .rounded(px(2.))
                .border(px(1.5))
                .border_color(palette.muted),
        )
}
