//! The organization's pages beside the chats: Usage (`usage.rs`), and any page this app does not have, which keeps its
//! address and says so.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, div};
use nexus_desktop_ui::palette::Palette;

use crate::app::{NexusWeb, button};

pub(crate) const NOT_AVAILABLE: &str = "This page is not available here";
pub(crate) const NOT_AVAILABLE_TEXT: &str = "Your sessions are in the list.";

impl NexusWeb {
    /// Shows `page`, or that it is not in this app, with no change to the address.
    pub(crate) fn want_elsewhere(&mut self, page: String, cx: &mut Context<Self>) {
        self.uncover_chat();
        self.shell.close_menus();
        self.list_open = false;
        self.want_usage(&page, cx);
        self.elsewhere = Some(page);
        cx.notify();
    }

    /// The page is no longer on screen, and what it read goes with it. False: there was none.
    pub(crate) fn leave_elsewhere(&mut self) -> bool {
        self.usage.close();
        self.elsewhere.take().is_some()
    }

    pub(crate) fn render_elsewhere(&self, narrow: bool, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        if let Some(usage) = &self.usage.shown {
            return self.render_usage(usage, narrow, palette, cx);
        }
        div()
            .debug_selector(|| "elsewhere".into())
            .size_full()
            .pt_24()
            .px_4()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .text_center()
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(NOT_AVAILABLE))
            .child(div().text_color(palette.muted).child(NOT_AVAILABLE_TEXT))
            .child(
                button("elsewhere-new-chat", "New session", true, palette)
                    .on_click(cx.listener(|this, _, window, cx| this.new_chat(window, cx))),
            )
            .into_any_element()
    }
}
