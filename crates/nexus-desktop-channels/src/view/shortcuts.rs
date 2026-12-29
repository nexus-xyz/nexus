use super::*;
use crate::outbox::Delivery;

pub(super) const DIRECT_HEIGHT: f32 = 50.;

impl Channels {
    pub(super) fn shortcuts(&self, p: Palette, cx: &Context<Self>) -> Div {
        let count = self.unread_count();
        let mut block = v_flex().flex_none().min_w_0().gap(px(2.)).pb(px(10.));
        for (mode, id, name, icon) in [
            (Mode::Search, "board-find", "Search messages", Lucide::Search),
            (Mode::Unread, "board-unread", "Unread", Lucide::Inbox),
            (Mode::Threads, "board-threads", "Threads", Lucide::MessagesSquare),
        ] {
            let active = self.visible(cx) && self.conversations.mode == Some(mode);
            let find = mode == Mode::Search;
            let row = nav_row(id, name, p)
                .debug_selector(move || id.into())
                .when(active, |s| {
                    s.bg(p.selected).text_color(p.strong).font_weight(FontWeight::MEDIUM)
                })
                .when(find, |s| {
                    s.h(px(32.)).mb(px(6.)).border_1().border_color(p.control_ring(false))
                })
                .child(glyph(icon, p.secondary).size(px(16.)).flex_none())
                .child(nav_label(name))
                .when(find, |s| {
                    s.child(label(if cx.platform_info().is_mac() { "⌘F" } else { "Ctrl F" }, p).flex_none())
                })
                .when(mode == Mode::Unread && count != 0, |s| {
                    s.child(
                        label(count.to_string(), p)
                            .flex_none()
                            .text_color(p.strong)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                })
                .when(mode == Mode::Unread, |s| {
                    s.child(
                        tool(
                            "unread-only",
                            Lucide::ListFilter,
                            if self.activity.unread_only {
                                "Show all chats"
                            } else {
                                "Show only unread chats"
                            },
                            p,
                        )
                        .debug_selector(|| "board-unread-filter".into())
                        .when(self.activity.unread_only, |f| f.bg(p.selected))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.activity.unread_only = !this.activity.unread_only;
                            cx.notify();
                        })),
                    )
                })
                .on_click(cx.listener(move |this, _, w, cx| {
                    cx.emit(Leave::Show);
                    this.change_panel(Some(mode), w, cx);
                }));
            block = block.child(row);
        }
        block
    }

    pub(super) fn direct_label(&self, name: String, to: &Destination, p: Palette) -> Div {
        let latest = to.path.as_ref().and_then(|path| self.activity.latest.get(path));
        let pending = self.outbox.at(to);
        let post = pending
            .iter()
            .rev()
            .find(|post| matches!(post.delivery, Delivery::Failed(_)))
            .or_else(|| pending.last());
        let mut failed = false;
        let (time, text) = if let Some(post) = post {
            let m = &post.message;
            let detail = m
                .attachments
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| self.readable(&m.text));
            failed = matches!(post.delivery, Delivery::Failed(_));
            let state = if failed { "Not sent" } else { "Sending…" };
            (short_date(&m.created_at), format!("{state} · {detail}"))
        } else if let Some(m) = latest {
            let text = self.readable(&m.text);
            let who = self.preview_author(m);
            let prefix = if self.session.as_ref().is_some_and(|s| s.actor == m.actor)
                || to
                    .path
                    .as_deref()
                    .and_then(|path| self.directory.room(path))
                    .is_some_and(|room| room.members.len() > 2)
            {
                format!("{who}: ")
            } else {
                String::new()
            };
            (short_date(&m.time), format!("{prefix}{text}"))
        } else {
            (String::new(), String::new())
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(1.))
            .child(
                h_flex()
                    .min_w_0()
                    .gap(px(4.))
                    .child(nav_label(name))
                    .when(!time.is_empty(), |d| {
                        d.child(label(time, p).flex_none().text_size(px(11.)))
                    }),
            )
            .when(!text.is_empty(), |row| {
                row.child(
                    label(text, p)
                        .w_full()
                        .font_weight(FontWeight::NORMAL)
                        .when(failed, |l| l.text_color(p.destructive)),
                )
            })
    }
}
