//! Private to the starter, outside the transcript and both composers.
use super::*;

impl Channels {
    pub(super) fn plan_prompt(&self, p: Palette, cx: &Context<Self>) -> Option<Div> {
        if !self.connected() {
            return None;
        }
        let root = self.destination.root.clone()?;
        let notice = self.sessions.notices.get(&root)?;
        let row = v_flex()
            .flex_none()
            .min_w_0()
            .gap(px(6.))
            .px(px(12.))
            .py(px(8.))
            .text_size(px(12.))
            .line_height(px(17.))
            .text_color(p.text_2())
            .debug_selector(|| "board-plan-prompt".into());
        let actions = h_flex().gap(px(8.)).flex_wrap();
        Some(match notice {
            PlanNotice::Connecting => row.child("Connecting to your cloud session…"),
            PlanNotice::ApproveClaude => row
                .child(title("Approve Claude for cloud sessions", p))
                .child("Approve in the browser to start the session. Your message is already posted.")
                .child(
                    actions.child(
                        action("board-cancel-approval", "Cancel", p)
                            .debug_selector(|| "board-cancel-approval".into())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if matches!(this.sessions.notices.get(&root), Some(PlanNotice::ApproveClaude)) {
                                    this.sessions.pending.remove(&root);
                                    this.sessions.notices.remove(&root);
                                    cx.notify();
                                }
                            })),
                    ),
                ),
            PlanNotice::ChatGpt { code, link, expires } => {
                let copy = code.clone();
                let url = link.clone();
                row.child(title("Sign in to ChatGPT", p))
                    .child(
                        "Only you can see this code. Enter it on OpenAI’s site. The cloud machine keeps this sign-in.",
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .flex_wrap()
                            .child(title(code.clone(), p))
                            .child(expires.clone()),
                    )
                    .child(
                        actions
                            .child(
                                action("board-plan-open", "Open OpenAI", p)
                                    .debug_selector(|| "board-plan-open".into())
                                    .on_click(move |_, _, cx| crate::external_link::open(&url, cx)),
                            )
                            .child(
                                action("board-plan-copy", "Copy code", p)
                                    .debug_selector(|| "board-plan-copy".into())
                                    .on_click(move |_, _, cx| crate::ui::clipboard::write(copy.clone(), cx)),
                            ),
                    )
            }
            PlanNotice::Reconnect(why) => row.child(*why).child(
                actions.child(
                    action("board-plan-connect", "Reconnect", p)
                        .debug_selector(|| "board-plan-connect".into())
                        .on_click(cx.listener(move |this, _, _, cx| this.connect_plan(&root, true, cx))),
                ),
            ),
        })
    }
}
