use super::*;

impl Channels {
    pub(super) fn panel_heading(&self, mode: Mode, layout: Layout, p: Palette, cx: &Context<Self>) -> Div {
        let split = layout.thread > 0.;
        let preview = self.conversations.preview;
        let name = match mode {
            Mode::Unread => "Unread",
            Mode::Threads => "Threads",
            Mode::Search => "Search",
            Mode::People => "New direct message",
            Mode::Profile => "Profile",
        };
        let context = if self.destination.root.is_some() {
            format!("Thread  ·  {}", self.current_name())
        } else {
            self.current_name()
        };
        let mut row = h_flex().size_full().min_w_0().overflow_hidden();
        let base = || h_flex().h_full().min_w_0().gap(px(8.)).px(px(14.));
        let side = || {
            base()
                .flex_none()
                .w(px(layout.thread))
                .border_l_1()
                .border_color(p.control_ring(false))
        };
        let close = || {
            tool("back-to-board", Lucide::X, "Back to chat", p)
                .debug_selector(|| "board-close-panel".into())
                .on_click(cx.listener(|this, _, w, cx| this.change_panel(None, w, cx)))
        };
        if preview && !split {
            return row.child(
                base()
                    .flex_1()
                    .child(
                        tool("activity-return", Lucide::ArrowLeft, format!("Back to {name}"), p)
                            .debug_selector(|| "board-back-to-list".into())
                            .on_click(cx.listener(|this, _, w, cx| this.close_panel_or_preview(w, cx))),
                    )
                    .child(title(context, p).min_w_0())
                    .child(div().flex_1())
                    .child(close()),
            );
        }
        if mode.side() {
            if split {
                row = row.child(base().flex_1().child(title(context, p).min_w_0()));
            }
            let bar = if split { side() } else { base().flex_1() };
            return row.child(bar.child(title(name, p).min_w_0()).child(div().flex_1()).child(close()));
        }
        let mut main = base().flex_1().child(title(name, p).min_w_0()).child(div().flex_1());
        if mode == Mode::Unread && self.unread_count() > 0 {
            main = main.child(
                action("activity-clear", "Mark all as read", p)
                    .debug_selector(|| "board-read-all".into())
                    .on_click(cx.listener(|this, _, _, cx| this.mark_all_read(cx))),
            );
        }
        if mode == Mode::Threads {
            for (drafts, name) in [(false, "All threads"), (true, "Drafts")] {
                main = main.child(
                    action(format!("thread-filter-{drafts}"), name, p)
                        .debug_selector(move || {
                            if drafts {
                                "board-drafts".into()
                            } else {
                                "board-all-threads".into()
                            }
                        })
                        .when(drafts == self.activity.drafts_only, |b| {
                            b.bg(p.selected).text_color(p.strong)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.activity.drafts_only = drafts;
                            this.reconcile_activity(cx);
                            cx.notify();
                        })),
                );
            }
        }
        row.child(main.child(close())).when(split, |r| {
            r.child(
                side().child(title(context, p).min_w_0()).child(div().flex_1()).child(
                    tool("topic-close", Lucide::X, "Close thread", p)
                        .debug_selector(|| "board-close-topic".into())
                        .on_click(cx.listener(|this, _, w, cx| this.close_panel_or_preview(w, cx))),
                ),
            )
        })
    }
}
