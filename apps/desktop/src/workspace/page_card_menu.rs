//! A page card's More menu (`page_card.rs`), drawn as the chat and session menus are: the menu box on the floating
//! ground (`code_dock::glass_menu_box`), so it blurs what is under it on a see-through window and is solid on an opaque
//! one, rows with their icons, and rules between the groups (`Action::group`). It lists the Library's actions for the
//! page, less what the card already has and what ends access (`page_card::MORE_SKIPS`). Copy link says "Copied" in
//! place for a moment, as the chat menu's Copy as Markdown does, then the menu closes. Before the Library has read the
//! page, the usual rows show dimmed and the menu reads the lists.

use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::code_dock::{glass_menu_box, menu_item_hover};
use super::overlay::{Overlay, OverlaySlot};
use super::page_card::MORE_SKIPS;
use super::{Workspace, glyph};
use crate::library::{self, Action, Row};
use crate::motion;
use crate::palette::Palette;

/// How long Copy link says "Copied" before the menu closes.
const COPIED_FOR: Duration = Duration::from_millis(900);

/// The rows a page's menu usually has, shown dimmed but Open in browser while the Library has not read the page.
const WAITING: [Action; 4] = [Action::Browser, Action::Reference, Action::Copy, Action::Versions];

/// The line under the dimmed rows: the lists are being read, could not be read, or do not have the page.
fn waiting_line(reading: bool, failed: bool) -> &'static str {
    match (reading, failed) {
        (true, _) => "Reading your Library…",
        (false, true) => "Couldn't read your Library. Open in browser still works.",
        (false, false) => "Not in your Library yet. Open in browser still works.",
    }
}

/// The card whose menu is open.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CardMenu {
    /// The card's element id, so two cards of the same page open their own menus.
    pub card: SharedString,
    pub page_id: String,
    /// Copy link put the link on the clipboard: its row says "Copied".
    pub copied: bool,
}

/// The card's More actions for `row`, in their groups' order.
pub(super) fn card_actions(row: &Row, admin: bool) -> Vec<Action> {
    let mut actions: Vec<Action> = row
        .actions(admin)
        .into_iter()
        .filter(|action| !MORE_SKIPS.contains(action))
        .collect();
    actions.sort_by_key(|action| action.group());
    actions
}

impl Workspace {
    /// Opens the menu of card `card`, or closes it when it is open.
    pub(super) fn toggle_card_menu(&mut self, card: SharedString, page_id: String, cx: &mut Context<Self>) {
        if self.overlay.card_menu().is_some_and(|open| open.card == card) {
            self.overlay.close_card_menu();
        } else {
            // A page the lists have not read (none read since sign-in, or the page is new): read them, as Share does.
            // The rows light up in place when they arrive.
            if self.card_item(&page_id).is_none() && self.account_gateway().is_some() {
                self.library.card_menu_reading = true;
                self.reload_library(cx);
            }
            self.open_overlay(Overlay::CardMenu(CardMenu {
                card,
                page_id,
                copied: false,
            }));
        }
        cx.notify();
    }

    /// Whether card `card`'s menu is open.
    pub(super) fn card_menu_open(&self, card: &str) -> bool {
        self.overlay.card_menu().is_some_and(|open| open.card == card)
    }

    /// Card `card`'s menu, under its More button and right-aligned with it, while it is open or leaving.
    pub(super) fn render_card_menu(
        &self,
        card: &SharedString,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let shown = self.overlay.card_menu().filter(|open| &open.card == card).cloned();
        let (phase, menu) = motion::presence_of(format!("card-menu-{card}"), shown, cx)?;
        let body = self.card_menu_body(&menu, palette, cx);
        Some(
            div()
                .absolute()
                .right_0()
                .top(px(28.))
                .child(
                    deferred(
                        anchored()
                            .anchor(Anchor::TopRight)
                            .offset(point(px(0.), px(4.)))
                            .snap_to_window_with_margin(px(8.))
                            .child(phase.menu(format!("card-menu-{card}"), -4., body)),
                    )
                    .with_priority(1),
                )
                .into_any_element(),
        )
    }

    fn card_menu_body(&self, menu: &CardMenu, palette: Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut body = glass_menu_box(
            SharedString::from(format!("card-menu-box-{}", menu.card)),
            240.,
            palette,
        )
        .text_size(px(13.))
        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.overlay.close_card_menu();
            cx.notify();
        }));
        // Before the Library has read the page, only its address in Nexus UI is known: the usual rows show dimmed, as
        // the session menu dims a blocked row, and a line says why. Never a menu of one row.
        let row = self.card_item(&menu.page_id);
        let actions = match &row {
            Some(row) => card_actions(row, self.org_admin(cx)),
            None => WAITING.to_vec(),
        };
        let mut group = None;
        for action in actions {
            if group.is_some_and(|group| group != action.group()) {
                body = body.child(rule(palette));
            }
            group = Some(action.group());
            let copied = menu.copied && action == Action::Copy;
            let item = card_menu_item(action, copied, palette);
            body = body.child(if row.is_none() && action != Action::Browser {
                item.opacity(0.45).cursor_default().hover(|style| style)
            } else {
                let page_id = menu.page_id.clone();
                item.on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.card_action(action, &page_id, window, cx);
                }))
            });
        }
        if row.is_none() {
            let failed = matches!(self.library.lists, Some(Err(_)));
            body = body.child(rule(palette)).child(
                div()
                    .debug_selector(|| "card-menu-waiting".into())
                    .px(px(8.))
                    .py(px(6.))
                    .text_size(px(12.))
                    .text_color(palette.muted)
                    .child(waiting_line(self.library.card_menu_reading, failed)),
            );
        }
        body
    }

    /// A row of a card's menu, for page `page_id`.
    pub(super) fn card_action(&mut self, action: Action, page_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.card_item(page_id) else {
            self.overlay.close_card_menu();
            if action == Action::Browser
                && let Some(link) = self.card_reader_link(page_id, cx)
            {
                crate::external_link::open(&link, cx);
            }
            cx.notify();
            return;
        };
        if action == Action::Copy {
            self.copy_card_link(&row, cx);
            return;
        }
        self.overlay.close_card_menu();
        self.library_action(action, &row, window, cx);
        self.library.dialog_from_card = self.library.dialog.is_some();
        cx.notify();
    }

    /// Page `page_id`'s address in Nexus UI.
    fn card_reader_link(&self, page_id: &str, cx: &App) -> Option<String> {
        library::reader_url(
            &self.gateway.site_url(),
            &self.org_path(&format!("/pages/{page_id}"), cx),
        )
    }

    /// Copy link: the share link on the clipboard, "Copied" on its row, then the menu closes.
    fn copy_card_link(&mut self, row: &Row, cx: &mut Context<Self>) {
        let Some(url) = row
            .link
            .as_deref()
            .and_then(|link| library::reader_url(&self.gateway.site_url(), link))
        else {
            self.overlay.close_card_menu();
            self.notice = Some("This Artifact has no usable share link. Choose Share to create one.".into());
            cx.notify();
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(url));
        let Some(menu) = self.overlay.card_menu_mut() else {
            return;
        };
        menu.copied = true;
        let card = menu.card.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .overlay
                    .card_menu()
                    .is_some_and(|open| open.card == card && open.copied)
                {
                    this.overlay.close_card_menu();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
}

/// A row: its icon and label as the chat menu draws them, 30 high on radius 6 inside the box's 10 and 4 inset.
/// Copied: a check, "Copied", and that access is unchanged.
fn card_menu_item(action: Action, copied: bool, palette: Palette) -> Stateful<Div> {
    let (icon, label) = if copied {
        (Lucide::Check, "Copied")
    } else {
        (action.icon(), action.label())
    };
    h_flex()
        .id(SharedString::from(format!("card-menu-{action:?}")))
        .debug_selector(move || format!("card-menu-{action:?}"))
        .h(px(30.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(crate::tokens::radius::CONTROL))
        .cursor_pointer()
        .hover(|style| menu_item_hover(style, palette))
        .when(copied, |row| row.bg(palette.menu_hover))
        .child(glyph(icon, if copied { palette.foreground } else { palette.icon }).size(px(16.)))
        .child(div().flex_1().truncate().child(label))
        .when(copied, |row| {
            row.child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(palette.faint)
                    .child("Access unchanged"),
            )
        })
}

/// The rule between two groups, as the chat menu draws it before Delete.
fn rule(palette: Palette) -> Div {
    div().h(px(1.)).mx(px(8.)).my(px(4.)).bg(palette.border.opacity(0.7))
}

#[cfg(test)]
#[path = "page_card_menu_tests.rs"]
mod tests;
