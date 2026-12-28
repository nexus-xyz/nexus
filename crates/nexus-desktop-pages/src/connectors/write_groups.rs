//! Group the current service's writes for display. Only explicit operation IDs go to Gateway.

use super::*;
use gpui_kit::component::{Disableable, checkbox::Checkbox};
use std::collections::BTreeMap;

/// Gateway supplies operation IDs, not group IDs. Keep the raw IDs visible under each resource.
pub(super) fn groups(name: &str, writes: &std::collections::BTreeSet<String>) -> BTreeMap<String, Vec<String>> {
    let mut groups = BTreeMap::<String, Vec<String>>::new();
    for id in writes {
        let resource = write_labels::resource(name, id);
        groups.entry(resource.to_owned()).or_default().push(id.clone());
    }
    groups
}

impl ConnectorsPage {
    pub(super) fn select_writes(&mut self, name: &str, ids: &[String], allow: bool, cx: &mut Context<Self>) {
        if !self.may_edit_chat()
            || self.chat_editor.review.is_some()
            || self.open.as_deref() != Some(name)
            || !matches!(&self.catalog, Load::Ready(items) if items.iter().any(|item| item.name == name && (!allow || item.offered)))
        {
            return;
        }
        let editor = &mut self.chat_editor;
        let Some(saved) = editor.saved.as_ref() else { return };
        let draft = editor.draft.get_or_insert_with(|| saved.draft());
        if draft.owner(saved).is_some_and(|owner| owner != name) {
            return;
        }
        let listed = editor
            .details
            .get(name)
            .is_some_and(|detail| draft.select(name, ids, allow, detail));
        if !allow
            && !listed
            && let [id] = ids
        {
            draft.remove_saved(saved, name, id);
        }
        if !draft.changed(saved) {
            editor.draft = None;
        }
        cx.notify();
    }

    pub(super) fn render_chat_operations(&self, card: &Card, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let name = &card.connector.name;
        let detail = self.chat_editor.details.get(name).filter(|_| card.connector.offered);
        let saved = self.chat_editor.saved.as_ref()?;
        let writes = match detail {
            Some(detail) => policy::writes(name, detail),
            None => std::collections::BTreeSet::new(),
        };
        let initial = saved.draft();
        let draft = self.chat_editor.draft.as_ref().unwrap_or(&initial);
        if let Some(owner) = draft.owner(saved).filter(|owner| *owner != name) {
            return Some(ui::note(
                format!(
                    "Review or cancel your changes to {} before editing another connector.",
                    connector_name(owner)
                ),
                palette,
            ));
        }
        let retained: Vec<_> = saved
            .operations
            .iter()
            .filter(|(connector, id)| connector == name && !writes.contains(id))
            .collect();
        if writes.is_empty() && retained.is_empty() {
            return None;
        }
        if let Some(review) = self.render_chat_review(Some(name), palette, cx) {
            return Some(review);
        }
        let busy = !self.may_edit_chat()
            || self.chat_editor.review.is_some()
            || matches!(self.abilities.get(name), Some(Load::Loading));
        let count = writes.iter().filter(|id| draft.allows(name, id)).count();
        let mut panel = v_flex().gap(px(12.)).when(!writes.is_empty(), |panel| {
            panel.child(
                ui::label(format!("{count} of {} listed writes allowed", writes.len()), palette)
                    .debug_selector(|| "listed-write-count".into()),
            )
        });
        let labels = write_labels::WriteLabels::new(name, detail);
        let mut resources: Vec<_> = groups(name, &writes).into_iter().collect();
        resources.sort_by_key(|(_, ids)| std::cmp::Reverse(ids.len()));
        let mut list = ui::card_frame(palette).id(SharedString::from(format!("chat-operations-{name}")));
        for (position, (resource, ids)) in resources.into_iter().enumerate() {
            let selected = ids.iter().filter(|id| draft.allows(name, id)).count();
            let mut group = v_flex()
                .w_full()
                .when(position > 0, |row| row.border_t_1().border_color(palette.border))
                .p(px(12.))
                .gap(px(6.));
            if ids.len() > 1 {
                let target = name.clone();
                let all = ids.clone();
                let title = connector_name(&resource);
                let key = (name.clone(), resource.clone());
                let expanded = self.chat_editor.expanded.get(&key).copied().unwrap_or(position == 0);
                let fold = crate::row::icon_button(
                    SharedString::from(format!("show-writes-{resource}")),
                    if expanded {
                        Lucide::ChevronUp
                    } else {
                        Lucide::ChevronDown
                    },
                    if expanded { "Hide operations" } else { "Show operations" },
                    palette,
                )
                .aria_expanded(expanded)
                .aria_label(format!("{} {title} operations", if expanded { "Hide" } else { "Show" }))
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.chat_editor.expanded.insert(key.clone(), !expanded);
                    cx.notify();
                }));
                group = group.child(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            Checkbox::new(SharedString::from(format!("write-group-{resource}")))
                                .accessibility_label(format!("{title}, {selected} of {} allowed", ids.len()))
                                .flex_1()
                                .min_w_0()
                                .label(title)
                                .disabled(busy)
                                .checked(selected == ids.len())
                                .indeterminate(selected > 0 && selected < ids.len())
                                .on_change(cx.listener(move |page, allow: &bool, _, cx| {
                                    page.select_writes(&target, &all, *allow, cx)
                                })),
                        )
                        .child(ui::note(format!("{selected} / {}", ids.len()), palette))
                        .child(fold),
                );
                if !expanded {
                    list = list.child(group);
                    continue;
                }
            }
            for id in &ids {
                let target = name.clone();
                let one = [id.clone()];
                group = group.child(
                    Checkbox::new(SharedString::from(format!("write-item-{id}")))
                        .accessibility_label(labels.accessible(id))
                        .child(labels.lines(id, palette).when(busy, |lines| lines.opacity(0.6)))
                        .py(px(7.))
                        .px(px(4.))
                        .rounded(px(8.))
                        .when(!busy, |row| row.hover(|row| row.bg(palette.hover)))
                        .disabled(busy)
                        .checked(draft.allows(name, id))
                        .when(ids.len() > 1, |item| item.ml(px(18.)))
                        .on_change(
                            cx.listener(move |page, allow: &bool, _, cx| page.select_writes(&target, &one, *allow, cx)),
                        ),
                );
            }
            list = list.child(group);
        }
        if !writes.is_empty() {
            panel = panel.child(list);
        }
        for (ix, (_, id)) in retained.into_iter().enumerate() {
            let target = name.clone();
            let one = [id.clone()];
            let remove = if busy || !draft.allows(name, id) {
                ui::disabled_button(
                    ("remove-saved", ix),
                    if draft.allows(name, id) {
                        "Remove"
                    } else {
                        "Pending removal"
                    },
                    palette,
                )
            } else {
                ui::button(("remove-saved", ix), "Remove", palette)
                    .on_click(cx.listener(move |page, _, _, cx| page.select_writes(&target, &one, false, cx)))
            };
            panel = panel.child(
                h_flex()
                    .gap(px(8.))
                    .flex_wrap()
                    .child(
                        ui::note(
                            format!("{id} · Saved permission. Could not verify this write in the current list."),
                            palette,
                        )
                        .max_w_full()
                        .debug_selector(|| "saved-write-caption".into()),
                    )
                    .child(remove),
            );
        }
        let target = name.clone();
        let clear = if busy || count == 0 {
            ui::disabled_button("clear-writes", "Clear listed writes", palette)
        } else {
            let all: Vec<_> = writes.into_iter().collect();
            ui::button("clear-writes", "Clear listed writes", palette)
                .on_click(cx.listener(move |page, _, _, cx| page.select_writes(&target, &all, false, cx)))
        };
        let target = name.clone();
        let review = if busy || self.chat_editor.draft.is_none() {
            ui::disabled_button("review-writes", "Review changes", palette)
        } else {
            ui::primary_button("review-writes", "Review changes", palette)
                .on_click(cx.listener(move |page, _, _, cx| page.review_chat(Some(&target), cx)))
        };
        let actions = h_flex()
            .flex_wrap()
            .gap(px(8.))
            .child(clear)
            .when(self.chat_editor.draft.is_some(), |row| {
                row.child(
                    ui::button("discard-writes", "Cancel", palette).on_click(cx.listener(|page, _, _, cx| {
                        page.chat_editor.draft = None;
                        cx.notify();
                    })),
                )
            })
            .child(review);
        Some(block(
            "Allowed changes from chat",
            Some("Each change needs confirmation. Reads and module grants stay the same."),
            panel.child(actions),
            palette,
        ))
    }
}
