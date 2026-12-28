//! What the composer does while Nexus answers: Stop, Queue, and the messages that wait over the box, with Desktop's
//! own pieces (`nexus_desktop_ui::composer_parts`, `dock_pieces`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::{focusable, small_icon_button};
use nexus_desktop_ui::card_buttons::text_button;
use nexus_desktop_ui::composer_parts::{composer_tray, send_circle, stop_ring, toolbar_slot};
use nexus_desktop_ui::composer_strip::send_shown;
use nexus_desktop_ui::dock_pieces::{
    ON_QUEUE_CAP, ON_QUEUE_LINE, QUEUED_CHIP_LINE, held_header, on_queue_row, on_queue_words, queue_actions,
    queue_line, queued_chip_led, queued_header,
};
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tooltip::Tip as _;
use nexus_protocol::args::QueueChange;
use nexus_view_models::waiting::resume;

use crate::app::NexusWeb;
use crate::composer::Stop;

impl NexusWeb {
    /// What the composer has at its end, by Desktop's rule ([`send_shown`]). Send comes once there is something to send.
    /// While an answer comes, Stop stands there, with Queue in a chat. In a Code session Send itself queues.
    pub(crate) fn composer_buttons(
        &self,
        nothing: bool,
        ready: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let (busy, code) = (self.open().stoppable, self.open().code);
        let stop = stop_ring("stop", palette.working(), cx.reduce_motion(), None, palette)
            .tip_icon(tr("Stop (Esc)"))
            .on_click(cx.listener(|this, _, _, cx| this.stop(cx)));
        let queue =
            queue_button(!nothing, palette).on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
        let send = send_circle("send", ready, palette)
            .aria_label(tr("Send"))
            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
        let sends = send_shown(!nothing, busy, code, ready, false);
        let mut buttons = vec![toolbar_slot("stop-slot", busy, focusable(stop, palette)).into_any_element()];
        if !code {
            buttons.push(toolbar_slot("queue-slot", busy, focusable(queue, palette)).into_any_element());
        }
        buttons.push(toolbar_slot("send-slot", sends, send).into_any_element());
        buttons
    }

    /// Escape stops the answer, where nothing else takes the key.
    pub(crate) fn on_stop(&mut self, _: &Stop, _: &mut Window, cx: &mut Context<Self>) {
        // While the agent asks for a permission, Escape is its card's.
        let free = self.code.as_ref().is_none_or(|code| code.read(cx).escape_stops());
        if self.open().stoppable && free {
            self.stop(cx);
        } else {
            cx.propagate();
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.chat().update(cx, |chat, cx| chat.stop(cx));
    }

    /// The messages that wait, over the composer's box: Send now, or take back. After an answer that did not finish
    /// they wait for the person, who lets them go with Resume.
    pub(crate) fn render_queue(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let waiting = &self.open().waiting;
        let rows = waiting.iter().enumerate().map(|(ix, message)| {
            let change = |change: QueueChange| {
                let key = message.key.clone();
                cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                    let (key, change) = (key.clone(), change.clone());
                    this.chat().update(cx, |chat, cx| chat.change_waiting(&key, change, cx));
                })
            };
            let code = self.open().code;
            let actions = queue_actions(if code { ON_QUEUE_LINE } else { QUEUED_CHIP_LINE })
                .child(
                    focusable(text_button(("send-now", ix), tr("Send now"), false, palette), palette)
                        .on_click(change(QueueChange::SendNow)),
                )
                .child(
                    focusable(small_icon_button(("take-back", ix), Lucide::X, palette), palette)
                        .tip_icon(tr("Take back"))
                        .on_click(change(QueueChange::Cancel)),
                );
            let row = if code {
                let words = on_queue_words(queue_line(&message.text), &message.text, false, palette);
                on_queue_row(("queued", ix), words, None, palette).debug_selector(move || format!("queued-{ix}"))
            } else {
                queued_chip_led(("queued", ix), ix, &message.text, None, false, palette)
            };
            // Nexus knows a message by its turn, which it gives when it takes the message.
            row.when(message.taken, |row| row.child(actions))
        });
        let working = self.chat().read(cx).is_stoppable(cx);
        let held = resume(waiting.iter().map(|message| message.resumes), working, false).is_some();
        let header = if held {
            let go_on = focusable(text_button("resume", tr("Resume"), true, palette), palette)
                .on_click(cx.listener(|this, _, _, cx| this.chat().update(cx, |chat, cx| chat.resume_waiting(cx))));
            let error = waiting.iter().find_map(|message| message.error.clone());
            held_header(waiting.len(), error, palette).child(go_on)
        } else {
            queued_header(waiting.len(), "sent in order when this answer ends", palette)
        };
        let tray = (!waiting.is_empty()).then(|| {
            let tray = composer_tray(false, palette).debug_selector(|| "queue".into());
            if self.open().code {
                // Desktop's session has plain rows, about five high, then it scrolls.
                let rows = v_flex()
                    .id("queue-rows")
                    .w_full()
                    .max_h(px(ON_QUEUE_CAP))
                    .overflow_y_scroll()
                    .children(rows);
                // Rows with no head, as Desktop's, but held ones need their Resume.
                let head = held.then_some(header);
                return tray
                    .child(div().mx(px(12.)).pt(px(8.)).pb(px(4.)).children(head).child(rows))
                    .into_any_element();
            }
            tray.child(
                v_flex()
                    .relative()
                    .w_full()
                    .px(px(6.))
                    .pt(px(6.))
                    .gap(px(4.))
                    .child(header)
                    .children(rows),
            )
            .into_any_element()
        });
        motion::reveal("queue", tray.is_some(), tray)
    }
}

/// Desktop's Queue, in Send's place while a chat answers: faded while there is nothing to queue.
fn queue_button(ready: bool, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id("queue-message")
        .h(px(28.))
        .ml(px(4.))
        .pl(px(10.))
        .pr(px(12.))
        .gap(px(6.))
        .flex_none()
        .rounded_full()
        .bg(palette.primary)
        .text_color(palette.primary_foreground)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .when(!ready, |button| button.opacity(0.4))
        .when(ready, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.opacity(0.88))
                .active(|style| style.opacity(0.72))
        })
        .child(
            Icon::new(Lucide::ListOrdered)
                .size(px(14.))
                .text_color(palette.primary_foreground),
        )
        .child(tr("Queue"))
}
