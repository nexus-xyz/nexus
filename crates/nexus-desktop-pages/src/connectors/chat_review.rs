//! Review an explicit set of person-confirmed chat writes. Module grants are independent.

use super::*;
use nexus_client::connectors::CHAT_WRITES;
use policy::{ChatPolicy, Review};

#[derive(Default)]
pub(super) struct Editor {
    pub(super) saved: Option<ChatPolicy>,
    pub(super) draft: Option<policy::Draft>,
    pub(super) review: Option<Review>,
    pub(super) details: HashMap<String, Value>,
    pub(super) expanded: HashMap<(String, String), bool>,
}

impl Editor {
    /// A removal needs only the saved entry. An addition must still be a write on this service.
    pub(super) fn current_additions(&self, name: &str) -> bool {
        let (Some(saved), Some(draft)) = (&self.saved, &self.draft) else {
            return true;
        };
        let writes = match self.details.get(name) {
            Some(detail) => policy::writes(name, detail),
            None => std::collections::BTreeSet::new(),
        };
        draft
            .additions(saved)
            .all(|(owner, id)| owner != name || writes.contains(id))
    }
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

    pub(super) fn review_chat(&mut self, connector: Option<&str>, cx: &mut Context<Self>) {
        if !self.may_edit_chat() || self.chat_editor.review.is_some() {
            return;
        }
        let Some(saved) = self.chat_editor.saved.as_ref() else {
            return;
        };
        self.chat_editor.review = match (connector, &self.chat_editor.draft) {
            (Some(name), Some(draft))
                if self.open.as_deref() == Some(name)
                    && draft.owner(saved) == Some(name)
                    && self.chat_editor.current_additions(name) =>
            {
                saved.review(draft)
            }
            (None, None) => {
                let mut draft = saved.draft();
                draft.enabled = !saved.enabled;
                saved.review(&draft)
            }
            _ => return,
        };
        cx.notify();
    }

    pub(super) fn save_chat(&mut self, cx: &mut Context<Self>) {
        if !self.may_edit_chat() {
            return;
        }
        let Some(review) = self.chat_editor.review.take() else {
            return;
        };
        self.chat_editor.draft = None;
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

    pub(super) fn render_chat_review(
        &self,
        connector: Option<&str>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let review = self.chat_editor.review.as_ref()?;
        let operation = review.added.first().or_else(|| review.removed.first());
        if operation.map(|(name, _)| name.as_str()) != connector {
            return None;
        }
        let saved = self.chat_editor.saved.as_ref()?;
        let mut panel = v_flex()
            .gap(px(8.))
            .mt(px(12.))
            .rounded(px(12.))
            .bg(palette.raised)
            .p(px(14.))
            .child(ui::label("Review changes for the organization", palette));
        if let Some((name, _)) = operation {
            let offered = matches!(&self.catalog, Load::Ready(items) if items.iter().any(|item| item.name == *name && item.offered));
            let labels = write_labels::WriteLabels::new(name, self.chat_editor.details.get(name).filter(|_| offered));
            let before = saved.operations.iter().filter(|(owner, _)| owner == name).count();
            let after = before + review.added.len() - review.removed.len();
            panel = panel.child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.strong)
                    .child(format!(
                        "{} · {before} → {after} saved permissions",
                        connector_name(name)
                    )),
            );
            for (change, operations) in [("Allow", &review.added), ("Remove", &review.removed)] {
                for (_, id) in operations {
                    panel = panel.child(
                        h_flex()
                            .gap(px(12.))
                            .py(px(8.))
                            .border_t_1()
                            .border_color(palette.border)
                            .child(labels.lines(id, palette).flex_1())
                            .child(ui::pill(change, palette)),
                    );
                }
            }
            panel = panel.child(ui::note("All other operations stay the same.", palette));
            let state = if review.enabled { "on" } else { "off" };
            panel = panel.child(ui::note(format!("Changes from chat stay {state}."), palette));
        } else {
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
                        ui::button(
                            "cancel-chat",
                            if operation.is_some() { "Edit" } else { "Cancel" },
                            palette,
                        )
                        .on_click(cx.listener(|page, _, _, cx| {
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
