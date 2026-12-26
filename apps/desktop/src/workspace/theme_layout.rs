//! The worn theme's layout in this window (`nexus_desktop_ui::theme_layout`): which Workbench tool opens on
//! start and how wide, and the order of the Workbench's tools (`side_pane/entries.rs`) and the sidebar's places
//! (`sidebar.rs`). Hidden items stay in the palette.
//!
//! The layout comes with the account's theme (`colour_theme_read`), or, until Gateway carries layouts, from
//! `theme-layout.json` beside the app's settings file. `layout.theme` (the palette's Reset layout to default) turns it
//! off on this computer, with an undo that turns it back on.
//!
//! A theme's browser page opens on start only once the person agreed to it on this computer
//! (`nexus_theme_rules::page_notice`): when they picked the theme in Settings, from the notice a theme from another
//! device brings, or by opening it from the palette (Open the theme's page). The local file is the person's own, so its
//! page opens.

use gpui_kit::*;
use nexus_desktop_ui::colour_theme;
use nexus_desktop_ui::colour_theme_account::Account;
use nexus_desktop_ui::theme_layout::{self, Answer, Arrival, Decision, ThemeLayout, ThemePage};
use nexus_workbench::linked::{OrchCode, OrchError};
use serde_json::{Value, json};

use super::Workspace;
use super::notice_host::NoticeDo;
use super::side_pane::Tool;
use crate::i18n::tr;
use crate::services::theme_prefs;

/// The layout this window wears: themes on, the person keeps the theme's layout, and the theme has one.
pub(super) fn worn() -> Option<ThemeLayout> {
    (colour_theme::enabled() && theme_prefs::layout_on())
        .then(theme_layout::active)
        .flatten()
}

/// The worn theme's browser page, if it has one.
pub(super) fn page() -> Option<String> {
    worn()?.focus?.url
}

/// The local file's layout.
fn local_layout() -> Option<ThemeLayout> {
    theme_prefs::local_layout().as_ref().and_then(theme_layout::parse)
}

/// What the person answered on this computer about `page`.
fn answer(page: &ThemePage) -> Option<Answer> {
    let agreed = theme_prefs::page_answer(&page.theme, &page.hash, &page.url)?;
    Some(if agreed { Answer::Agreed } else { Answer::NotNow })
}

/// Keep the person's answer about `page`. A failed save only means they are asked again.
fn keep(page: &ThemePage, agreed: bool) {
    if let Err(error) = theme_prefs::save_page_answer(&page.theme, &page.hash, &page.url, agreed) {
        log::warn!("theme page answer not kept: {error}");
    }
}

/// What to do about imported theme `id`'s page when the person picks it in Settings, with the page.
pub(super) fn on_pick(account: &Account, id: &str) -> (Decision, Option<ThemePage>) {
    let page = account.page(id);
    let decision =
        theme_layout::page_notice::decide(page.as_ref(), false, page.as_ref().and_then(answer), Arrival::Picked);
    (decision, page)
}

/// The person pressed Apply on the question in Settings.
pub(super) fn agree(page: &ThemePage) {
    keep(page, true);
}

/// The question Settings asks before it wears a theme with a page: its host only, never the path.
pub(super) fn question(page: &ThemePage) -> SharedString {
    let text = if page.on_start {
        tr("This theme opens {host} when Nexus starts.")
    } else {
        tr("This theme opens {host} in the browser.")
    };
    text.replace("{host}", &page.host()).into()
}

// Free functions over the window's Workspace rather than another `impl Workspace` file (apps/desktop/ARCHITECTURE.md):
// the layout's state lives in `nexus_desktop_ui::theme_layout` and `theme_prefs`; these only open what it names.

/// The window's first frame: wear the local layout until the account's theme is read.
pub(super) fn start(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if !colour_theme::enabled() {
        return;
    }
    if theme_layout::active().is_none() && theme_layout::set_active(local_layout()) {
        cx.refresh_windows();
    }
    open_focus(ws, Decision::Open, None, window, cx);
}

/// The account's theme was read: wear its layout. A failed read keeps the one worn now. Its page opens only once the
/// person agreed on this computer; else the notice offers it.
pub(super) fn read(
    ws: &mut Workspace,
    answer: &Result<Value, String>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Ok(answer) = answer else {
        return;
    };
    if !colour_theme::enabled() {
        return;
    }
    let account = theme_layout::from_account(answer);
    let (decision, page) = match &account {
        Some(_) => synced(answer),
        None => (Decision::Open, None),
    };
    if theme_layout::set_active(account.or_else(local_layout)) {
        cx.refresh_windows();
    }
    open_focus(ws, decision, page, window, cx);
}

/// What to do about the page of the theme the account's answer puts on.
fn synced(answer: &Value) -> (Decision, Option<ThemePage>) {
    let page = Account::read(answer).and_then(|account| account.page(&account.selected));
    let decision = theme_layout::page_notice::decide(
        page.as_ref(),
        false,
        page.as_ref().and_then(self::answer),
        Arrival::Synced,
    );
    (decision, page)
}

/// Open the theme's focused tool, once per launch: at its page when `decision` lets it open. Offered, the page waits
/// for the notice's Open.
fn open_focus(
    ws: &mut Workspace,
    decision: Decision,
    page: Option<ThemePage>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if worn().is_none() {
        return;
    }
    let Some(focus) = theme_layout::take_focus() else {
        return;
    };
    let Some(tool) = Tool::from_id(&focus.tool) else {
        return;
    };
    if let Some(share) = focus.width {
        ws.share_side_width(share as f32, window);
    }
    match focus.url.as_deref() {
        Some(url) if decision == Decision::Open => ws.show_in_side_browser(url, window, cx),
        _ => ws.pick_tool(tool, window, cx),
    }
    if let (Decision::Offer, Some(page)) = (decision, page) {
        offer(ws, page, cx);
    }
}

/// The notice for a theme from another device: "<Theme> wants to open <host>.", with Open and Not now.
fn offer(ws: &mut Workspace, page: ThemePage, cx: &mut Context<Workspace>) {
    let text = tr("{theme} wants to open {host}.")
        .replace("{theme}", &page.name)
        .replace("{host}", &page.host());
    let action = Some((tr("Open").to_string(), NoticeDo::ThemePage(page)));
    ws.notices.update(cx, |notices, cx| {
        notices.show(text, action, cx);
    });
}

/// The notice's Open: agree, and open the page.
pub(super) fn open_offered(ws: &mut Workspace, page: &ThemePage, window: &mut Window, cx: &mut Context<Workspace>) {
    keep(page, true);
    ws.show_in_side_browser(&page.url, window, cx);
}

/// The notice's Not now: this version's page stays closed, and the notice does not come back.
pub(super) fn not_now(page: &ThemePage) {
    keep(page, false);
}

/// The palette's Open the theme's page: open it, and agree to it when it is the account theme's.
pub(super) fn open_page(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(url) = page() else {
        return;
    };
    let account = nexus_desktop_ui::colour_theme_account::known();
    if let Some(page) = account.and_then(|account| account.page(&account.selected))
        && page.url == url
    {
        keep(&page, true);
    }
    ws.show_in_side_browser(&url, window, cx);
}

/// `layout.theme`: wear the theme's layout (`on`) or Nexus's own. Answers `{"on", "changed"}` for the undo.
pub(super) fn set(on: bool, cx: &mut Context<Workspace>) -> Result<Value, OrchError> {
    let was = theme_prefs::layout_on();
    if was != on {
        theme_prefs::save_layout_on(on)
            .map_err(|why| OrchError::new(OrchCode::Failed, format!("The layout did not change. {why}")))?;
        cx.refresh_windows();
    }
    Ok(json!({ "on": on, "changed": was != on }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn the_question_names_the_host_and_never_the_path_in_every_language() {
        let theme = json!({ "name": "Research", "layout": { "focus": { "tool": "browser", "url": "https://arxiv.org/list/private" } } });
        let page = ThemePage::of("custom-research", &theme).expect("a page");
        let asked = question(&page);
        assert!(asked.contains("arxiv.org") && !asked.contains("/list"), "{asked}");
        for code in ["es", "pt-BR"] {
            for text in [
                "This theme opens {host} when Nexus starts.",
                "This theme opens {host} in the browser.",
                "{theme} wants to open {host}.",
                "Apply",
                "Cancel",
                "Open",
                "Not now",
            ] {
                assert!(crate::i18n::has_translation(code, text), "{code}: {text}");
            }
        }
    }
}
