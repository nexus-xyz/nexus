//! A compact reference stays visible while the thread scrolls. Expand it in the list
//! to read a long original, open an attachment, or use its message actions.
use super::*;
use crate::ui::buttons::focusable;

impl Channels {
    pub(super) fn condensed(&self, compact: bool) -> bool {
        compact
            && self.thread.len() > 3
            && !self.show_all_replies
            && !self.origin_expanded
            && self.conversations.matched.is_none()
            && self.local_posts(Pane::Thread).is_empty()
    }

    pub(super) fn thread_context(&self, root: &Message, compact: bool, p: Palette, cx: &Context<Self>) -> Div {
        let expanded = self.origin_expanded;
        let matched = self.conversations.matched.as_ref() == Some(&root.id);
        let source = if root.deleted {
            "Message deleted".into()
        } else if root.text.trim().is_empty() {
            root.attachments
                .first()
                .map_or_else(|| "Original message".into(), |a| a.name.clone())
        } else {
            self.readable(&root.text)
                .split_whitespace()
                .take(40)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let name = self.author_name(root);
        let count = self
            .activity
            .topic(&self.destination)
            .map_or(self.thread.len().saturating_sub(1) as u64, |topic| topic.replies);
        let intro = focusable(h_flex().id("thread-original"), p)
            .debug_selector(|| "board-thread-original".into())
            .aria_label(if expanded {
                "Collapse original message"
            } else {
                "Read original message"
            })
            .aria_expanded(expanded)
            .cursor_pointer()
            .min_w_0()
            .w_full()
            .px(px(14.))
            .py(px(if compact { 6. } else { 12. }))
            .gap(px(10.))
            .when(matched, |s| s.bg(p.selected))
            .hover(move |s| s.bg(p.hover))
            .map(|s| {
                if let Some((image, _, _)) = root
                    .attachments
                    .iter()
                    .find_map(|a| self.previews.get(&a.id))
                    .filter(|_| !root.deleted)
                {
                    s.child(
                        img(image.clone())
                            .size(px(36.))
                            .object_fit(ObjectFit::Contain)
                            .rounded(px(tokens::ROW_RADIUS))
                            .flex_none(),
                    )
                } else {
                    s.child(avatar(name, &root.by.actor, is_bot(root), 30., p))
                }
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap(px(7.))
                            .child(title(name.to_owned(), p).min_w_0().text_size(px(13.5)))
                            .child(label(short_date(&root.created_at), p).flex_none()),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_color(p.text_2())
                            .text_size(px(13.))
                            .child(source),
                    ),
            )
            .child(
                glyph(
                    if expanded {
                        Lucide::ChevronDown
                    } else {
                        Lucide::ChevronRight
                    },
                    p.icon,
                )
                .size(px(15.))
                .flex_none(),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.origin_expanded = !this.origin_expanded;
                if this.replies.item_count() != 0 {
                    this.replies.remeasure_items(0..1);
                    if this.origin_expanded {
                        this.replies.scroll_to_reveal_item(0);
                    }
                }
                cx.notify();
            }));
        let older = self.thread.len().saturating_sub(3);
        let condensed = self.condensed(compact);
        v_flex().flex_none().w_full().min_w_0().child(intro).child(
            h_flex()
                .px(px(14.))
                .pb(px(5.))
                .gap(px(10.))
                .min_w_0()
                .when(condensed, |r| {
                    r.child(
                        action(
                            "earlier-replies",
                            format!(
                                "Show {} earlier {}",
                                older,
                                if older == 1 { "reply" } else { "replies" }
                            ),
                            p,
                        )
                        .debug_selector(|| "board-earlier".into())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_all_replies = true;
                            this.replies.scroll_to_reveal_item(1);
                            cx.notify();
                        })),
                    )
                })
                .when(!condensed, |r| {
                    r.child(label(message::reply_text(count), p).flex_none())
                })
                .child(horizontal(p)),
        )
    }
}
