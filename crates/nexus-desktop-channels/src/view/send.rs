//! Use the same resolved text, permissions and destination as posting.
use super::*;
use crate::ui::{buttons::focusable_filled, tooltip::Tip as _};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Intent {
    Post,
    Reply,
    Save,
    MessageOnly,
    Start,
    Continue,
}

impl Intent {
    pub(super) fn shared(self) -> bool {
        matches!(self, Self::Start | Self::Continue)
    }

    fn name(self, pane: Pane, sample: bool) -> &'static str {
        match self {
            Self::Save => "Save",
            Self::Start if sample => "Send and try",
            Self::Start => "Send and start",
            Self::Continue => "Send and continue",
            Self::Reply => "Reply",
            Self::MessageOnly if pane == Pane::Thread => "Reply",
            _ => "Send",
        }
    }
}

impl Channels {
    pub(super) fn intent(&self, pane: Pane, cx: &App) -> Intent {
        let field = self.pane(pane);
        if field.editor.edit.is_some() {
            return Intent::Save;
        }
        if !sessions::tagged(&mentions::message_text(field.input.read(cx))) {
            return if pane == Pane::Thread {
                Intent::Reply
            } else {
                Intent::Post
            };
        }
        if !self.can_request_turn(pane) {
            return Intent::MessageOnly;
        }
        if pane == Pane::Thread
            && self
                .destination
                .root
                .as_ref()
                .is_some_and(|id| self.sessions.links.contains_key(id))
        {
            Intent::Continue
        } else {
            Intent::Start
        }
    }

    pub(super) fn session_notice(&self, pane: Pane, intent: Intent, p: Palette) -> Option<Div> {
        let mut heading = None;
        let note = match intent {
            Intent::MessageOnly if self.session_channel() => {
                "Message only. Only the session starter can ask Nexus here.".to_owned()
            }
            Intent::MessageOnly => "Message only. This won’t start a session.".to_owned(),
            Intent::Start | Intent::Continue => {
                let action = match (intent, self.sessions.target.sample) {
                    (Intent::Start, true) => "Starts a local sample",
                    (_, true) => "Continues a local sample",
                    (Intent::Start, false) => "Starts a cloud session",
                    _ => "Continues the cloud session",
                };
                heading = Some(action);
                let credits = if self.sessions.target.sample {
                    ""
                } else {
                    " Uses workspace credits."
                };
                format!("Visible in #{}.{credits}", self.channel_title())
            }
            _ if pane == Pane::Thread
                && self
                    .destination
                    .root
                    .as_ref()
                    .and_then(|id| self.sessions.links.get(id))
                    .is_some_and(|link| link.id.is_some()) =>
            {
                "Mention @Nexus to continue the session. Other replies stay in the thread.".into()
            }
            _ => return None,
        };
        Some(
            h_flex()
                .flex_none()
                .items_start()
                .gap(px(8.))
                .mx(px(12.))
                .mb(px(8.))
                .debug_selector(|| "board-session-note".into())
                .when(intent.shared(), |s| {
                    s.child(crate::motion::breathing_mark("shared-session", 14., p.strong).breathing(false))
                })
                .child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(p.text_2())
                        .when_some(heading, |row, heading| row.child(title(heading, p).text_size(px(13.))))
                        .child(div().w_full().child(note)),
                ),
        )
    }

    pub(super) fn send_button(
        &self,
        pane: Pane,
        intent: Intent,
        show_label: bool,
        p: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let field = self.pane(pane);
        let reason = self.post_blocked(pane, intent.shared());
        let enabled = reason.is_none() && self.destination.path.is_some() && field.has_draft(cx);
        let name = intent.name(pane, self.sessions.target.sample);
        let icon = if intent == Intent::Save {
            Lucide::Check
        } else {
            Lucide::ArrowUp
        };
        focusable_filled(h_flex().id("send"), p)
            .aria_label(name)
            .debug_selector(move || {
                if pane == Pane::Thread {
                    "board-send-reply".into()
                } else {
                    "board-send".into()
                }
            })
            .h(px(30.))
            .flex_none()
            .justify_center()
            .rounded(px(tokens::radius::CONTROL))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(enabled, |b| {
                b.bg(p.primary)
                    .text_color(p.primary_foreground)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.86))
                    .on_click(cx.listener(move |this, _, w, cx| this.send(pane, w, cx)))
            })
            .when(!enabled, |b| {
                b.bg(p.control_fill(false))
                    .text_color(p.secondary)
                    .cursor_default()
                    .tip_disabled(reason.unwrap_or("Write a message or attach a file first."))
            })
            .when(show_label, |b| b.px(px(12.)).child(name))
            .when(!show_label, |b| {
                b.w(px(30.))
                    .child(glyph(icon, if enabled { p.primary_foreground } else { p.icon }).size(px(16.)))
            })
    }
}
