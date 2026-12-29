use super::Channels;
use crate::{
    palette::Palette,
    tokens,
    ui::buttons::{focusable, glyph},
    view::{
        action, button,
        parts::{avatar, label},
        title,
    },
};
use gpui_kit::{
    assets::IconName as Lucide,
    component::{h_flex, input::Input, v_flex},
    prelude::*,
    *,
};

impl Channels {
    fn choose_peer(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.session.as_ref().is_none_or(|s| !s.people.contains_key(id)) {
            return;
        }
        let panel = &mut self.conversations;
        if panel.running.is_some() {
            return;
        }
        if let Some(i) = panel.selected.iter().position(|peer| peer == id) {
            panel.selected.remove(i);
        } else if panel.selected.len() < 2 {
            panel.selected.push(id.to_owned());
        }
        panel.error = None;
        cx.notify();
    }

    /// Only an exact membership match can tell us how an existing DM is delivered.
    fn audience(&self) -> &'static str {
        let Some(session) = &self.session else {
            return "Choose one or two teammates.";
        };
        let selected = &self.conversations.selected;
        if selected.is_empty() {
            return "Choose one or two teammates.";
        }
        let me = session.actor.strip_prefix("nexus:user:").unwrap_or_default();
        let existing = self
            .directory
            .rooms
            .iter()
            .flat_map(|rooms| rooms.values())
            .find(|room| {
                room.members.len() == selected.len() + 1
                    && room.members.iter().any(|id| id == me)
                    && selected.iter().all(|id| room.members.contains(id))
            });
        match existing {
            Some(room) if room.synced => "Messages also appear in this Slack conversation.",
            Some(_) => "Only the participants can read this conversation.",
            None if self.link.status.is_some() => "Check Slack delivery in the conversation before sending.",
            None => "Opening a conversation does not send a message.",
        }
    }

    fn peer_identity(&self, id: &str, size: f32, p: Palette) -> Div {
        let session = self.session.as_ref();
        let name = session
            .and_then(|s| s.people.get(id))
            .map_or("Workspace member", String::as_str);
        let handle = session.and_then(|s| s.handles.get(id));
        h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(12.))
            .child(avatar(name, &format!("nexus:user:{id}"), false, size, p))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(title(name.to_owned(), p).text_size(px(if size > 32. { 16. } else { 14. })))
                    .when_some(handle, |row, h| row.child(label(format!("@{h}"), p))),
            )
    }

    pub(super) fn people_list(&self, compact: bool, p: Palette, cx: &Context<Self>) -> Div {
        let Some(session) = &self.session else { return div() };
        let panel = &self.conversations;
        let ids = &panel.peers;
        let empty = ids.is_empty();
        let busy = panel.running.is_some();
        let mut people = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(if compact { 8. } else { 12. }))
            .pt(px(if compact { 12. } else { 16. }))
            .when(!compact, |col| {
                col.child(
                    label("To", p)
                        .mx(px(20.))
                        .text_color(p.strong)
                        .font_weight(FontWeight::MEDIUM),
                )
            });
        if !panel.selected.is_empty() {
            let mut chips = h_flex().flex_wrap().gap(px(4.)).px(px(16.)).flex_none();
            for id in &panel.selected {
                let Some(name) = session.people.get(id) else { continue };
                let id = id.clone();
                chips = chips.child(
                    action(format!("remove-peer-{id}"), format!("{name}  ×"), p)
                        .aria_label(format!("Remove {name}"))
                        .bg(p.hover)
                        .max_w_full()
                        .truncate()
                        .on_click(cx.listener(move |this, _, _, cx| this.choose_peer(&id, cx))),
                );
            }
            people = people.child(chips);
        }
        people = people
            .child(div().mx(px(16.)).flex_none().child(Input::new(&panel.input)))
            .child(
                div()
                    .mx(px(20.))
                    .text_size(px(13.))
                    .text_color(p.secondary)
                    .child("Adding a teammate opens a separate conversation."),
            );
        if empty {
            people = people.child(div().mx(px(20.)).flex_1().child(if session.people.is_empty() {
                "No teammates loaded. Try again when the team list is available."
            } else {
                "No matching teammates."
            }));
        } else {
            let view = cx.weak_entity();
            let rows = uniform_list("dm-people", ids.len(), move |range, _, cx| {
                view.update(cx, |this, cx| {
                    range
                        .filter_map(|i| {
                            let id = this.conversations.peers.get(i)?.clone();
                            let checked = this.conversations.selected.contains(&id);
                            let unavailable = busy || (!checked && this.conversations.selected.len() == 2);
                            let name = this.session.as_ref()?.people.get(&id)?.clone();
                            Some(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .px(px(12.))
                                    .h(px(if compact { 50. } else { 56. }))
                                    .child(
                                        focusable(h_flex().id(SharedString::from(format!("board-peer-{id}"))), p)
                                            .debug_selector(|| "board-peer".into())
                                            .aria_label(if checked {
                                                format!("Remove {name}")
                                            } else {
                                                format!("Add {name}")
                                            })
                                            .rounded(px(tokens::ROW_RADIUS))
                                            .size_full()
                                            .px(px(12.))
                                            .gap(px(8.))
                                            .when(checked, |r| r.bg(p.hover))
                                            .when(unavailable, |r| r.opacity(0.55).cursor_default())
                                            .when(!unavailable, |r| {
                                                r.cursor_pointer().hover(move |s| s.bg(p.selected)).on_click(
                                                    cx.listener({
                                                        let id = id.clone();
                                                        move |this, _, _, cx| this.choose_peer(&id, cx)
                                                    }),
                                                )
                                            })
                                            .child(this.peer_identity(&id, 32., p))
                                            .child(
                                                glyph(
                                                    if checked { Lucide::CircleCheck } else { Lucide::Circle },
                                                    if checked { p.strong } else { p.icon },
                                                )
                                                .size(px(18.)),
                                            ),
                                    )
                                    .into_any_element(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .track_scroll(&panel.scroll);
            people = people.child(div().flex_1().min_h_0().child(rows.size_full()));
        }
        let audience = panel
            .selected
            .iter()
            .filter_map(|id| session.people.get(id))
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        people.child(
            v_flex()
                .flex_none()
                .gap(px(12.))
                .border_t_1()
                .border_color(p.control_ring(false))
                .p(px(16.))
                .when(!audience.is_empty(), |r| {
                    r.child(
                        h_flex()
                            .gap(px(8.))
                            .child(glyph(Lucide::Lock, p.icon).size(px(16.)))
                            .child(title(format!("You and {audience}"), p).min_w_0()),
                    )
                })
                .child(div().text_size(px(13.)).text_color(p.secondary).child(self.audience()))
                .when_some(panel.error.clone(), |r, e| {
                    r.child(div().text_color(p.destructive).child(e))
                })
                .child(
                    h_flex()
                        .justify_between()
                        .child(
                            action("cancel-direct", "Cancel", p)
                                .on_click(cx.listener(|this, _, w, cx| this.change_panel(None, w, cx))),
                        )
                        .child(
                            button("submit-panel", if busy { "Opening…" } else { "Open conversation" })
                                .debug_selector(|| "board-submit-panel".into())
                                .bg(p.primary)
                                .text_color(p.primary_foreground)
                                .rounded_full()
                                .px(px(12.))
                                .py(px(8.))
                                .when(busy || panel.selected.is_empty(), |b| b.opacity(0.5).cursor_default())
                                .when(!busy && !panel.selected.is_empty(), |b| {
                                    b.on_click(cx.listener(|this, _, w, cx| this.submit_panel(w, cx)))
                                }),
                        ),
                ),
        )
    }

    pub(super) fn profile(&self, p: Palette) -> Div {
        let Some((room, session)) = self
            .destination
            .path
            .as_deref()
            .and_then(|path| self.directory.room(path))
            .zip(self.session.as_ref())
        else {
            return div();
        };
        let mut profile = v_flex()
            .id("dm-profile")
            .size_full()
            .overflow_y_scroll()
            .min_h_0()
            .p(px(24.))
            .gap(px(20.));
        for member in &room.members {
            if Some(member.as_str()) == session.actor.strip_prefix("nexus:user:") {
                continue;
            }
            profile = profile.child(self.peer_identity(member, 48., p).flex_none());
        }
        let history = self.directory.slack.as_ref().and_then(|s| s.history_url(&room.path));
        div().size_full().child(
            profile
                .child(
                    v_flex()
                        .border_t_1()
                        .border_color(p.control_ring(false))
                        .pt(px(16.))
                        .gap(px(8.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .child(glyph(Lucide::Lock, p.icon).size(px(16.)))
                                .child(title("Direct message", p)),
                        )
                        .child(
                            div()
                                .text_color(p.secondary)
                                .child("Only you and the people listed here can read this conversation."),
                        ),
                )
                .when(room.synced, |r| {
                    r.child(
                        v_flex()
                            .gap(px(8.))
                            .child(title("Also on Slack", p))
                            .child(
                                div()
                                    .text_color(p.secondary)
                                    .child("Messages also appear in your Slack conversation with these participants."),
                            )
                            .when_some(history, |d, url| {
                                d.child(
                                    action("dm-history", "Open earlier history ↗", p)
                                        .on_click(move |_, _, cx| crate::external_link::open(&url, cx)),
                                )
                            }),
                    )
                }),
        )
    }
}
