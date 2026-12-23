//! Review an explicit change to person-confirmed chat writes. Module grants are independent.

use super::*;
use nexus_client::connectors::CHAT_WRITES;
use policy::{ChatPolicy, Review};

#[derive(Default)]
pub(super) struct Editor {
    pub(super) saved: Option<ChatPolicy>,
    pub(super) review: Option<Review>,
    pub(super) details: HashMap<String, Value>,
    pub(super) expanded: HashMap<(String, String), bool>,
}

impl ConnectorsPage {
    pub(super) fn read_chat(&self, cx: &mut Context<Self>) {
        let request = self.ctx.gateway.read_versioned(CHAT_WRITES.into());
        let revision = self.revision;
        cx.spawn(async move |page, cx| {
            let response = request.await;
            let _ = page.update(cx, |page, cx| {
                if revision != page.revision || !page.ctx.gateway.current() {
                    return;
                }
                let enabled = response
                    .map_err(|error| plain(&error.to_string()))
                    .and_then(|(answer, tag)| {
                        page.chat_editor.saved = ChatPolicy::read(&answer, tag);
                        parse_chat(&answer).ok_or_else(|| "Could not read the chat write setting.".into())
                    });
                refreshed(
                    page.chat.get_or_insert(Load::Loading),
                    enabled,
                    &mut page.refresh_errors,
                    "chat writes",
                );
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn may_edit_chat(&self) -> bool {
        self.side == Side::Org
            && matches!(self.me, Load::Ready(rights) if rights.manage)
            && self.ctx.gateway.current()
            && self.busy.is_none()
            && self.refresh_errors.is_empty()
            && self.chat_editor.saved.is_some()
            && self.access_review.is_none()
    }

    pub(super) fn review_chat(&mut self, cx: &mut Context<Self>) {
        if !self.may_edit_chat() || self.chat_editor.review.is_some() {
            return;
        }
        self.chat_editor.review = self.chat_editor.saved.as_ref().map(ChatPolicy::review_switch);
        cx.notify();
    }

    pub(super) fn save_chat(&mut self, cx: &mut Context<Self>) {
        if !self.may_edit_chat() {
            return;
        }
        let Some(review) = self.chat_editor.review.take() else {
            return;
        };
        self.busy = Some("chat".into());
        let request = self.ctx.gateway.write_matched(
            Verb::Put,
            CHAT_WRITES.into(),
            Some(review.body.clone()),
            uuid::Uuid::new_v4().to_string(),
            review.tag.clone(),
        );
        fetch(cx, request, move |page, answer, cx| {
            page.busy = None;
            // A manual refresh can finish before this PUT. Reload again after the write, never replay it.
            if !page.ctx.gateway.current() {
                return;
            }
            let result = match answer {
                Ok(raw) if review.confirmed(&raw) => {
                    Ok("Gateway accepted the change. Check the refreshed policy below.".into())
                }
                Ok(_) => Err("Could not verify the saved chat policy. Check the refreshed policy.".into()),
                Err(nexus_client::Error::Core(error)) if error.status == 428 => {
                    Err("Gateway requires a policy version. Review the current settings before saving again.".into())
                }
                Err(nexus_client::Error::Core(error)) if error.status == 412 => {
                    Err("The policy changed. Review the current settings before saving again.".into())
                }
                Err(error) => Err(error.to_string()),
            };
            page.done("", result);
            page.load(cx);
        });
        cx.notify();
    }

    pub(super) fn render_chat_review(&self, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let review = self.chat_editor.review.as_ref()?;
        let saved = self.chat_editor.saved.as_ref()?;
        let mut panel = v_flex()
            .gap(px(8.))
            .mt(px(12.))
            .rounded(px(12.))
            .bg(palette.raised)
            .p(px(14.))
            .child(ui::label("Review changes for the organization", palette));
        let change = if review.enabled { "Turn on" } else { "Turn off" };
        panel = panel.child(ui::note(
            format!("{change} person-confirmed changes from chat. Keep these allowed operations:"),
            palette,
        ));
        if saved.operations.is_empty() {
            panel = panel.child(ui::note("None", palette));
        }
        for (name, id) in &saved.operations {
            panel = panel.child(ui::note(format!("{name} / {id}"), palette));
        }
        if saved.default {
            panel = panel.child(ui::note(
                "Saving replaces the Gateway default with an organization policy.",
                palette,
            ));
        }
        Some(
            panel.child(
                h_flex()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        ui::button("cancel-chat", "Cancel", palette).on_click(cx.listener(|page, _, _, cx| {
                            page.chat_editor.review = None;
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::primary_button("save-chat", "Save changes", palette)
                            .on_click(cx.listener(|page, _, _, cx| page.save_chat(cx))),
                    ),
            ),
        )
    }
}
