//! The account switcher at the top of the sidebar: Desktop's menu (`nexus_desktop_sidebar::org_menu`) with the
//! person's own account and their companies. An address names one account, so a press on another goes to that
//! account's address, and the page loads for it. The rows at the foot open nexus.inc's page that makes an
//! organization or joins one.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_sidebar::org_menu::{self, Org, OrgMenu};
use nexus_desktop_sidebar::panel;
use nexus_desktop_sidebar::rows::ROW_TEXT;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::palette::Palette;

use crate::app::NexusWeb;

impl NexusWeb {
    /// The account on screen, with the switcher's menu when it is open. The preview has no other account to go to.
    pub(crate) fn render_org(
        &self,
        mark: AnyElement,
        label: AnyElement,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.read_orgs.is_none() {
            return div()
                .text_size(px(ROW_TEXT))
                .font_weight(FontWeight::MEDIUM)
                .child(panel::org_plain(mark, label))
                .into_any_element();
        }
        let menu = self.shell.org_menu.as_ref();
        let switcher = focusable(panel::org_switcher(mark, label, menu.is_some(), palette), palette)
            .debug_selector(|| "org".into())
            .on_click(cx.listener(|this, _, _, cx| this.toggle_org_menu(cx)));
        panel::org_head(switcher)
            .children(menu.map(|menu| org_menu::under_switcher(8., 42., self.render_org_menu(menu, palette, cx))))
            .into_any_element()
    }

    fn render_org_menu(&self, menu: &OrgMenu, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let foot = [
            ("org-new", Lucide::Plus, "New organization"),
            ("org-join", Lucide::Building2, "Join an organization"),
        ]
        .map(|(id, icon, label)| {
            focusable(org_menu::foot_row(id, icon, label, palette), palette)
                .debug_selector(move || id.into())
                .on_click(cx.listener(|this, _, _, cx| this.leave_for(this.links().choose_account(), cx)))
                .into_any_element()
        });
        let row = |index, org: &Org| {
            let picked = org.clone();
            focusable(org_menu::org_row(index, org, None, palette), palette)
                .debug_selector(move || format!("org-row-{index}"))
                .on_click(cx.listener(move |this, _, _, cx| this.switch_account(&picked, cx)))
                .into_any_element()
        };
        org_menu::org_menu(menu, row, None, foot.into(), palette)
    }

    /// Opens the switcher and reads the accounts again, or closes it.
    pub(crate) fn toggle_org_menu(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.shell.org_menu.is_some() {
            self.shell.org_menu = None;
            return;
        }
        let Some(read) = self.read_orgs.clone() else { return };
        self.shell.close_menus();
        self.shell.org_menu = Some(OrgMenu::Loading);
        self.reading_orgs = Some(cx.spawn(async move |this, cx| {
            let answer = read().await;
            this.update(cx, |this, cx| {
                let Some(menu) = &mut this.shell.org_menu else { return };
                *menu = match answer {
                    Ok(answer) => OrgMenu::Ready(accounts(&answer)),
                    Err(error) => OrgMenu::Failed(format!("Couldn't load your organizations: {error}").into()),
                };
                cx.notify();
            })
            .ok();
        }));
    }

    /// The switcher's keys: 1 to 9 pick an account in the open menu, and Ctrl + Alt + O (Ctrl + ⌘ + O on a Mac) opens
    /// or closes it. Settings' list has the sidebar's place, so there is no switcher to open there.
    pub(crate) fn account_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let held = keystroke.modifiers;
        if keystroke.key == "o" && held.control && (held.alt != held.platform) && !held.shift {
            if self.read_orgs.is_some() && !self.settings.open {
                self.toggle_org_menu(cx);
                cx.stop_propagation();
            }
            return;
        }
        let Some(OrgMenu::Ready(orgs)) = &self.shell.org_menu else {
            return;
        };
        let nth = keystroke.key.parse::<usize>().ok().filter(|_| !held.modified());
        if let Some(org) = nth.and_then(|nth| orgs.get(nth.checked_sub(1)?)).cloned() {
            self.switch_account(&org, cx);
            cx.stop_propagation();
        }
    }

    /// Goes to `org`'s address. The page keeps what is not sent yet for the next time it is here.
    fn switch_account(&mut self, org: &Org, cx: &mut Context<Self>) {
        if org.current {
            self.shell.org_menu = None;
            cx.notify();
            return;
        }
        self.leave_for(self.links.account(org.segment()), cx);
    }

    /// Opens another page of nexus.inc in this tab.
    pub(crate) fn leave_for(&mut self, target: String, cx: &mut Context<Self>) {
        self.shell.org_menu = None;
        cx.notify();
        #[cfg(target_family = "wasm")]
        crate::gateway::go(&target);
        #[cfg(not(target_family = "wasm"))]
        {
            self.went_to = Some(target);
        }
    }
}

/// The accounts of a `GET /v1/orgs` answer. The browser draws initials: the page may not load a company's logo from
/// another address.
fn accounts(answer: &serde_json::Value) -> Vec<Org> {
    let mut orgs = org_menu::ordered(answer, |_| true);
    for org in &mut orgs {
        org.logo = None;
    }
    orgs
}
