//! Settings' frame: the rows of its list, in the sidebar's place, and the page's title and margins beside it. The window
//! that shows Settings says which rows it has and what a click opens.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::palette::Palette;

use crate::kit;
use crate::map::Dest;

/// Below this window width the page's margins narrow.
pub const NARROW_WIDTH: f32 = 900.;

/// The page's side padding: the settings gutter, or 24px in a narrow window.
pub fn settings_gutter(narrow: bool) -> Pixels {
    px(if narrow { 24. } else { crate::kit::SETTINGS_GUTTER })
}

/// The room between the pane's header and a settings page's title, as above a place's title (`kit::place`).
pub const SETTINGS_TOP: f32 = 28.;

/// A settings page's title, the one large heading on it. Sections and search draw it the same way.
pub fn page_title(title: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .debug_selector(|| "settings-page-title".into())
        .flex_1()
        .min_w(px(0.))
        .truncate()
        .text_size(px(20.))
        .line_height(px(28.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.strong)
        .child(title.into())
}

/// A 16 disc with initials, for you and for an organization without a logo.
pub fn disc(initials: SharedString, palette: Palette) -> Div {
    div()
        .flex()
        .flex_none()
        .size(px(16.))
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(palette.raised)
        .border_1()
        .border_color(palette.foreground.opacity(0.1))
        .text_size(px(8.))
        .line_height(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.strong)
        .child(initials)
}

/// A 16 icon, the size of the nav's rows and controls.
pub fn icon16(name: Lucide, color: Hsla) -> Icon {
    Icon::new(name).size(px(16.)).text_color(color)
}

/// The sub-rows of an open row, on a 1px guide that hangs from the row's icon. Their labels line up with the row's.
pub fn nav_sub_rows(rows: Vec<AnyElement>, palette: Palette) -> Div {
    v_flex()
        .relative()
        .pt(px(SUB_ROWS_TOP))
        .pb(px(SUB_ROWS_BOTTOM))
        // The row's icon is centred 16 from its left edge (6 padding, 2 ring, half of 16).
        .ml(px(15.))
        .pl(px(9.))
        .gap(px(SUB_ROW_GAP))
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(SUB_ROWS_TOP + 4.))
                .bottom(px(SUB_ROWS_BOTTOM + 4.))
                .w(px(1.))
                .bg(palette.border),
        )
        .children(rows)
}

const SUB_ROW_HEIGHT: f32 = 28.;
const SUB_ROW_GAP: f32 = 1.;
const SUB_ROWS_TOP: f32 = 2.;
const SUB_ROWS_BOTTOM: f32 = 4.;

/// The unfolded height of `count` sub-rows, which their fold eases to and from.
pub fn nav_sub_rows_height(count: usize) -> f32 {
    let count = count as f32;
    SUB_ROWS_TOP + count * SUB_ROW_HEIGHT + (count - 1.).max(0.) * SUB_ROW_GAP + SUB_ROWS_BOTTOM
}

/// A sub-row of the nav: 28 high, no icon. The open one takes the selected fill and the strong colour; the others
/// are muted until hovered. `cursor` draws the keyboard's ring, as on a row.
pub fn nav_sub_row(
    id: SharedString,
    label: &'static str,
    picked: bool,
    cursor: bool,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .flex_none()
        .h(px(SUB_ROW_HEIGHT))
        .px(px(6.))
        .rounded(px(6.))
        .text_size(px(13.))
        .cursor_pointer()
        .border_2()
        .border_color(if cursor {
            palette.foreground.opacity(0.35)
        } else {
            transparent_black()
        })
        .when(picked, |row| row.bg(palette.selected).text_color(palette.strong))
        .when(!picked, |row| {
            row.text_color(palette.secondary)
                .hover(|style| style.bg(palette.hover).text_color(palette.strong))
        })
        .child(div().flex_1().min_w(px(0.)).truncate().child(label))
}

/// A row of the nav: 30 high, a 16 icon, the label in the text colour; picked takes the selected
/// fill. `cursor` draws the keyboard's 2px ring, inside the row so nothing moves.
pub fn nav_row(
    id: SharedString,
    icon: Lucide,
    label: impl Into<SharedString>,
    picked: bool,
    cursor: bool,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(px(nexus_desktop_ui::tokens::ROW_HEIGHT))
        .px(px(6.))
        .gap(px(8.))
        .rounded(px(nexus_desktop_ui::tokens::ROW_RADIUS))
        .text_size(px(13.))
        .text_color(palette.strong)
        .cursor_pointer()
        .border_2()
        .border_color(if cursor {
            palette.foreground.opacity(0.35)
        } else {
            transparent_black()
        })
        .when(picked, |row| row.bg(palette.selected))
        .when(!picked, |row| row.hover(|style| style.bg(palette.hover)))
        .child(icon16(icon, if picked { palette.strong } else { palette.icon }))
        .child(div().flex_1().min_w(px(0.)).truncate().child(label.into()))
}

/// The head's way out: "Back to app". The window adds what a click does.
pub fn back(palette: Palette) -> Stateful<Div> {
    h_flex()
        .id("settings-back")
        .tab_index(0)
        .border_2()
        .border_color(transparent_black())
        .focus_visible(|style| style.border_color(palette.foreground.opacity(0.35)))
        .h(px(28.))
        .pl(px(6.))
        .pr(px(8.))
        .gap(px(6.))
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(palette.strong)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
        .child(icon16(Lucide::ArrowLeft, palette.icon))
        .child("Back to app")
}

/// The search field over the list. On the sidebar's fill the hover fill would vanish, so it keeps a raised fill and a
/// ring inside its edge.
pub fn search_box(query: &Entity<InputState>, palette: Palette) -> Stateful<Div> {
    h_flex()
        .id("settings-search")
        .mt(px(4.))
        .h(px(32.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(6.))
        .bg(palette.raised)
        .border_1()
        .border_color(palette.border.opacity(0.7))
        .text_size(px(13.))
        .child(icon16(Lucide::Search, palette.icon))
        .child(div().flex_1().min_w(px(0.)).child(Input::new(query).appearance(false)))
        .child(div().text_size(px(12.)).text_color(palette.faint).child("/"))
}

/// The list in the sidebar's place: `back` with its key, the search field, then `rows`, which scroll under a fade of
/// `ground`, the fill the list lies on. The window sets its width.
pub fn nav(
    back: Stateful<Div>,
    search: Option<Stateful<Div>>,
    rows: Stateful<Div>,
    ground: Hsla,
    palette: Palette,
) -> Div {
    let head = h_flex()
        .h(px(44.))
        .px(px(2.))
        .gap(px(2.))
        .child(back)
        .child(div().flex_1())
        .child(
            div()
                .pr(px(6.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .child("Esc"),
        );
    v_flex()
        .h_full()
        .child(div().px(px(8.)).child(head).children(search).pb(px(12.)))
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .child(rows.size_full().overflow_y_scroll().px(px(8.)).pb(px(24.)))
                // A 16px fade at the foot, so a list taller than the window reads as one that scrolls.
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(px(16.))
                        .bg(linear_gradient(
                            0.,
                            linear_color_stop(ground, 0.),
                            linear_color_stop(ground.opacity(0.), 1.),
                        )),
                ),
        )
}

/// A part's label in the list: a 16 lead, its name, and `right` at its end.
pub fn part_label(lead: AnyElement, name: SharedString, right: SharedString, palette: Palette) -> Div {
    h_flex()
        .h(px(28.))
        .px(px(8.))
        .gap(px(8.))
        .text_size(px(12.))
        .line_height(px(16.))
        .text_color(palette.faint)
        .child(h_flex().flex_none().size(px(16.)).justify_center().child(lead))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .child(right)
}

/// The page beside the list: it scrolls, with the page's margins. The window adds what a scroll does, and the column.
pub fn page(narrow: bool) -> Stateful<Div> {
    div()
        .id("settings")
        .debug_selector(|| "settings".into())
        .h_full()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .px(settings_gutter(narrow))
        .pt(px(SETTINGS_TOP))
        .pb(px(64.))
}

/// The person's role in the organization, beside its name.
pub fn role_label(role: &str) -> &'static str {
    match role {
        "owner" => "Owner",
        "admin" => "Admin",
        "member" => "Member",
        _ => "",
    }
}

/// A row's icon in the list.
pub fn dest_icon(dest: Dest) -> Lucide {
    match dest {
        Dest::Account => Lucide::CircleUser,
        Dest::Assistant => Lucide::BotMessageSquare,
        Dest::Preferences => Lucide::SlidersHorizontal,
        Dest::Computer => Lucide::Laptop,
        Dest::CloudMachines | Dest::CloudPolicy => Lucide::Cloud,
        Dest::Installed => Lucide::Blocks,
        Dest::KeepAwake => Lucide::Clock,
        Dest::Schedules => Lucide::AlarmClock,
        Dest::Privacy => Lucide::Lock,
        Dest::Subscriptions => Lucide::Bot,
        Dest::ApiKeys => Lucide::KeyRound,
        Dest::Developer => Lucide::Blocks,
        Dest::LocalProviders => Lucide::KeyRound,
        Dest::Devices => Lucide::Smartphone,
        // Connections: the person's own accounts. Integrations: the organization's rules for them.
        Dest::Integrations => Lucide::Plug,
        Dest::ConnectorRules => Lucide::Blocks,
        Dest::Referrals => Lucide::Gift,
        Dest::General => Lucide::Building2,
        Dest::Members | Dest::Teams => Lucide::Users,
        Dest::Policy | Dest::Providers => Lucide::ShieldCheck,
        Dest::Usage | Dest::Budgets => Lucide::ChartColumn,
        Dest::Billing => Lucide::Wallet,
        Dest::Repositories => Lucide::FolderGit2,
        Dest::Audit => Lucide::ScrollText,
        Dest::Skills => Lucide::Sparkles,
        Dest::Slack => Lucide::MessageSquare,
        Dest::Design => Lucide::Eye,
        Dest::Data => Lucide::Archive,
    }
}

/// A setting a search found: its name over where it is. `locked`: it needs a sign-in. `away`: it opens in the browser.
pub fn hit_row(
    ix: usize,
    label: &'static str,
    crumbs: String,
    picked: bool,
    locked: bool,
    away: bool,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(SharedString::from(format!("settings-hit-{ix}")))
        .min_h(px(40.))
        .px(px(8.))
        .py(px(4.))
        .gap(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .when(picked, |row| row.bg(palette.selected))
        .hover(|style| style.bg(palette.hover))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .child(div().text_size(px(13.)).text_color(palette.strong).child(label))
                .child(div().text_size(px(11.)).text_color(palette.faint).child(crumbs)),
        )
        .when(locked, |row| row.child(kit::requires_sign_in(palette)))
        .when(away, |row| row.child(glyph(Lucide::ArrowUpRight, palette.faint)))
}
