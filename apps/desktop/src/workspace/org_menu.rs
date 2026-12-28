//! The organization switcher's menu (`org-switcher.tsx` in Nexus UI): "Your accounts", Personal first ("Just you"), a
//! hairline, then each company by name with its slug and your role, a check on the one this window is in, then New
//! organization and Join an organization. Picking another asks Gateway for a token there (`POST /v1/orgs/switch`, as
//! the Nexus app does) and loads the app again for it. New and Join open Nexus UI's `/app/select-org` in the browser,
//! as the web's rows do: it makes an organization and lists the invitations and domains you can join. The rows, their
//! order and the menu are in `nexus_desktop_sidebar::org_menu`, which the web app draws too.

use crate::workspace::overlay::{Overlay, OverlaySlot};
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sidebar::org_menu;
pub(super) use nexus_desktop_sidebar::org_menu::{Org, OrgMenu, menu_hairline};
use serde_json::Value;

use super::Workspace;
use crate::gateway::Verb;
use crate::pages::fetch;
use crate::palette::Palette;

/// The managed policy pins this computer to its organization: nobody in the app can change it, so the transcript shows
/// it quiet, with a lock (`transcript.rs`).
pub(super) const ONE_ORG: &str = "Your organization manages this computer: it stays in one organization.";

/// The organizations of `GET /v1/orgs` the switcher lists: with switching off, only the pinned one (`services/managed.rs`).
fn listed_orgs(policy: &nexus_desktop_core::policy::Policy, answer: &Value) -> Vec<Org> {
    org_menu::ordered(answer, |org| crate::managed::listed(policy, org))
}

/// The organizations of a `GET /v1/orgs` answer, as the menu lists them.
pub(super) fn ordered_orgs(answer: &Value) -> Vec<Org> {
    listed_orgs(crate::managed::policy(), answer)
}

impl Workspace {
    /// Open the switcher (and read the list again), or close it.
    pub(super) fn toggle_org_menu(&mut self, cx: &mut Context<Self>) {
        if self.overlay.close_org_menu().is_some() {
            cx.notify();
            return;
        }
        self.open_overlay(Overlay::OrgMenu(OrgMenu::Loading));
        self.load_orgs(cx);
        // The other accounts' Assistants are read again as it opens (`account_states.rs`).
        self.poll_accounts_soon(cx);
        cx.notify();
    }

    /// Read the organizations into the open switcher, or into the palette's `@` scope; dropped if neither is open.
    pub(super) fn load_orgs(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        let request = account_gateway.request(Verb::Get, nexus_client::account::ORGS.into(), None);
        fetch(cx, request, |this, answer, cx| {
            let read = match answer {
                Ok(list) => {
                    let orgs = ordered_orgs(&list);
                    this.accounts.orgs = orgs.clone();
                    this.accounts.orgs_error = None;
                    OrgMenu::Ready(orgs)
                }
                Err(error) => {
                    let why = SharedString::from(format!("Couldn't load your organizations: {error}"));
                    this.accounts.orgs_error = Some(why.clone());
                    OrgMenu::Failed(why)
                }
            };
            if let Some(menu) = this.overlay.org_menu_mut() {
                *menu = read;
            } else if let Some(open) = this.overlay.palette() {
                open.entity.update(cx, |palette, cx| palette.set_orgs(read, cx));
            }
        });
    }

    /// After a sign-in, move to the organization the policy pins, unless the person is in it (the Nexus app's
    /// `move_to_pinned_org`). The switch signs in again, and then the person is there, so this ends.
    pub(super) fn move_to_pinned_org(&mut self, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        if crate::managed::policy().organization.is_none() {
            return;
        }
        let request = account_gateway.request(Verb::Get, nexus_client::account::ORGS.into(), None);
        fetch(cx, request, |this, answer, _| {
            let moved = answer.and_then(|orgs| crate::managed::pinned_target(crate::managed::policy(), &orgs));
            match moved {
                Ok(Some(id)) => {
                    if let Some(account) = this.account_gateway() {
                        account.switch_org(id);
                    }
                }
                Ok(None) => {}
                Err(error) => this.notice = Some(error.into()),
            }
        });
    }

    pub(super) fn switch_org(&mut self, org: &Org, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account_gateway) = self.account_gateway() else {
            return;
        };
        self.overlay.close_org_menu();
        self.overlay.close_person_menu();
        if org.current {
            cx.notify();
            return;
        }
        if !crate::managed::policy().may_switch_to(&org.id, org.slug.as_deref()) {
            self.notice = Some(ONE_ORG.into());
            cx.notify();
            return;
        }
        // The Assistant view open now opens on the new account, and ⌘[ comes back (A24·g).
        self.before_switch(cx);
        // The other organization's sessions and account come with `SignedIn`; until then, nothing of this one shows.
        // The account lands the window on New session there (`last_place::lands`).
        self.new_chat(window, cx);
        // The organization left, read before `leave_org` forgets the account: its late reads do not end the switch.
        let left = self.org_scope.account(cx).map(|account| account.org.clone());
        // Nor its projects, payer, chats or lists (`org_scope.rs`): New session picks from them before the new store's
        // read lands.
        self.leave_org(cx);
        let leaving = self.org_scope.account(cx).map(|account| account.org.clone());
        // Until its account is read, the window loads the next organization as a cold start does (`cold_start.rs`): the
        // sidebar's lists wait under its name, and a main window shows New session at once, its mark turning, rather
        // than an empty chat. The panel (Ask Nexus) stays on its chat.
        let home = !self.panel;
        self.home_load.switching(org.clone(), left, home, cx);
        if home {
            self.set_view(super::View::NewCode, cx);
        }
        account_gateway.switch_org_keeping(
            org.id.clone(),
            leaving,
            Some(super::account_states::key_of(org).to_string()),
        );
        cx.notify();
    }

    /// The open switcher, `top` points under the top of the row that holds its button and `left` points in from it.
    pub(super) fn render_org_menu(
        &self,
        left: f32,
        top: f32,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // The palette's `@` scope reads the organizations through this menu's state; the menu stays hidden then.
        if self.overlay.palette().is_some() {
            return None;
        }
        let menu = self.overlay.org_menu()?;
        let switching = crate::managed::policy().allow_organization_switching;
        // New organization and Join an organization; not where the policy pins one organization.
        let foot = if switching {
            [
                ("org-new", Lucide::Plus, "New organization"),
                ("org-join", Lucide::Building2, "Join an organization"),
            ]
            .map(|(id, icon, label)| self.select_org_row(id, icon, label, palette, cx).into_any_element())
            .into()
        } else {
            Vec::new()
        };
        let note = (!switching).then(|| format!("{}.", crate::managed::SET_BY_ORG).into());
        let row = |index, org: &Org| self.org_row(index, org, palette, cx).into_any_element();
        let body = org_menu::org_menu(menu, row, note, foot, palette).on_mouse_down_out(cx.listener(
            |this, _: &MouseDownEvent, _, cx| {
                this.overlay.close_org_menu();
                cx.notify();
            },
        ));
        Some(org_menu::under_switcher(left, top, body))
    }

    /// An account's row, which switches to it.
    pub(super) fn org_row(&self, index: usize, org: &Org, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let picked = org.clone();
        // Each account's Assistant (A24·f): live for the one on screen, the last read for the others.
        org_menu::org_row(index, org, self.account_badge(org, palette, cx), palette)
            .on_click(cx.listener(move |this, _, window, cx| this.switch_org(&picked, window, cx)))
    }

    /// New organization or Join an organization: both open Nexus UI's `/app/select-org` in the browser, as the web's do.
    pub(super) fn select_org_row(
        &self,
        id: &'static str,
        icon: Lucide,
        label: impl Into<SharedString>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        org_menu::foot_row(id, icon, label, palette).on_click(cx.listener(|this, _, _, cx| {
            this.overlay.close_org_menu();
            this.overlay.close_person_menu();
            crate::external_link::open(&select_org_url(&this.gateway.site_url()), cx);
            cx.notify();
        }))
    }
}

/// Nexus UI's page that makes an organization and lists the ones you can join (`SELECT_ORG_URL`).
fn select_org_url(site: &str) -> String {
    format!("{}/app/select-org", site.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::{listed_orgs, select_org_url};
    use serde_json::json;

    #[test]
    fn new_and_join_open_the_web_page_that_does_both() {
        assert_eq!(select_org_url("https://nexus.inc"), "https://nexus.inc/app/select-org");
        assert_eq!(select_org_url("https://nexus.inc/"), "https://nexus.inc/app/select-org");
    }

    #[test]
    fn a_pinned_organization_is_the_only_one_listed() {
        use nexus_desktop_core::policy::{Value as Pref, key};
        let answer = json!({ "orgs": [
            { "id": "p", "name": "Me", "kind": "personal", "current": true },
            { "id": "t1", "slug": "acme", "name": "Acme", "kind": "company" },
        ]});
        let pinned = crate::managed::tests::policy_of(
            &[
                (key::ORGANIZATION, Pref::Text("acme".into())),
                (key::ALLOW_ORGANIZATION_SWITCHING, Pref::Bool(false)),
            ],
            None,
        );
        let ids: Vec<_> = listed_orgs(&pinned, &answer).into_iter().map(|org| org.id).collect();
        assert_eq!(ids, ["t1"]);
        assert_eq!(
            listed_orgs(&crate::managed::tests::policy_of(&[], None), &answer).len(),
            2
        );
    }
}

/// A press on a menu's trigger toggles the menu, with the organization switcher's parts: a trigger with
/// `menu_trigger`, and a menu that closes on a mouse down outside it.
#[cfg(test)]
mod trigger_tests {
    // Not `super::*`: GPUI's prelude has a `test` attribute of its own.
    use gpui_kit::{
        Context, InteractiveElement, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement, Render,
        Styled, TestAppContext, Window, div, px,
    };

    use gpui_kit::prelude::FluentBuilder;

    use crate::workspace::MenuTrigger;

    /// The switcher in small: `open` is `org_menu`, and `loads` counts the `/v1/orgs` requests an opening makes.
    struct Switcher {
        open: bool,
        loads: usize,
    }

    impl Render for Switcher {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let trigger = div()
                .id("org")
                .debug_selector(|| "org".into())
                .size(px(40.))
                // As `toggle_org_menu`: close an open menu, or open it and load the organizations.
                .menu_trigger(
                    self.open,
                    cx,
                    |this| this.open,
                    |this, _, cx| {
                        this.open = !this.open;
                        if this.open {
                            this.loads += 1;
                        }
                        cx.notify();
                    },
                );
            div()
                .size_full()
                .child(trigger)
                .child(
                    div()
                        .id("elsewhere")
                        .debug_selector(|| "elsewhere".into())
                        .size(px(40.)),
                )
                .when(self.open, |root| {
                    root.child(
                        div()
                            .id("org-menu")
                            .occlude()
                            .size(px(40.))
                            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                this.open = false;
                                cx.notify();
                            })),
                    )
                })
        }
    }

    fn click(cx: &mut gpui_kit::VisualTestContext, selector: &'static str) {
        let at = cx.debug_bounds(selector).expect("drawn").center();
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    #[gpui_kit::test]
    fn a_second_click_on_the_switcher_closes_its_menu(cx: &mut TestAppContext) {
        let (switcher, cx) = cx.add_window_view(|_, _| Switcher { open: false, loads: 0 });
        let state = |cx: &mut gpui_kit::VisualTestContext| switcher.read_with(cx, |s, _| (s.open, s.loads));
        click(cx, "org");
        assert_eq!(
            state(cx),
            (true, 1),
            "the first click opens the menu and loads the organizations"
        );
        click(cx, "org");
        assert_eq!(
            state(cx),
            (false, 1),
            "the second click closes it, and does not load again"
        );
        click(cx, "org");
        assert_eq!(state(cx), (true, 2), "a third click opens it again");
        click(cx, "elsewhere");
        assert_eq!(state(cx), (false, 2), "a click outside closes it");
    }
}
