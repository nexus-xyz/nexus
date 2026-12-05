//! The editor in a sent message's place, shared by a session (`code_view.rs`) and a side chat
//! (`side_chat/edit_view.rs`): the composer's own field where the message was, its keys, and the line under it that says
//! what Send replaces. While it is open, the turns that Send replaces dim under that line.
use super::composer;
use crate::code::Block;
use crate::palette::Palette;
use crate::tokens;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Div, Entity, SharedString, div, px, relative};

/// How far the turns after an edited message fade while the editor is open: still readable, plainly set aside.
pub(super) const REPLACED_OPACITY: f32 = 0.4;

/// How far the composer fades while a message is edited.
const QUIET_OPACITY: f32 = 0.55;

/// What Send replaces: the answers after message `seq` that are still in the conversation. A turn an earlier rewind
/// or revert took back is already set aside, so it does not count.
pub(super) fn replies_after(blocks: &[Block], seq: i64) -> usize {
    blocks
        .iter()
        .filter(|block| matches!(block.inner(), Block::Turn { seq: at, reverted: false, .. } if *at > seq))
        .count()
}

/// The line between the editor and the turns it replaces.
pub(super) fn replaced_label(replies: usize) -> String {
    let what = match replies {
        0 => "Send replaces everything below".to_string(),
        1 => "Send replaces the reply below".to_string(),
        n => format!("Send replaces the {n} replies below"),
    };
    format!("{what} · files, commands and pushes stay as they are")
}

/// The primary button's words: what pressing it does now.
pub(super) fn send_label(busy: bool, failed: bool) -> &'static str {
    match (busy, failed) {
        (true, _) => "Sending…",
        (false, true) => "Try again",
        (false, false) => "Send",
    }
}

/// A key's name, set in a small cap beside the button it presses.
fn key_hint(key: &'static str, palette: Palette) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(palette.border)
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(palette.faint)
        .child(key)
}

/// The editor: the message's text in the composer's field (its fill, ring and corners), a quiet `note` (what stays with
/// the message), the error a send met, and the row of Esc, `cancel` and `send`. The caller wires the buttons and Esc,
/// since each view owns its own edit.
pub(super) fn render(
    input: &Entity<TextareaState>,
    note: Option<SharedString>,
    error: Option<SharedString>,
    cancel: impl IntoElement,
    send: impl IntoElement,
    palette: Palette,
) -> Div {
    v_flex()
        .w(relative(0.8))
        .gap(px(8.))
        .p(px(tokens::COMPOSER_PADDING))
        .pl(px(14.))
        .rounded(px(tokens::radius::COMPOSER))
        .bg(composer::composer_fill(palette))
        .border_1()
        .border_color(composer::composer_ring(true, palette))
        .shadow(composer::composer_shadow(palette))
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(22.))
                // The field pads its own text; pulled out by that much, it lines up with the row under it.
                .mx(px(-10.))
                .child(Textarea::new(input).appearance(false)),
        )
        .when_some(note, |card, note| {
            card.child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(18.))
                    .text_color(palette.muted)
                    .child(note),
            )
        })
        .when_some(error, |card, error| {
            card.child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(18.))
                    .text_color(palette.destructive)
                    .child(error),
            )
        })
        .child(
            h_flex()
                .justify_end()
                .items_center()
                .gap(px(8.))
                .child(key_hint("esc", palette))
                .child(cancel)
                .child(send),
        )
}

/// The Send button's key, inside it.
pub(super) fn enter_hint(palette: Palette) -> Div {
    div()
        .text_size(px(11.))
        .text_color(palette.primary_foreground.opacity(0.55))
        .child("↵")
}

/// The composer while a message is edited: faded and out of reach, so the editor is the one place to type. Its draft
/// waits as it was.
pub(super) fn quiet(composer: AnyElement) -> AnyElement {
    div()
        .id("composer-quiet")
        .relative()
        .w_full()
        .child(div().w_full().opacity(QUIET_OPACITY).child(composer))
        .child(div().absolute().inset_0().occlude())
        .tooltip(|window, cx| Tooltip::new("Finish or cancel the edit to write here").build(window, cx))
        .into_any_element()
}

/// The line under the editor: how many replies Send replaces, a hairline on each side.
pub(super) fn replaced_line(replies: usize, palette: Palette) -> Div {
    let rule = || div().flex_1().h(px(tokens::HAIRLINE)).bg(palette.border);
    h_flex()
        .w_full()
        .gap(px(12.))
        .pt(px(6.))
        .items_center()
        .child(rule())
        .child(
            div()
                .flex_none()
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(palette.muted)
                .child(replaced_label(replies)),
        )
        .child(rule())
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_workbench::event::TurnStatus;

    fn user(seq: i64) -> Block {
        Block::User {
            seq,
            at: 0,
            text: "hi".into(),
            from: None,
            rewound: false,
            images: 0,
            image_data: Vec::new(),
        }
    }

    fn turn(seq: i64, reverted: bool) -> Block {
        Block::Turn {
            seq,
            at: 0,
            status: TurnStatus::Completed,
            duration_ms: 0,
            cost_usd: None,
            tokens: 0,
            model: None,
            reverted,
        }
    }

    #[test]
    fn counts_the_answers_after_the_message_still_in_the_conversation() {
        let blocks = vec![
            user(1),
            turn(2, false),
            user(3),
            Block::Text("answer".into()),
            turn(4, false),
            user(5),
            turn(6, true),
            user(7),
            turn(8, false),
        ];
        assert_eq!(replies_after(&blocks, 3), 2);
        assert_eq!(replies_after(&blocks, 1), 3);
        assert_eq!(replies_after(&blocks, 7), 1);
        assert_eq!(replies_after(&blocks, 9), 0);
    }

    #[test]
    fn the_line_says_how_much_send_replaces() {
        assert_eq!(
            replaced_label(0),
            "Send replaces everything below · files, commands and pushes stay as they are"
        );
        assert!(replaced_label(1).starts_with("Send replaces the reply below ·"));
        assert!(replaced_label(4).starts_with("Send replaces the 4 replies below ·"));
    }

    #[test]
    fn the_primary_says_what_it_does_now() {
        assert_eq!(send_label(false, false), "Send");
        assert_eq!(send_label(false, true), "Try again");
        assert_eq!(send_label(true, true), "Sending…");
    }
}
