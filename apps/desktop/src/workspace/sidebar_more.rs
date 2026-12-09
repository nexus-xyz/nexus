//! The sidebar's More place, last under Artifacts: a menu of the sidebar's less used tools, so they need no row of
//! their own. Today it holds Find a session, the filter that narrows the list (`sidebar_filter.rs`, also `/`), and New
//! section, a section under all the others with its name to type (`sidebar_sections.rs`). Find only narrows: picking
//! sessions starts from a session's ⋯ menu (Select) or Ctrl-click (`sidebar_select.rs`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_dock::menu_box;
use super::sidebar::{ROW, ROW_TEXT, Sidebar, SidebarEvent, place_row, shortcut_hint};
use super::sidebar_filter::Scope;
use super::{glyph, menu_item_hover};
use crate::i18n::tr;
use crate::palette::Palette;

/// The More menu is open under its row.
#[derive(Default)]
pub(super) struct MoreMenu {
    open: bool,
}

impl MoreMenu {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}

/// A row of the More menu: its icon and label.
fn more_item(id: &'static str, icon: Lucide, label: SharedString, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .debug_selector(move || id.into())
        .h(px(30.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .hover(move |style| menu_item_hover(style, palette))
        .child(glyph(icon, palette.icon).size(px(16.)))
        .child(div().flex_1().truncate().child(label))
}

impl Sidebar {
    /// The More place and, while open, its menu under it.
    pub(super) fn render_more_row(&self, palette: Palette) -> AnyElement {
        let open = self.more.open;
        let menu = open.then(|| {
            let body = menu_box("sidebar-more-menu", crate::tokens::menu::MIN_WIDTH, palette)
                .text_size(px(ROW_TEXT))
                .child(
                    more_item("sidebar-more-find", Lucide::ListFilter, tr("Find a session"), palette)
                        .child(shortcut_hint("/", palette))
                        .on_click(self.on(|sb, _: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            sb.more.open = false;
                            sb.open_filter_scope(Scope::Sidebar, window, cx);
                        })),
                )
                .child(
                    more_item("sidebar-more-new-section", Lucide::ListPlus, tr("New section"), palette).on_click(
                        self.on(|sb, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            sb.more.open = false;
                            cx.notify();
                            cx.emit(SidebarEvent::NewSection);
                        }),
                    ),
                )
                .on_mouse_down_out(self.on(|sb, _: &MouseDownEvent, _, cx| {
                    sb.more.open = false;
                    cx.notify();
                }));
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), px(2.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(body),
            )
            .with_priority(1)
        });
        div()
            .relative()
            .child(
                place_row("sidebar-more", Lucide::Ellipsis, tr("More"), open, palette)
                    // On mouse down, and only while the menu is as it was drawn (`MenuTrigger`): the click that
                    // closed it by landing outside does not open it again.
                    .on_mouse_down(
                        MouseButton::Left,
                        self.on(move |sb, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if sb.more.open == open {
                                sb.more.open = !open;
                                cx.notify();
                            }
                        }),
                    ),
            )
            .children(menu.map(|menu| div().absolute().top(px(ROW)).left_0().child(menu)))
            .into_any_element()
    }

    /// Esc closes the More menu first. Whether it was open.
    pub(super) fn close_more(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.more.open {
            return false;
        }
        self.more.open = false;
        cx.notify();
        true
    }
}
