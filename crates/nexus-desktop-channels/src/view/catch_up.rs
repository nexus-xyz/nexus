//! One entry per unread conversation or thread, keyed by its real destination.
use super::*;
use crate::{activity::Preview, ui::buttons::focusable};

impl Channels {
    pub(super) fn catch_up(&self, p: Palette, cx: &Context<Self>) -> Div {
        let threads = self.conversations.mode == Some(Mode::Threads);
        let activity = &self.activity;
        let mut body = v_flex().flex_1().min_w_0().h_full().min_h_0().overflow_hidden();
        if let Some(list_state) = activity.list.as_ref().filter(|state| state.item_count() != 0) {
            let view = cx.weak_entity();
            let rows = list(list_state.clone(), move |i, _, cx| {
                view.update(cx, |this, cx| this.catch_up_row(i, threads, p, cx))
                    .ok()
                    .flatten()
                    .unwrap_or_else(div)
                    .into_any_element()
            });
            body = body.child(div().flex_1().min_h_0().child(rows.size_full()));
        } else if !activity.failed && activity.loading.is_none() {
            let (icon, text, hint) = if !threads {
                (
                    Lucide::Check,
                    "All caught up",
                    "New mentions and direct messages will appear here first.",
                )
            } else if activity.drafts_only {
                (
                    Lucide::Pencil,
                    "No reply drafts",
                    "Unsent replies on this computer appear here.",
                )
            } else {
                (
                    Lucide::MessagesSquare,
                    "No recent threads",
                    "Conversations with replies will appear here.",
                )
            };
            body = body.child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .justify_center()
                    .p(px(20.))
                    .gap(px(8.))
                    .child(glyph(icon, p.secondary).size(px(22.)))
                    .child(title(text, p))
                    .child(label(hint, p).max_w_full())
                    .child(
                        action(
                            "activity-back",
                            if activity.drafts_only {
                                "All threads"
                            } else {
                                "Back to chat"
                            },
                            p,
                        )
                        .on_click(cx.listener(|this, _, w, cx| {
                            if this.activity.drafts_only {
                                this.activity.drafts_only = false;
                                this.reconcile_activity(cx);
                                cx.notify();
                            } else {
                                this.change_panel(None, w, cx);
                            }
                        })),
                    ),
            );
        }
        let more = threads && activity.older.is_some() && !activity.drafts_only;
        if activity.loading.is_some() || activity.failed || more {
            let mut footer = h_flex().flex_none().gap(px(8.)).px(px(20.)).py(px(10.));
            if activity.loading.is_some() {
                footer = footer.child(label("Loading conversations…", p));
            } else {
                if activity.failed {
                    footer = footer.child(label("Couldn’t load recent messages.", p).min_w_0());
                }
                footer = footer.child(
                    action(
                        "activity-more",
                        if activity.failed { "Retry" } else { "Load older threads" },
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.load_activity(cx))),
                );
            }
            body = body.child(footer);
        }
        body
    }

    pub(super) fn preview_author<'a>(&'a self, m: &'a Preview) -> &'a str {
        if let Some(s) = &self.session {
            if m.actor == s.actor {
                return "You";
            }
            if let Some(name) = m.actor.strip_prefix("nexus:user:").and_then(|id| s.people.get(id)) {
                return name;
            }
        }
        if m.author.is_empty() {
            "Workspace member"
        } else {
            &m.author
        }
    }

    fn catch_up_row(&self, index: usize, threads: bool, p: Palette, cx: &Context<Self>) -> Option<Div> {
        let to = self.activity.order.get(index)?;
        let path = to.path.as_deref()?;
        let mut row = v_flex().w_full().px(px(16.)).py(px(4.));
        if threads {
            return Some(row.child(self.topic_row(to, path, p, cx)));
        }
        let priority = self.direct_attention(path);
        let previous = index
            .checked_sub(1)
            .and_then(|i| self.activity.order.get(i))
            .and_then(|at| at.path.as_deref());
        if previous.is_none_or(|prior| self.direct_attention(prior) != priority) {
            row = row.child(
                title(if priority { "For you" } else { "Other conversations" }, p)
                    .text_size(px(15.))
                    .px(px(12.))
                    .pt(px(16.))
                    .pb(px(8.)),
            );
        }
        let direct = self.directory.room(path).is_some();
        let preview = self.activity.unread_preview(path);
        let name = self.conversation_name(path);
        let mut open = preview.map_or_else(|| to.clone(), |m| m.destination(path));
        let highlight = preview.map(|m| m.id.clone());
        let mention = preview.is_some_and(|m| m.mention);
        if mention && open.root.is_none() {
            open.root = highlight.clone();
        }
        let action_name = if mention {
            "View mention"
        } else if open.root.is_some() {
            "Open thread"
        } else if direct {
            "Open message"
        } else {
            "Open channel"
        };
        let author = preview.map(|m| self.preview_author(m)).unwrap_or_default();
        let detail = if mention {
            format!("{author} mentioned you")
        } else if direct {
            "Direct message".into()
        } else if open.root.is_some() {
            format!("{author} replied in a thread")
        } else {
            author.to_owned()
        };
        let clear = to.clone();
        let entry = focusable(v_flex().id(format!("unread-{path}")), p)
            .aria_label(format!("{action_name} in {name}"))
            .debug_selector(move || {
                if mention {
                    "board-view-mention".into()
                } else {
                    "board-unread-item".into()
                }
            })
            .w_full()
            .min_w_0()
            .p(px(12.))
            .gap(px(7.))
            .rounded(px(tokens::ROW_RADIUS))
            .cursor_pointer()
            .hover(move |s| s.bg(p.hover))
            .child(
                h_flex()
                    .gap(px(8.))
                    .min_w_0()
                    .child(chat_tab::waiting_dot(p))
                    .child(title(name, p).min_w_0())
                    .when_some(preview, |s, m| s.child(label(short_date(&m.time), p)))
                    .child(div().flex_1())
                    .child(
                        tool(format!("read-{path}"), Lucide::Check, "Mark as read", p)
                            .debug_selector(|| "board-mark-read".into())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.mark_read(&clear, cx);
                            })),
                    ),
            )
            .when_some(preview, |s, m| {
                s.child(
                    div()
                        .w_full()
                        .truncate()
                        .text_color(p.foreground)
                        .child(self.readable(&m.text)),
                )
            })
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(label(detail, p).min_w_0())
                    .child(div().flex_1())
                    .child(label(action_name, p).text_color(p.strong).flex_none()),
            )
            .on_click(cx.listener(move |this, _, w, cx| {
                if this.writing.is_some() {
                    return;
                }
                this.navigate(open.clone(), w, cx);
                if let Some(id) = highlight.as_ref() {
                    this.reveal_message(id.clone());
                }
                cx.notify();
            }));
        Some(row.child(entry))
    }

    fn topic_row(&self, to: &Destination, path: &str, p: Palette, cx: &Context<Self>) -> Stateful<Div> {
        let topic = self.activity.topic(to);
        let at = to.clone();
        let has_draft = self.draft_at(to, cx);
        let name = self.conversation_name(path);
        let active = self.conversations.preview && &self.destination == to;
        let mut row = focusable(
            v_flex().id(format!("topic-{}", to.root.as_deref().unwrap_or_default())),
            p,
        )
        .aria_label(format!("Open thread in {name}"))
        .debug_selector(|| "board-topic".into())
        .w_full()
        .min_w_0()
        .rounded(px(tokens::ROW_RADIUS))
        .p(px(14.))
        .gap(px(8.))
        .cursor_pointer()
        .when(active, |s| s.bg(p.selected))
        .hover(move |s| s.bg(p.hover))
        .on_click(cx.listener(move |this, _, w, cx| this.preview_thread(at.clone(), w, cx)))
        .child(
            h_flex()
                .gap(px(8.))
                .child(title(name, p).min_w_0())
                .when(has_draft, |s| s.child(tag("Draft", p))),
        );
        if let Some(topic) = topic {
            let first = &topic.first;
            let by = self.preview_author(first);
            let full_name = self
                .session
                .as_ref()
                .filter(|s| s.actor == first.actor)
                .map_or(by, |s| s.own_name.as_str());
            row = row
                .child(
                    h_flex()
                        .min_w_0()
                        .gap(px(10.))
                        .child(avatar(full_name, &first.actor, false, 30., p))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(3.))
                                .child(
                                    h_flex()
                                        .gap(px(8.))
                                        .child(title(by.to_owned(), p).min_w_0())
                                        .child(label(short_date(&first.time), p)),
                                )
                                .child(div().w_full().truncate().child(self.readable(&first.text))),
                        ),
                )
                .child(
                    h_flex()
                        .pl(px(40.))
                        .gap(px(10.))
                        .child(
                            label(message::reply_text(topic.replies), p)
                                .text_color(p.strong)
                                .flex_none(),
                        )
                        .when_some(topic.last.as_ref(), |s, m| {
                            s.child(
                                label(format!("{}  {}", self.preview_author(m), self.readable(&m.text)), p).min_w_0(),
                            )
                        }),
                );
        } else {
            row = row.child(label("Resume your reply", p));
        }
        row
    }
}
