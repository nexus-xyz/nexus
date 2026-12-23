//! An address of a page this app does not have. It keeps the address and says so, with the chats still in the list.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, div};
use nexus_desktop_ui::palette::Palette;

use crate::app::{NexusWeb, button};

pub(crate) const NOT_AVAILABLE: &str = "This page is not available here";
pub(crate) const NOT_AVAILABLE_TEXT: &str = "Your sessions are in the list.";

impl NexusWeb {
    /// Shows that `page` is not in this app, with no change to the address.
    pub(crate) fn want_elsewhere(&mut self, page: String, cx: &mut Context<Self>) {
        self.uncover_chat();
        self.shell.close_menus();
        self.list_open = false;
        self.elsewhere = Some(page);
        cx.notify();
    }

    pub(crate) fn render_elsewhere(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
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
