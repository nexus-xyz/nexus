//! The sidebar panel's frame, which every app that shows the sidebar draws the same way: the organization's row on
//! top, the places under it, the groups' list that scrolls, the cards and bars under the list, and the person's row at
//! the foot. The host fills each part from its own data (the desktop app's Workspace, the browser app); the frame,
//! its sizes and its scroll line are here. Moved from the app's `workspace/sidebar.rs`.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::frost::{GUTTER, INSET};
use nexus_desktop_ui::glass::FloatingGround;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::{assets, tokens};

use crate::rows::ROW_TEXT;
use crate::session_drag::SessionDrag;
use crate::view::Sidebar;

/// What the host puts in the panel, top to bottom. The groups come to [`Panel::render`] as a closure: the list builds
/// them while it records where their moving marks land (`Marks::collect`).
pub struct Panel {
    /// The panel's width: the sidebar's, which the person drags.
    pub width: f32,
    /// The organization's row ([`org_head`], or [`org_plain`] signed out).
    pub org: AnyElement,
    /// The places (New session, Search, Inbox, ...), in the order the host arranged them.
    pub places: Vec<AnyElement>,
    /// Select mode: the places can't be picked, so they step back.
    pub selecting: bool,
    /// Between the places and the list: select mode's head, the find field.
    pub above_list: Vec<AnyElement>,
    /// Between the list and the person: select mode's bar, the status cards.
    pub below_list: Vec<AnyElement>,
    /// The person at the foot ([`person_foot`]).
    pub person: AnyElement,
}

impl Panel {
    pub fn render(self, sb: &Sidebar, palette: Palette, groups: impl FnOnce() -> Vec<AnyElement>) -> AnyElement {
        let scrolled = sb.filter.scroll.offset().y < px(0.);
        let selecting = self.selecting;
        v_flex()
            .w(px(self.width))
            .h_full()
            .child(self.org)
            .child(
                v_flex()
                    .px(px(8.))
                    .gap(px(1.))
                    .children(self.places)
                    // In select mode the places can't be picked: they step back (`sidebar_select.rs`).
                    .when(selecting, |places| places.opacity(0.4)),
            )
            .children(self.above_list)
            .child(
                v_flex()
                    .id("sidebar-groups")
                    .debug_selector(|| "sidebar-groups".into())
                    .track_scroll(&sb.filter.scroll)
                    // A dragged session near the list's edge scrolls it (`drag_edge.rs`).
                    .on_drag_move(sb.on(|sb, event: &DragMoveEvent<SessionDrag>, _, cx| {
                        sb.drag_near_edge(event.event.position, event.bounds, cx);
                    }))
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .mt(px(6.))
                    // Always 1px, clear at rest, so the list does not jump when the line shows.
                    .border_t_1()
                    .border_color(if scrolled { palette.border } else { transparent_black() })
                    .px(px(8.))
                    .pb(px(8.))
                    // Its moving marks are drawn over the sidebar, not in this list (`sidebar_marks.rs`).
                    .children(sb.marks.clone().collect(groups)),
            )
            .children(self.below_list)
            .child(self.person)
            // The pointer on the card holds the session rows (`hold.rs`).
            .relative()
            .child(sb.hold.watch(sb.this()))
            .into_any_element()
    }
}

/// The sidebar's box in the row under the window's head. The host sets its width and puts [`frame_content`] in it; the
/// content keeps its own width and is clipped here, so its text does not rewrap while the sidebar opens or shuts.
pub fn frame() -> Stateful<Div> {
    div()
        .id("sidebar-frame")
        .debug_selector(|| "session-sidebar".into())
        .relative()
        .h_full()
        .flex_none()
        .overflow_hidden()
}

/// What [`frame`] clips, for a panel of `width`: `INSET` in from the window's left and bottom, with a gap to the main
/// pane. The host puts the [`Sidebar`] view in it. The gutters are here, not on the frame: padding on the frame would
/// give it a minimum width even when shut.
pub fn frame_content(width: f32) -> Div {
    div()
        .relative()
        .w(px(width + GUTTER))
        .h_full()
        .pl(px(INSET))
        .pr(px(INSET))
        .pb(px(INSET))
}

/// The sidebar's card, under the rows: from under the window's head to its foot, `INSET` in from its top, left and
/// bottom. The host sets its width and paints it (`frost::panel`).
pub fn card() -> Div {
    div()
        .debug_selector(|| "sidebar-card".into())
        .absolute()
        .top(px(INSET))
        .bottom(px(INSET))
        .left(px(INSET))
}

/// The organization's name under its logo: the name, and "by NEXUS" under it. A build without the wordmark
/// (`assets::WORDMARK_HELD`) and an organization with no logo show the name alone.
pub fn org_label(name: SharedString, has_logo: bool, palette: Palette) -> AnyElement {
    if has_logo && !assets::WORDMARK_HELD {
        v_flex()
            .flex_1()
            .min_w(px(0.))
            .line_height(relative(1.2))
            .child(div().truncate().child(name))
            .child(
                h_flex()
                    .gap(px(3.))
                    .text_size(px(10.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(palette.muted)
                    .child("by")
                    .child(
                        svg()
                            .path(assets::WORDMARK)
                            .w(px(40.))
                            .h(px(7.))
                            .text_color(palette.muted),
                    ),
            )
            .into_any_element()
    } else {
        div().flex_1().min_w(px(0.)).truncate().child(name).into_any_element()
    }
}

/// The organization's row with nothing to switch to (no account): its mark and name.
pub fn org_plain(mark: AnyElement, label: AnyElement) -> AnyElement {
    h_flex()
        .h(px(46.))
        .px(px(16.))
        .gap(px(8.))
        .child(mark)
        .child(label)
        .into_any_element()
}

/// The organization's switcher (`OrgSwitcher` in Nexus UI's `shell.tsx`): its mark, its name and the up-down chevron,
/// filled while its menu is `open`. The host opens the menu on a press.
pub fn org_switcher(mark: AnyElement, label: AnyElement, open: bool, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id("org")
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label("Switch account")
        .aria_expanded(open)
        .flex_1()
        .min_w(px(0.))
        .h(px(36.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .text_size(px(ROW_TEXT))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(open, |row| row.bg(palette.hover))
        .hover(|style| style.bg(palette.hover))
        .child(mark)
        .child(label)
        .child(glyph(Lucide::ChevronsUpDown, palette.icon).size(px(14.)))
}

/// The panel's head around the switcher; the host adds the switcher's menu as a child.
pub fn org_head(switcher: impl IntoElement) -> Div {
    h_flex()
        .relative()
        .pt(px(4.))
        .px(px(8.))
        .pb(px(6.))
        .gap(px(4.))
        .child(switcher)
}

/// The person's row (`PersonRow`): their initials and name, filled while their menu is `open`. The host opens the
/// menu on a press.
pub fn person_row(name: SharedString, open: bool, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id("person")
        .debug_selector(|| "person".into())
        .flex_1()
        .min_w(px(0.))
        .h(px(36.))
        .px(px(6.))
        .gap(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .cursor_pointer()
        .when(open, |row| row.bg(palette.hover))
        .hover(|style| style.bg(palette.hover))
        .child(
            div()
                .size(px(24.))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(palette.selected)
                .text_size(px(10.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(initials(&name)),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(ROW_TEXT))
                .child(name),
        )
}

/// The panel's foot: the person's row and the settings button beside it. The host adds the person's menu.
pub fn person_foot(row: impl IntoElement, settings: impl IntoElement) -> Div {
    div()
        .relative()
        .px(px(8.))
        .pb(px(4.))
        .child(h_flex().h(px(44.)).gap(px(4.)).child(row).child(settings))
}

/// The box of the menu the person's row opens: as wide as the row, in a sidebar of `width`. The host adds its rows.
/// `occlude`: the veil under the menu closes it on mouse down, so a press on a row must not reach it, or the menu goes
/// before the row's click lands.
pub fn person_menu(width: f32, palette: Palette) -> Stateful<Div> {
    v_flex()
        .id("person-menu")
        .debug_selector(|| "person-menu".into())
        .occlude()
        .w(px(width - 16.))
        .p(px(4.))
        .gap(px(1.))
        .rounded(px(tokens::radius::CARD))
        .floating_ground(tokens::radius::CARD, palette.pop, true, &palette)
        .border_1()
        .border_color(palette.border)
        .shadow_lg()
        .text_size(px(13.))
        .text_color(palette.foreground)
}

/// Up to two initials of a name, for the avatars: "Ada Lovelace" is "AL", "nexus-xyz" is "NE".
pub fn initials(name: &str) -> SharedString {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters: String = match words.as_slice() {
        [first, .., last] => first.chars().take(1).chain(last.chars().take(1)).collect(),
        [only] => only.chars().filter(|c| c.is_alphanumeric()).take(2).collect(),
        [] => "?".into(),
    };
    letters.to_uppercase().into()
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn initials_take_the_first_and_last_words() {
        assert_eq!(initials("Ada Lovelace").as_ref(), "AL");
        assert_eq!(initials("nexus-xyz").as_ref(), "NE");
        assert_eq!(initials("").as_ref(), "?");
    }
}
