//! Rewind on one of the person's messages, as on Desktop: the conversation goes back to before it, and the message
//! comes back to the composer. The later messages stay, dimmed, and files stay as they are.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::answer_footer;
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::message_actions::{MessageAction, action_now, can_act_on};
use nexus_desktop_transcript::rewind_card::{Rewinding, render_rewind_confirm};
use nexus_desktop_transcript::transcript::Message;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::palette::Palette;
use nexus_protocol::wire::Seq;

use super::CodeSession;

impl CodeSession {
    /// Rewind beside the message's Copy. While the agent works it is there, faded, and says why.
    pub(super) fn rewind_action(
        &self,
        message: Message,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let runs_here = !self.ended && self.chat.read(cx).client(cx).is_some();
        if !can_act_on(runs_here, message.linked, message.rewound, false) {
            return None;
        }
        let seq = message.seq;
        let (now, tip) = action_now(MessageAction::Rewind, self.clock.is_some());
        let button = answer_footer::hover_button(("rewind", seq as u64), Lucide::Undo2, tip, palette)
            .debug_selector(move || format!("rewind-{seq}"))
            .aria_label(tip);
        Some(if now {
            focusable(button, palette)
                .on_click(cx.listener(move |this, _, _, cx| this.ask_rewind(seq, cx)))
                .into_any_element()
        } else {
            button.opacity(0.4).into_any_element()
        })
    }

    /// The question under the message at event `seq`.
    pub(super) fn rewind_card(&self, seq: i64, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rewinding = self.rewinding.as_ref().filter(|rewinding| rewinding.seq == seq)?;
        let cancel = cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_rewind(cx));
        let confirm = cx.listener(|this, _: &ClickEvent, _, cx| this.confirm_rewind(cx));
        Some(render_rewind_confirm(rewinding, palette, cancel, confirm).into_any_element())
    }

    fn ask_rewind(&mut self, seq: i64, cx: &mut Context<Self>) {
        if self.rewinding.as_ref().is_some_and(|rewinding| rewinding.busy) {
            return;
        }
        self.rewinding = Some(Rewinding {
            seq,
            busy: false,
            error: None,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn rewind_error(&self) -> Option<SharedString> {
        self.rewinding.as_ref()?.error.clone()
    }

    fn cancel_rewind(&mut self, cx: &mut Context<Self>) {
        self.rewinding = self.rewinding.take().filter(|rewinding| rewinding.busy);
        cx.notify();
    }

    fn confirm_rewind(&mut self, cx: &mut Context<Self>) {
        let Some(rewinding) = self.rewinding.as_mut().filter(|rewinding| !rewinding.busy) else {
            return;
        };
        // The message as it reads now, before the rewind dims it.
        let text = self.log.blocks.iter().find_map(|block| match block.inner() {
            Block::User { seq, text, .. } if *seq == rewinding.seq => Some(text.clone()),
            _ => None,
        });
        let (Some(text), Ok(to)) = (text, u64::try_from(rewinding.seq)) else {
            return;
        };
        rewinding.busy = true;
        rewinding.error = None;
        let rewound = self.chat.update(cx, |chat, cx| chat.rewind(Seq(to), text.into(), cx));
        cx.spawn(async move |this, cx| {
            let answer = rewound.await;
            this.update(cx, |this, cx| {
                match answer {
                    Ok(()) => {
                        this.rewinding = None;
                        this.wants_caret = true;
                    }
                    Err(why) => {
                        if let Some(rewinding) = &mut this.rewinding {
                            rewinding.busy = false;
                            rewinding.error = Some(why);
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }
}
