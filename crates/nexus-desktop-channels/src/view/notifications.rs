//! Mention alerts are local to the current account on this computer. Mute never changes read marks.
use super::*;
use crate::ui::{
    buttons::focusable,
    menu::{MenuTrigger, menu_box, menu_row},
};

impl Channels {
    pub(super) fn bell(&self, pane: Pane, p: Palette, cx: &Context<Self>) -> Div {
        let thread = pane == Pane::Thread;
        let target = self.target(pane);
        let muted = self.muted(&target);
        let inherited = thread && self.muted(&self.target(Pane::Channel));
        let open = self.unread.menu == Some(pane);
        let (id, help) = if thread {
            ("board-thread-bell", "Thread notifications")
        } else {
            ("board-channel-bell", "Conversation notifications")
        };
        let button = tool(
            id,
            if muted || inherited {
                Lucide::BellOff
            } else {
                Lucide::Bell
            },
            help,
            p,
        )
        .debug_selector(move || id.into())
        .when(open, |s| s.bg(p.selected))
        .aria_expanded(open)
        .menu_trigger(
            open,
            cx,
            move |this| this.unread.menu == Some(pane),
            move |this, _, cx| {
                this.unread.menu = (!open).then_some(pane);
                cx.notify();
            },
        )
        .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
            if matches!(e.keystroke.key.as_str(), "space" | "enter" | "down") {
                this.unread.menu = Some(pane);
                cx.stop_propagation();
                cx.notify();
            }
        }));
        let frame = div().relative().flex_none().child(button);
        if !open {
            return frame;
        }
        let path = target.path.as_deref().unwrap_or_default();
        let direct = self.directory.room(path).is_some();
        let name = if thread {
            "this thread".into()
        } else {
            self.conversation_name(path)
        };
        let mute = if thread {
            "Mute thread"
        } else if direct {
            "Mute conversation"
        } else {
            "Mute channel"
        };
        let mut menu = menu_box("board-notifications", 264., p)
            .debug_selector(|| "board-notification-menu".into())
            .text_size(px(13.))
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.unread.menu = None;
                cx.notify();
            }))
            .child(title(format!("Notifications for {name}"), p).px(px(10.)).py(px(8.)));
        for (value, label, key) in [(false, "Mentions only", "board-mentions"), (true, mute, "board-mute")] {
            let to = target.clone();
            menu = menu.child(
                focusable(menu_row(key, label.into(), None, muted == value, p), p)
                    .aria_label(label)
                    .debug_selector(move || key.into())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unread.menu = None;
                        if this.target(pane) == to {
                            this.set_muted(&to, value, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        let note = if inherited {
            "This conversation is muted. Unmute it to receive mention alerts in this thread."
        } else {
            "Muting turns off mention alerts on this computer. You’ll still see unread dots."
        };
        menu = menu.child(
            div()
                .mx(px(10.))
                .py(px(8.))
                .mt(px(4.))
                .border_t_1()
                .border_color(p.control_ring(false))
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(p.secondary)
                .child(note),
        );
        frame.child(
            div().absolute().top_full().right_0().child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .offset(point(px(0.), px(6.)))
                        .snap_to_window_with_margin(px(8.))
                        .child(menu),
                )
                .with_priority(1),
            ),
        )
    }
}
