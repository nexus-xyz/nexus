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
    pub(super) fn render_chat_operations(&self, card: &Card, palette: Palette, cx: &mut Context<Self>) -> Option<Div> {
        let name = &card.connector.name;
        let detail = self.chat_editor.details.get(name).filter(|_| card.connector.offered);
        let saved = self.chat_editor.saved.as_ref()?;
        let writes = match detail {
            Some(detail) => policy::writes(name, detail),
            None => std::collections::BTreeSet::new(),
        };
        let retained: Vec<_> = saved
            .operations
            .iter()
            .filter(|(connector, id)| connector == name && !writes.contains(id))
            .collect();
        if writes.is_empty() && retained.is_empty() {
            return None;
        }
        let count = writes.iter().filter(|id| saved.allows(name, id)).count();
        let mut panel = v_flex().gap(px(12.)).child(ui::label(
            format!("{count} of {} listed writes allowed", writes.len()),
            palette,
        ));
        let labels = write_labels::WriteLabels::new(name, detail);
        let mut resources: Vec<_> = groups(name, &writes).into_iter().collect();
        resources.sort_by_key(|(_, ids)| std::cmp::Reverse(ids.len()));
        let mut list = ui::card_frame(palette).id(SharedString::from(format!("chat-operations-{name}")));
        for (position, (resource, ids)) in resources.into_iter().enumerate() {
            let selected = ids.iter().filter(|id| saved.allows(name, id)).count();
            let mut group = v_flex()
                .w_full()
                .when(position > 0, |row| row.border_t_1().border_color(palette.border))
                .p(px(12.))
                .gap(px(6.));
            if ids.len() > 1 {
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
                                .disabled(true)
                                .checked(selected == ids.len())
                                .indeterminate(selected > 0 && selected < ids.len()),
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
                group = group.child(
                    Checkbox::new(SharedString::from(format!("write-item-{id}")))
                        .accessibility_label(labels.accessible(id))
                        .child(labels.lines(id, palette))
                        .py(px(7.))
                        .px(px(4.))
                        .rounded(px(8.))
                        .disabled(true)
                        .checked(saved.allows(name, id))
                        .when(ids.len() > 1, |item| item.ml(px(18.))),
                );
            }
            list = list.child(group);
        }
        if !writes.is_empty() {
            panel = panel.child(list);
        }
        for (_, id) in retained {
            panel = panel.child(ui::note(
                format!("{id} · Saved permission. This write is not in the current list."),
                palette,
            ));
        }
        Some(block(
            "Allowed changes from chat",
            Some("Each change needs confirmation. Reads and module grants stay the same."),
            panel,
            palette,
        ))
    }
}
