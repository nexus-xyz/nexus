//! The field a page comment is written in, as Claude's artifacts have it: in the comment card (a new thread or a reply)
//! and at the foot of the comments list (the whole page). For the page's owner, a Send to Nexus check under the field
//! stands for an `@Nexus` chip at its start: unchecking it takes the chip away, and typing `@Nexus` checks it again.
//! The check is remembered for the next comment (`paths::send_comments_to_nexus`). A comment sent with it checked goes
//! to Nexus after it is posted: the card or the list runs Ask Nexus on its thread. Others do not see the check (Gateway
//! lets only the owner ask).
//!
//! Enter sends, Shift-Enter starts a line; the round arrow is faded until there is text.

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::composer::send_circle;
use super::new_project_view::checkbox;
use super::page_comment_rules as rules;
use crate::palette::Palette;

/// What the card or the list hears: send what the field holds.
pub(crate) enum ComposerEvent {
    Send,
}

pub(crate) struct PageCommentComposer {
    field: Entity<TextareaState>,
    /// Its selectors' stem: `page-comments` at the list's foot, `page-comment-card` in the card.
    stem: &'static str,
    /// Whether the page is yours: only then does the check show, and only then may the comment go to Nexus.
    owner: bool,
    /// Send to Nexus.
    ask: bool,
    sending: bool,
    _field: Subscription,
}

impl EventEmitter<ComposerEvent> for PageCommentComposer {}

impl PageCommentComposer {
    pub(crate) fn new(
        stem: &'static str,
        placeholder: &'static str,
        owner: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(placeholder)
                .submit_on_enter(true)
                .auto_grow(1, 6)
        });
        let subscription = cx.subscribe_in(
            &field,
            window,
            |this, field, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift: false, .. } => cx.emit(ComposerEvent::Send),
                InputEvent::Change => {
                    // A typed @Nexus is the chip: it leaves the text and checks Send to Nexus.
                    if this.owner
                        && let Some(rest) = rules::take_mention(field.read(cx).value().as_ref())
                    {
                        field.update(cx, |field, cx| field.set_value(rest, window, cx));
                        this.set_ask(true, cx);
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        Self {
            field,
            stem,
            owner,
            ask: crate::paths::send_comments_to_nexus(),
            sending: false,
            _field: subscription,
        }
    }

    /// The page is yours, or not: the comments said.
    pub(crate) fn set_owner(&mut self, owner: bool, cx: &mut Context<Self>) {
        if self.owner != owner {
            self.owner = owner;
            cx.notify();
        }
    }

    /// The comment is on its way, or back: the arrow waits meanwhile.
    pub(crate) fn set_sending(&mut self, sending: bool, cx: &mut Context<Self>) {
        self.sending = sending;
        cx.notify();
    }

    /// What the field holds.
    pub(crate) fn text(&self, cx: &App) -> String {
        self.field.read(cx).value().to_string()
    }

    /// Whether the comment goes to Nexus once posted: the page is yours and Send to Nexus is checked.
    pub(crate) fn asks(&self) -> bool {
        self.owner && self.ask
    }

    /// Check Send to Nexus or uncheck it, and remember it for the next comment.
    pub(crate) fn set_ask(&mut self, ask: bool, cx: &mut Context<Self>) {
        if self.ask != ask {
            self.ask = ask;
            crate::paths::save_send_comments_to_nexus(ask);
        }
        cx.notify();
    }

    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.set_value("", window, cx));
    }

    pub(crate) fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.focus(window, cx));
    }

    /// Whether its field has the keys.
    #[cfg(test)]
    pub(crate) fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.field.focus_handle(cx).is_focused(window)
    }

    /// Whether Send to Nexus shows checked, and whether the `@Nexus` chip shows.
    #[cfg(test)]
    pub(crate) fn ask_shown(&self) -> Option<bool> {
        self.owner.then_some(self.ask)
    }
}

impl Render for PageCommentComposer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        let stem = self.stem;
        let typed = !self.field.read(cx).value().trim().is_empty();
        let enabled = typed && !self.sending;
        let chip = self.asks().then(|| mention_chip(stem, palette));
        v_flex()
            .flex_none()
            .px(px(12.))
            .pt(px(10.))
            .pb(px(8.))
            .gap(px(6.))
            .rounded(px(crate::tokens::radius::CARD))
            .border_1()
            .border_color(palette.border)
            .child(
                h_flex().items_start().gap(px(4.)).children(chip).child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .debug_selector(move || format!("{stem}-field"))
                        .child(Textarea::new(&self.field).appearance(false)),
                ),
            )
            .child(
                h_flex()
                    .h(px(28.))
                    .gap(px(8.))
                    .when(self.owner, |foot| {
                        let ask = self.ask;
                        foot.child(
                            h_flex()
                                .id(SharedString::from(format!("{stem}-ask")))
                                .debug_selector(move || format!("{stem}-ask"))
                                .gap(px(6.))
                                .cursor_pointer()
                                .text_size(px(12.))
                                .text_color(palette.secondary)
                                .role(gpui_kit::accesskit::Role::CheckBox)
                                .aria_label("Send to Nexus")
                                .child(checkbox(ask, true, palette))
                                .child("Send to Nexus")
                                .on_click(cx.listener(move |this, _, _, cx| this.set_ask(!ask, cx))),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        send_circle(SharedString::from(format!("{stem}-send")), enabled, palette)
                            .debug_selector(move || format!("{stem}-send"))
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new("Send (Enter)").build(window, cx)
                            })
                            .when(enabled, |button| {
                                button.on_click(cx.listener(|_, _, _, cx| cx.emit(ComposerEvent::Send)))
                            }),
                    ),
            )
    }
}

/// The `@Nexus` chip at the field's start, while Send to Nexus is checked.
fn mention_chip(stem: &'static str, palette: Palette) -> Div {
    div()
        .debug_selector(move || format!("{stem}-chip"))
        .flex_none()
        .mt(px(1.))
        .px(px(4.))
        .rounded(px(crate::tokens::radius::INLINE))
        .bg(palette.status_info.opacity(0.14))
        .text_size(px(13.))
        .text_color(palette.status_info)
        .child(rules::MENTION)
}
