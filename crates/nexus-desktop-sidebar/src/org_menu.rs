//! The organization switcher's menu (`org-switcher.tsx` in Nexus UI), as every app that shows the sidebar draws it:
//! "Your accounts", Personal first ("Just you"), a hairline, then each company by name with its slug and your role, a
//! check on the one on screen, then the rows at its foot. The app reads the list and says what a press on a row does.
//! Moved from Desktop's `workspace/org_menu.rs`.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::glyph;
use nexus_desktop_ui::logo::logo;
use nexus_desktop_ui::menu::{menu_box, menu_item_hover};
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::tokens;
use serde_json::Value;

use crate::panel::initials;

/// One organization of `GET /v1/orgs`.
#[derive(Debug, Clone, PartialEq)]
pub struct Org {
    pub id: String,
    pub slug: Option<String>,
    pub name: String,
    pub personal: bool,
    pub current: bool,
    pub logo: Option<String>,
    /// Your role there (`owner`, `admin`, `member`), when Gateway says.
    pub role: Option<String>,
    /// Its organization's id at the sign-in provider: Nexus UI's URL segment when it has no slug.
    pub provider_org_id: Option<String>,
}

impl Org {
    /// Its segment in Nexus UI's URLs (`orgSegment`): the slug, else its id at the sign-in provider, else its id.
    pub fn segment(&self) -> &str {
        self.slug
            .as_deref()
            .or(self.provider_org_id.as_deref())
            .unwrap_or(&self.id)
    }

    /// The row's second line, as the web's: "Just you" for Personal, else the segment and your role ("acme · admin").
    pub fn meta(&self) -> String {
        if self.personal {
            return "Just you".into();
        }
        match &self.role {
            Some(role) => format!("{} · {role}", self.segment()),
            None => self.segment().to_string(),
        }
    }

    /// A row of the answer. None: it has no id.
    pub fn from_json(org: &Value) -> Option<Org> {
        let text = |name: &str| {
            org.get(name)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(String::from)
        };
        Some(Org {
            id: text("id")?,
            slug: text("slug"),
            name: text("name").unwrap_or_else(|| "Organization".into()),
            personal: text("kind").as_deref() == Some("personal"),
            current: org.get("current").and_then(Value::as_bool).unwrap_or(false),
            logo: text("imageUrl"),
            role: text("role"),
            // Gateway sends this field under the provider's own name only.
            provider_org_id: text("clerkOrgId"),
        })
    }
}

/// The organizations of a `GET /v1/orgs` answer that `keep` lets through, in the menu's order: Personal first, then the
/// companies by name (`orderOrgs`).
pub fn ordered(answer: &Value, keep: impl Fn(&Value) -> bool) -> Vec<Org> {
    let listed = answer.get("orgs").and_then(Value::as_array).into_iter().flatten();
    let mut orgs: Vec<Org> = listed.filter(|org| keep(org)).filter_map(Org::from_json).collect();
    orgs.sort_by(|a, b| {
        b.personal
            .cmp(&a.personal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    orgs
}

/// What the switcher's menu holds while it is open.
pub enum OrgMenu {
    Loading,
    Ready(Vec<Org>),
    Failed(SharedString),
}

/// The open menu's box: its title, then `menu` with a row from `row` for each account, `note` under them (why there is
/// no other), and the rows at its `foot`. The app closes it.
pub fn org_menu(
    menu: &OrgMenu,
    mut row: impl FnMut(usize, &Org) -> AnyElement,
    note: Option<SharedString>,
    foot: Vec<AnyElement>,
    palette: Palette,
) -> Stateful<Div> {
    let body = menu_box("org-menu", 248., palette)
        .role(gpui_kit::accesskit::Role::Menu)
        .aria_label("Your accounts")
        .text_size(px(13.))
        // One title over every account, so Personal reads once (`.org-menu-title`).
        .child(
            div()
                .px(px(8.))
                .pt(px(4.))
                .pb(px(2.))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.faint)
                .child("Your accounts"),
        );
    let line = |text: SharedString| div().px(px(8.)).py(px(6.)).text_color(palette.muted).child(text);
    let body = match menu {
        OrgMenu::Loading => body.child(line("Loading…".into())),
        OrgMenu::Failed(error) => body.child(line(error.clone())),
        OrgMenu::Ready(orgs) => {
            let mut column = v_flex().gap(px(1.));
            for (index, org) in orgs.iter().enumerate() {
                // A hairline between Personal and the companies (`.org-menu-group + .org-menu-group`).
                if index > 0 && orgs[index - 1].personal && !org.personal {
                    column = column.child(menu_hairline(palette));
                }
                column = column.child(row(index, org));
            }
            body.child(column.children(note.map(|note| {
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .text_size(px(12.))
                    .text_color(palette.faint)
                    .child(note)
            })))
        }
    };
    if foot.is_empty() {
        return body;
    }
    body.child(menu_hairline(palette)).children(foot)
}

/// Puts the open menu `top` points under the top of the row that holds its button, and `left` points in from it.
pub fn under_switcher(left: f32, top: f32, menu: impl IntoElement) -> AnyElement {
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .child(
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(menu),
            )
            .with_priority(1),
        )
        .into_any_element()
}

/// An account: its mark, its name over its meta line (`.org-menu-org`), the app's `badge`, and a check on the one on
/// screen. The app says what a press does.
pub fn org_row(index: usize, org: &Org, badge: Option<AnyElement>, palette: Palette) -> Stateful<Div> {
    let mark = match (&org.logo, org.personal) {
        (_, true) => div()
            .size(px(MARK))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.selected)
            .child(glyph(Lucide::User, palette.icon).size(px(13.)))
            .into_any_element(),
        (Some(url), false) => logo(url.clone(), MARK).rounded(px(6.)).bg(white()).into_any_element(),
        (None, false) => div()
            .size(px(MARK))
            .flex_none()
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.selected)
            .text_size(px(9.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(initials(&org.name))
            .into_any_element(),
    };
    let label: SharedString = if org.personal {
        "Personal".into()
    } else {
        org.name.clone().into()
    };
    h_flex()
        .id(("org-row", index))
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(format!("{label}, {}", org.meta()))
        .aria_selected(org.current)
        .min_h(px(40.))
        .py(px(4.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .cursor_pointer()
        .text_color(if org.current {
            palette.strong
        } else {
            palette.foreground
        })
        .hover(|style| menu_item_hover(style, palette))
        .child(mark)
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.))
                .line_height(relative(1.3))
                .child(div().truncate().child(label))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(palette.muted)
                        .child(org.meta()),
                ),
        )
        .children(badge)
        .when(org.current, |row| {
            row.child(glyph(Lucide::Check, palette.strong).size(px(14.)))
        })
}

/// A row at the menu's foot (`.org-menu-foot`), as "New organization". The app says what a press does.
pub fn foot_row(id: &'static str, icon: Lucide, label: impl Into<SharedString>, palette: Palette) -> Stateful<Div> {
    let label: SharedString = label.into();
    h_flex()
        .id(id)
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(label.clone())
        .h(px(30.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(tokens::radius::CONTROL))
        .cursor_pointer()
        .text_color(palette.foreground)
        .hover(|style| menu_item_hover(style, palette))
        .child(glyph(icon, palette.icon).size(px(14.)))
        .child(label)
}

/// The accounts' marks: 22 px, as `.org-avatar`.
const MARK: f32 = 22.;

/// A hairline across the menu between its groups.
pub fn menu_hairline(palette: Palette) -> impl IntoElement {
    div().my(px(4.)).h(px(1.)).bg(palette.border)
}

#[cfg(test)]
mod tests {
    use super::{Org, ordered};
    use serde_json::json;

    #[test]
    fn each_row_says_what_the_web_row_says() {
        let list = json!([
            { "id": "p", "name": "Ada", "kind": "personal", "role": "owner" },
            { "id": "t1", "slug": "nexus-xyz", "name": "Nexus Labs", "kind": "company", "role": "admin" },
            { "id": "t2", "clerkOrgId": "org_2a", "name": "Acme", "kind": "company", "role": "member" },
            { "id": "t3", "name": "Bare", "kind": "company" },
        ]);
        let metas: Vec<_> = list
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Org::from_json)
            .map(|org| org.meta())
            .collect();
        assert_eq!(metas, ["Just you", "nexus-xyz · admin", "org_2a · member", "t3"]);
    }

    #[test]
    fn personal_first_then_by_name() {
        let answer = json!({ "orgs": [
            { "id": "t2", "name": "zeta", "kind": "company" },
            { "id": "t1", "name": "Acme", "kind": "company", "current": true, "imageUrl": "https://x/logo.png" },
            { "id": "p", "name": "Ada", "kind": "personal" },
        ]});
        let orgs = ordered(&answer, |_| true);
        let ids: Vec<_> = orgs.iter().map(|org| org.id.as_str()).collect();
        assert_eq!(ids, ["p", "t1", "t2"]);
        assert!(orgs[1].current && orgs[1].logo.is_some());
    }
}
