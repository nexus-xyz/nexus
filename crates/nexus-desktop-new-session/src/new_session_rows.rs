//! The model panel's rows that only New session has: "Auto · any agent" over the agents, and "More models" at the calm
//! panel's foot.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::menu::menu_item_hover;
use nexus_desktop_ui::palette::Palette;

use crate::host::NewSessionHost;
use crate::model_row::digit_badge;

/// "Auto · any agent": one row above the agents, for a new session with two or more agents Auto routes. Checked when
/// the form runs on it.
pub fn render_auto_any_row<H: NewSessionHost>(host: &H, palette: Palette, cx: &mut Context<H>) -> AnyElement {
    let picked = host.form().auto_any;
    h_flex()
        .id("launch-auto-any")
        .debug_selector(|| "launch-auto-any".into())
        .flex_none()
        .w_full()
        .h(px(28.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(13.))
        .hover(|style| menu_item_hover(style, palette))
        .on_click(cx.listener(|this: &mut H, _: &ClickEvent, window, cx| this.pick_any_agent(window, cx)))
        .child(Icon::new(Lucide::Sparkles).size(px(13.)).text_color(palette.icon))
        .child(div().flex_1().min_w(px(0.)).truncate().child("Auto · any agent"))
        .child(digit_badge("0", palette))
        .child(div().w(px(14.)).flex_none().when(picked, |slot| {
            slot.child(Icon::new(Lucide::Check).size(px(13.)).text_color(palette.foreground))
        }))
        .into_any_element()
}

/// "More models", the calm panel's foot, after its `rows`: the cursor is on it and a click browses every model.
pub fn render_more_models_row<H: NewSessionHost>(
    host: &H,
    rows: usize,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    let cursor = host.picker_cursor(cx) == rows;
    h_flex()
        .id("launch-all-models")
        .debug_selector(|| "launch-all-models".into())
        .flex_none()
        .w_full()
        .h(px(28.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(palette.muted)
        .when(cursor, |item| item.bg(palette.menu_hover))
        .when(!cursor, |item| item.hover(|style| style.bg(palette.hover)))
        .on_click(cx.listener(|this: &mut H, _: &ClickEvent, _, cx| this.browse_all_models(cx)))
        .child(Icon::new(Lucide::LayoutGrid).size(px(13.)).text_color(palette.icon))
        .child(div().flex_1().child("More models"))
        .child(Icon::new(Lucide::ChevronRight).size(px(13.)).text_color(palette.faint))
        .into_any_element()
}
