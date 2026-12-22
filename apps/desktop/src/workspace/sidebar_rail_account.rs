//! The person at the foot of the new design's rail (`sidebar_rail.rs`), and the menu their picture opens. The
//! organization decides what every tab shows, so its switcher is here and not over one tab's list: the picture wears
//! the active organization's mark, and the menu lists the organizations over the person's own rows. The rows and the
//! rest of the menu are the ones the classic sidebar draws (`org_menu.rs`, `render_person_menu`).

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::i18n::tr;
use crate::palette::Palette;
use crate::ui::buttons::focusable;
use crate::ui::tooltip::Tip as _;
use crate::workspace::account_states::key_of;
use crate::workspace::org_menu::Org;
use crate::workspace::overlay::{Overlay, OverlaySlot};
use crate::workspace::{View, Workspace, initials};

/// The picture's side.
const AVATAR: f32 = 28.;
/// The organization's mark on the picture's corner, its ring included.
const BADGE: f32 = 18.;
const RING: f32 = 2.;
/// An organization's row, its gap included (`org_menu::org_row`).
const ORG_ROW: f32 = 41.;
/// Rows the list shows before it scrolls: half a row says there is more.
const ORGS_SHOWN: f32 = 5.5;
/// What the rest of the menu and the window's margins take of its height.
const REST: f32 = 370.;

/// The picture and its menu.
pub(super) fn foot(
    ws: &Workspace,
    palette: Palette,
    window: &Window,
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    let height = f32::from(window.viewport_size().height);
    let name = person_name(ws, cx);
    let open = ws.overlay.person_menu();
    let account = ws.account_gateway().is_some() && ws.org_scope.account(cx).is_some();
    let badge = account.then(|| badge(ws, palette, cx)).flatten();
    let spoken = if account {
        SharedString::from(format!("{name}, {}", ws.org_mark(palette, cx).0))
    } else {
        name.clone()
    };
    let picture = focusable(div().id("rail-person"), palette)
        .debug_selector(|| "rail-person".into())
        .role(gpui_kit::accesskit::Role::Button)
        .aria_expanded(open)
        .relative()
        .size(px(AVATAR))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.selected)
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .map(|picture| {
            if open {
                picture.aria_label(spoken)
            } else {
                picture.tip_icon(spoken)
            }
        })
        .on_click(cx.listener(|this, _, _, cx| toggle(this, cx)))
        .child(initials(&name))
        .children(badge);
    div()
        .relative()
        .child(picture)
        // Over the picture, as the classic person row opens it.
        .when_some(crate::motion::presence("person-menu", open, cx), |foot, phase| {
            let orgs = account.then(|| orgs(ws, height, palette, cx));
            let menu = phase.menu("person-menu", 4., ws.render_person_menu(orgs, palette, cx));
            foot.child(
                div().absolute().top_0().left_0().child(
                    deferred(
                        anchored()
                            .anchor(Anchor::BottomLeft)
                            .offset(point(px(0.), px(-8.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(menu),
                    )
                    .with_priority(1),
                ),
            )
        })
}

/// Open the menu and read the organizations again, or close it. The picture and the switcher's shortcut do this.
fn toggle(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    ws.toggle_overlay(Overlay::PersonMenu);
    if ws.overlay.person_menu() && ws.account_gateway().is_some() {
        // The rows show from the last read at once; the active one is in sight however long the list is.
        let at = listed(ws, cx).0.iter().position(|org| org.current).unwrap_or(0);
        ws.accounts.orgs_scroll.scroll_to_item(at);
        ws.load_orgs(cx);
        ws.poll_accounts_soon(cx);
    }
    cx.notify();
}

/// The switcher's shortcut: the menu on the picture, or where no picture is drawn (Settings, a closed sidebar), the
/// palette's list of organizations.
pub(in crate::workspace) fn switch(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if ws.sidebar.open && !ws.ide_active() && !matches!(ws.view, View::Settings(_)) {
        toggle(ws, cx);
    } else {
        ws.open_palette_with("@", window, cx);
    }
}

fn person_name(ws: &Workspace, cx: &App) -> SharedString {
    match ws.org_scope.account(cx) {
        Some(account) => account.name.clone().into(),
        None if ws.is_local() => "Not signed in".into(),
        // The account is on its way: a launch, or a switch to another organization.
        None => "You".into(),
    }
}

/// The active organization's mark on the picture's corner: its logo, or the first letter of its name. The person's
/// own account wears none, so the mark always means "you are working in a company".
fn badge(ws: &Workspace, palette: Palette, cx: &App) -> Option<AnyElement> {
    let account = ws.org_scope.account(cx)?;
    if account.personal {
        return None;
    }
    let inner = BADGE - 2. * RING;
    let radius = px(crate::tokens::radius::INLINE);
    let mark = match &account.org_logo {
        Some(url) => crate::workspace::logo::logo(url.clone(), inner)
            .rounded(radius)
            .bg(white())
            .into_any_element(),
        None => div()
            .size(px(inner))
            .rounded(radius)
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.primary)
            .text_color(palette.primary_foreground)
            .text_size(px(9.))
            .line_height(px(inner))
            .font_weight(FontWeight::BOLD)
            .child(SharedString::from(
                nexus_desktop_sidebar::rail::letter(&account.org_name)
                    .unwrap_or('?')
                    .to_string(),
            ))
            .into_any_element(),
    };
    Some(
        div()
            .debug_selector(|| "rail-person-org".into())
            .absolute()
            .right(px(-8.))
            .bottom(px(-8.))
            .size(px(BADGE))
            .rounded(px(crate::tokens::radius::CONTROL))
            .flex()
            .items_center()
            .justify_center()
            // The ring is the sidebar's own ground, solid, so the mark reads apart from the picture on any glass.
            .bg(palette.solid().sidebar)
            .child(mark)
            .into_any_element(),
    )
}

/// The organizations the menu lists, and whether that is the whole list. Until the list is read, or when the last read
/// is another person's, only the active one shows.
fn listed(ws: &Workspace, cx: &App) -> (Vec<Org>, bool) {
    let Some(account) = ws.org_scope.account(cx) else {
        return (Vec::new(), false);
    };
    rows_of(&ws.accounts.orgs, account)
}

fn rows_of(read: &[Org], account: &crate::gateway::Account) -> (Vec<Org>, bool) {
    let here = |org: &Org| account.org_id.as_deref() == Some(org.id.as_str()) || key_of(org) == account.org;
    if read.iter().any(here) {
        // The read may be older than the last switch.
        let orgs = read.iter().map(|org| Org {
            current: here(org),
            ..org.clone()
        });
        return (orgs.collect(), true);
    }
    let active = Org {
        id: account.org_id.clone().unwrap_or_else(|| account.org.clone()),
        slug: Some(account.org.clone()),
        name: account.org_name.clone(),
        personal: account.personal,
        current: true,
        logo: account.org_logo.clone(),
        role: Some(account.role.clone()).filter(|role| !role.is_empty()),
        provider_org_id: None,
    };
    (vec![active], false)
}

/// The list's tallest: five rows and a half, fewer in a short window so the menu keeps its other rows in sight, and
/// never under a row and a half.
fn orgs_height(window: f32) -> f32 {
    (window - REST).clamp(ORG_ROW * 1.5, ORG_ROW * ORGS_SHOWN)
}

/// The organizations, over the person's own rows: one click switches.
fn orgs(ws: &Workspace, window: f32, palette: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let (orgs, read) = listed(ws, cx);
    let rows: Vec<AnyElement> = orgs
        .iter()
        .enumerate()
        .map(|(index, org)| focusable(ws.org_row(index, org, palette, cx), palette).into_any_element())
        .collect();
    let switching = crate::managed::policy().allow_organization_switching;
    let line = match (&ws.accounts.orgs_error, read) {
        (Some(error), _) => Some(error.clone()),
        (None, false) => Some(tr("Loading organizations…")),
        (None, true) if !switching => Some(format!("{}.", crate::managed::SET_BY_ORG).into()),
        (None, true) => None,
    };
    v_flex()
        .gap(px(1.))
        .child(
            v_flex()
                .id("rail-orgs")
                .debug_selector(|| "rail-orgs".into())
                .max_h(px(orgs_height(window)))
                .overflow_y_scroll()
                .track_scroll(&ws.accounts.orgs_scroll)
                .gap(px(1.))
                .children(rows),
        )
        .children(line.map(|line| {
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(line)
        }))
        .when(switching, |menu| {
            // New and Join open the same page on the web, so the menu has one row for both.
            // The room over it keeps a list cut at half a row apart from it.
            menu.child(div().pt(px(4.)).child(focusable(
                ws.select_org_row("rail-org-add", Lucide::Plus, tr("Add an organization"), palette, cx),
                palette,
            )))
        })
        .child(crate::workspace::org_menu::menu_hairline(palette))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{ORG_ROW, orgs_height, rows_of};
    use crate::workspace::org_menu::ordered_orgs;
    use serde_json::json;

    fn account(org: &str) -> crate::gateway::Account {
        crate::gateway::Account::from_json(&json!({
            "tenant": {"id": org, "slug": org, "name": "Acme", "kind": "company"},
            "user": {"id": "ada", "name": "Ada", "email": "ada@example.test"},
            "role": "member"
        }))
        .expect("an account")
    }

    #[test]
    fn the_active_organization_is_the_accounts_not_an_older_reads() {
        let read = ordered_orgs(&json!({"orgs": [
            {"id": "acme", "slug": "acme", "name": "Acme", "kind": "company", "current": false},
            {"id": "beta", "slug": "beta", "name": "Beta", "kind": "company", "current": true},
        ]}));
        let (orgs, whole) = rows_of(&read, &account("acme"));
        let current: Vec<_> = orgs
            .iter()
            .filter(|org| org.current)
            .map(|org| org.id.as_str())
            .collect();
        assert!(whole);
        assert_eq!(current, ["acme"]);

        // Another person's list, or none yet: only where the person is, never the other's organizations.
        for read in [read, Vec::new()] {
            let (orgs, whole) = rows_of(&read, &account("other"));
            assert!(!whole);
            assert_eq!(orgs.len(), 1);
            assert!(orgs[0].current && orgs[0].id == "other");
        }
    }

    #[test]
    fn a_short_window_keeps_the_rest_of_the_menu_and_a_row_to_pick() {
        assert_eq!(orgs_height(1200.), ORG_ROW * 5.5);
        assert_eq!(orgs_height(500.), 130.);
        assert_eq!(orgs_height(200.), ORG_ROW * 1.5);
    }
}
