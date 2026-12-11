//! The rows Gateway mode adds to the sidebar (`gateway_groups.rs`): the offline line, skeleton rows while the list
//! loads, a group's inline error and its linked folders, a session's "local" tag, the
//! Gateway project's menu and name field, and the hidden projects under "Archived". Each part takes what it shows and
//! the listeners its clicks call; the window builds them (`sidebar.rs`, `chat_rows.rs`). The skeleton rows of a group's
//! cloud sessions are `sidebar_machines.rs`'s.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_dock::menu_box;
use super::glyph;
use super::sidebar::{ROW, ROW_TEXT, menu_row, menu_row_still, small_button};
use crate::code::CodeProject;
use crate::i18n::tr;
use crate::models::projects_mode::ProjectsMode;
use crate::palette::Palette;

/// Why a Gateway write is off while offline.
pub(super) const OFFLINE_REASON: &str = "You're offline. Changes are off until Nexus reconnects.";

/// The project whose name is edited in its row: a Gateway project, or a Code project (`sidebar_groups.rs`).
pub(super) struct ProjectRenaming {
    pub id: String,
    pub input: Entity<InputState>,
    pub _subscription: Subscription,
}

/// A click's listener, as `cx.listener` makes it.
pub(super) type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// A grey bar of a skeleton row.
pub(super) fn bar(width: f32, height: f32, palette: Palette) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(4.))
        .bg(palette.selected)
}

/// The row a quiet line sits in: 12 px text with a 12 px icon.
pub(super) fn quiet(id: impl Into<ElementId>, icon: Lucide, color: Hsla, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id(id)
        .min_h(px(24.))
        .px(px(8.))
        .gap(px(8.))
        .items_center()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(palette.muted)
        .child(glyph(icon, color).size(px(12.)))
}

/// A session on this computer, in a Gateway group: cloud is the default, so only local work is tagged (P-154).
pub(super) fn local_tag(palette: Palette) -> AnyElement {
    h_flex()
        .flex_none()
        .gap(px(4.))
        .items_center()
        .text_size(px(11.))
        .text_color(palette.faint)
        .child(glyph(Lucide::Laptop, palette.faint).size(px(12.)))
        .child(tr("local"))
        .into_any_element()
}

/// "Deleted from Acme" on a folder's row under "On this computer", once its Gateway project left (design A1). Quiet:
/// the notice said it once; the tag keeps saying why the row moved.
pub(super) fn left_tag(text: String, palette: Palette) -> AnyElement {
    h_flex()
        .id("project-left-tag")
        .debug_selector(|| "project-left-tag".into())
        .flex_none()
        .gap(px(4.))
        .items_center()
        .px(px(6.))
        .h(px(18.))
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .text_size(px(11.))
        .text_color(palette.faint)
        .child(glyph(Lucide::CloudOff, palette.faint).size(px(12.)))
        .child(text)
        .into_any_element()
}

/// "Offline · Last updated 10:42" under Projects, while the list is the saved one and the Gateway can't be reached.
pub(super) fn offline_line(mode: &ProjectsMode, palette: Palette) -> Option<AnyElement> {
    if !mode.offline() {
        return None;
    }
    let read_at = mode.gateway_projects()?.read_at_ms;
    Some(
        quiet("projects-offline", Lucide::CloudOff, palette.icon, palette)
            .debug_selector(|| "projects-offline".into())
            .child(crate::models::project_store::offline_line(read_at))
            .into_any_element(),
    )
}

/// Gateway mode before any list: three skeleton project rows, replaced as the list arrives.
pub(super) fn loading(palette: Palette) -> AnyElement {
    v_flex()
        .debug_selector(|| "projects-loading".into())
        .children([104., 72., 88.].into_iter().map(|width| {
            h_flex()
                .h(px(ROW))
                .px(px(8.))
                .gap(px(8.))
                .child(bar(16., 12., palette))
                .child(bar(width, 8., palette))
        }))
        .into_any_element()
}

/// The one line under Gateway project `id` whose write the Gateway refused, with Rename to try again.
pub(super) fn error_line(
    id: &str,
    error: SharedString,
    on_rename: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    palette: Palette,
) -> AnyElement {
    h_flex()
        .id(SharedString::from(format!("project-error-{id}")))
        .debug_selector(|| "project-error".into())
        .items_start()
        .gap(px(8.))
        .pl(px(32.))
        .pr(px(8.))
        .pt(px(2.))
        .pb(px(6.))
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(palette.muted)
        .child(
            div()
                .pt(px(2.5))
                .child(glyph(Lucide::X, palette.status_failed).size(px(12.))),
        )
        .child(
            div().flex_1().min_w(px(0.)).child(error).child(
                div()
                    .id(SharedString::from(format!("project-error-rename-{id}")))
                    .text_color(palette.foreground)
                    .cursor_pointer()
                    .child(tr("Rename"))
                    .on_click(on_rename),
            ),
        )
        .into_any_element()
}

/// A linked folder as its group's first quiet row: the laptop and its path.
pub(super) fn linked_folder(local: &str, path: SharedString, palette: Palette) -> AnyElement {
    h_flex()
        .id(SharedString::from(format!("linked-folder-{local}")))
        .debug_selector(|| "linked-folder".into())
        .h(px(ROW))
        .pl(px(48.))
        .pr(px(8.))
        .gap(px(8.))
        .text_size(px(12.))
        .text_color(palette.faint)
        .child(glyph(Lucide::Laptop, palette.faint).size(px(12.)))
        .child(div().flex_1().min_w(px(0.)).truncate().child(path))
        .into_any_element()
}

/// A project's name in its row, or the field that edits it.
pub(super) fn name(lead: &CodeProject, renaming: Option<&ProjectRenaming>) -> AnyElement {
    match renaming {
        // A click in the field edits it: it never reaches the row, which would fold the project.
        Some(renaming) if renaming.id == lead.id => div()
            .id("project-rename")
            .flex_1()
            .min_w(px(0.))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(Input::new(&renaming.input).appearance(false))
            .into_any_element(),
        _ => div()
            .flex_1()
            .min_w(px(0.))
            .truncate()
            .child(lead.name.clone())
            .into_any_element(),
    }
}

/// Why Delete project… is off for someone who isn't the project's admin.
pub(super) const DELETE_ADMIN_ONLY: &str = "Only a project admin can delete it.";

/// Delete project…, in the danger hue. Off while `offline` or unless `can_delete`, with why in its tooltip.
fn delete_row(offline: bool, can_delete: bool, delete: OnClick, palette: Palette) -> Stateful<Div> {
    let label = tr("Delete project…");
    let off = if offline {
        Some(OFFLINE_REASON)
    } else if !can_delete {
        Some(DELETE_ADMIN_ONLY)
    } else {
        None
    };
    match off {
        Some(why) => {
            super::sidebar::menu_row_with_icon_color("project-delete-gateway", Lucide::Trash, label, palette.icon)
                .debug_selector(|| "project-delete-gateway-off".into())
                .opacity(0.4)
                .cursor_default()
                .tooltip(move |window, cx| Tooltip::new(tr(why)).build(window, cx))
                .on_click(|_, _, cx| cx.stop_propagation())
        }
        None => super::sidebar::menu_row_with_icon_color(
            "project-delete-gateway",
            Lucide::Trash,
            label,
            palette.destructive,
        )
        .debug_selector(|| "project-delete-gateway".into())
        .text_color(palette.destructive)
        .cursor_pointer()
        .hover(|style| super::menu_item_hover(style, palette))
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            delete(event, window, cx);
        }),
    }
}

/// What a Gateway project's menu rows do. Pin and Hide are this computer's; Rename goes to the Gateway.
pub(super) struct MenuActions {
    /// New section: this computer's, so it works offline too (`sidebar_sections.rs`).
    pub new_section: OnClick,
    pub pin: OnClick,
    pub hide: OnClick,
    pub rename: OnClick,
    /// Delete project…: asks first (`gateway_project_delete.rs`).
    pub delete: OnClick,
    /// The person is the project's admin: only an admin can delete it.
    pub can_delete: bool,
    pub close: Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>,
}

/// A Gateway project's menu: Pin, Hide on this computer and Rename, then its cloud parts (`cloud`). Rename and the
/// parts go to the Gateway, so they are off while `offline`, with the reason.
pub(super) fn project_actions(
    lead: &CodeProject,
    offline: bool,
    cloud: Option<AnyElement>,
    actions: MenuActions,
    palette: Palette,
) -> impl IntoElement {
    let MenuActions {
        new_section,
        pin,
        hide,
        rename,
        delete,
        can_delete,
        close,
    } = actions;
    // First, over a line, as in a Code project's menu (board M4).
    let new_section = menu_row("project-new-section", Lucide::ListPlus, tr("New section"), palette)
        .debug_selector(|| "project-new-section".into())
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            new_section(event, window, cx);
        });
    let (pin_icon, pin_label) = if lead.pinned {
        (Lucide::PinOff, tr("Unpin project"))
    } else {
        (Lucide::Pin, tr("Pin project"))
    };
    let pin = menu_row("project-pin", pin_icon, pin_label, palette).on_click(move |event, window, cx| {
        cx.stop_propagation();
        pin(event, window, cx);
    });
    let hide = menu_row("project-hide", Lucide::EyeOff, tr("Hide on this computer"), palette).on_click(
        move |event, window, cx| {
            cx.stop_propagation();
            hide(event, window, cx);
        },
    );
    let rename = if offline {
        menu_row_still("project-rename", Lucide::Pencil, tr("Rename"), palette)
            .opacity(0.4)
            .cursor_default()
            .on_click(|_, _, cx| cx.stop_propagation())
    } else {
        menu_row("project-rename", Lucide::Pencil, tr("Rename"), palette).on_click(move |event, window, cx| {
            cx.stop_propagation();
            rename(event, window, cx);
        })
    };
    // Last, under a line, in the danger hue (design D1). Off offline and for a member, with why.
    let delete = delete_row(offline, can_delete, delete, palette);
    div().absolute().right_0().top(px(ROW)).child(
        deferred(
            anchored()
                .anchor(Anchor::TopRight)
                .offset(point(px(0.), px(2.)))
                .snap_to_window_with_margin(px(8.))
                .child(
                    menu_box(SharedString::from(format!("project-menu-{}", lead.id)), 220., palette)
                        .text_size(px(ROW_TEXT))
                        .on_mouse_down_out(close)
                        .child(new_section)
                        .child(super::code_dock::menu_divider(palette))
                        .child(pin)
                        .child(hide)
                        .child(rename)
                        .children(cloud)
                        .child(super::code_dock::menu_divider(palette))
                        .child(delete),
                ),
        )
        .with_priority(1),
    )
}

/// A Gateway project hidden on this computer, at the top of "Archived", with Show.
pub(super) fn hidden_row(id: &str, name: String, on_show: OnClick, palette: Palette) -> AnyElement {
    h_flex()
        .id(SharedString::from(format!("hidden-project-{id}")))
        .debug_selector(|| "hidden-project".into())
        .h(px(ROW))
        .pl(px(24.))
        .pr(px(8.))
        .gap(px(8.))
        .text_size(px(ROW_TEXT))
        .text_color(palette.secondary)
        .child(glyph(Lucide::Folder, palette.icon))
        .child(div().flex_1().min_w(px(0.)).truncate().child(name))
        .child(
            small_button(
                SharedString::from(format!("hidden-project-show-{id}")),
                Lucide::Eye,
                palette,
            )
            .tooltip(|window, cx| Tooltip::new(tr("Show in the sidebar")).build(window, cx))
            .on_click(move |event, window, cx| {
                cx.stop_propagation();
                on_show(event, window, cx);
            }),
        )
        .into_any_element()
}
