//! Settings in the browser, drawn with Desktop's pieces (`nexus-desktop-settings`): their list in the sidebar's place and
//! the open page beside it, over the chat or channel the person came from. This app draws Preferences, and the pages of
//! the account in `nexus-desktop-account`; the list leads to nexus.inc's for the others (`settings_pages.rs`).
//! What a person picks is kept in this browser ([`crate::saved`]).

use std::collections::HashMap;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_account::repositories;
use nexus_desktop_settings::change::{RowStatus, SAVED_FOR};
use nexus_desktop_settings::language::{self, Changed, LanguagePicker};
use nexus_desktop_settings::map::Part;
use nexus_desktop_settings::{chat_width as width_setting, frame, kit, motion, show_replies, theme_cards};
use nexus_desktop_sidebar::panel;
use nexus_desktop_ui::buttons::{focusable, glyph};
use nexus_desktop_ui::i18n::{self, tr};
use nexus_desktop_ui::palette::{Palette, ThemeChoice};
use nexus_desktop_ui::settings_fields::SettingsFields;
use nexus_desktop_ui::{chat_width, zoom};
use nexus_desktop_values::chat_width::ChatWidth;
use nexus_session_types::reply_reveal::ReplyStreaming;
use web_time::Instant;

use crate::app::{NexusWeb, narrow};
#[cfg(target_family = "wasm")]
use crate::platform::{replies as kept_replies, save_replies, save_theme};
use crate::route::SettingsPage;
use crate::settings_pages::{self, Place};
use crate::settings_search::Search;
use crate::shell;

const THEME: &str = "theme";
const LANGUAGE: &str = "language";
const WIDTH: &str = "chat-width";
const REPLIES: &str = "show-replies";
const MOTION: &str = "reduce-motion";

/// The settings the page draws. On a narrow window every conversation width is as wide as the screen.
pub(crate) fn drawn(narrow: bool) -> &'static [&'static str] {
    let all = &[THEME, LANGUAGE, MOTION, REPLIES, WIDTH];
    if narrow { &all[..4] } else { all }
}

/// "Show replies" as picked, for every chat that is open.
struct Replies(ReplyStreaming);

impl Global for Replies {}

/// How a reply appears while the agent writes it.
pub(crate) fn replies(cx: &App) -> ReplyStreaming {
    cx.try_global::<Replies>().map(|picked| picked.0).unwrap_or_default()
}

#[cfg(not(target_family = "wasm"))]
fn kept_replies() -> ReplyStreaming {
    ReplyStreaming::default()
}

#[cfg(not(target_family = "wasm"))]
fn save_replies(_: ReplyStreaming) -> Result<(), String> {
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn save_theme(_: ThemeChoice) -> Result<(), String> {
    Ok(())
}

/// Takes the kept theme, conversation width and language, now and when another tab of nexus.inc picks one.
fn follow_kept(cx: &mut Context<NexusWeb>) {
    shell::wear_theme(ThemeChoice::saved(), cx);
    chat_width::load(cx);
    // A test's window stays in English, whatever this computer speaks.
    #[cfg(target_family = "wasm")]
    {
        i18n::start();
        let cx = cx.to_async();
        crate::browser::on_storage(move || {
            cx.update(|cx| {
                i18n::start();
                let kept = ThemeChoice::saved();
                if kept != shell::theme(cx) {
                    shell::wear_theme(kept, cx);
                }
                chat_width::load(cx);
                cx.refresh_windows();
            });
        });
    }
}

/// What the window holds for Settings.
pub struct SettingsOpen {
    pub(crate) open: bool,
    page: SettingsPage,
    /// The open page when it is one of the account's.
    view: Option<AnyView>,
    /// Channels were on screen before, so the way back leads to them.
    over_channels: bool,
    /// Settings just opened: they take the keys in the next frame.
    wants_keys: bool,
    keys: FocusHandle,
    /// The theme's cards.
    themes: [FocusHandle; 3],
    pub(crate) language: Entity<LanguagePicker>,
    _language: Subscription,
    pub(crate) search: Search,
    pub(crate) list_scroll: ScrollHandle,
    /// Shows a setting a search found: the page scrolls to it and marks it.
    pub(crate) fields: SettingsFields,
    /// What happened to each setting's last change.
    status: HashMap<&'static str, RowStatus>,
}

impl SettingsOpen {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<NexusWeb>) -> SettingsOpen {
        cx.set_global(Replies(kept_replies()));
        follow_kept(cx);
        let language = cx.new(|_| LanguagePicker::default());
        let changed = cx.subscribe(&language, |this, _, Changed(status), cx| {
            this.report(LANGUAGE, status.clone(), cx)
        });
        SettingsOpen {
            open: false,
            page: SettingsPage::default(),
            view: None,
            over_channels: false,
            wants_keys: false,
            keys: cx.focus_handle(),
            themes: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            language,
            _language: changed,
            search: Search::new(window, cx),
            list_scroll: ScrollHandle::new(),
            fields: SettingsFields::new(window, ScrollHandle::new()),
            status: HashMap::new(),
        }
    }
}

impl NexusWeb {
    /// Settings or Channels have the main column, not the chat.
    pub(crate) fn covered(&self) -> bool {
        self.settings.open || self.channels.active()
    }

    /// The pages of Settings this app draws now: nexus.inc handed them over, and one of the account's has the account.
    pub(crate) fn drawn_pages(&self) -> Vec<SettingsPage> {
        let drawn = |page: &SettingsPage| {
            self.links.draws(*page) && (*page == SettingsPage::Preferences || self.account.is_some())
        };
        SettingsPage::ALL.into_iter().filter(drawn).collect()
    }

    /// The page of Settings that is open.
    pub(crate) fn settings_page(&self) -> Option<SettingsPage> {
        self.settings.open.then_some(self.settings.page)
    }

    /// The address of Settings. None while nexus.inc has not named the organization.
    #[cfg(target_family = "wasm")]
    pub(crate) fn settings_path(&self) -> Option<String> {
        self.route_to(crate::route::Route {
            settings: Some(SettingsPage::Preferences),
            ..Default::default()
        })
    }

    /// Opens Settings, and gives them the address. Where they are nexus.inc's own page, the browser goes there.
    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_family = "wasm")]
        if !self.links.draws(SettingsPage::Preferences)
            && let Some(path) = self.settings_path()
        {
            return crate::gateway::go(&path);
        }
        self.want_settings(SettingsPage::Preferences, cx);
        self.set_address(true);
    }

    /// Opens `page` of Settings, with no change to the address.
    pub(crate) fn want_settings(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.shell.close_menus();
        // A narrow window has room for the page or the list, as with a chat.
        self.list_open = false;
        if !self.settings.open {
            let over_channels = self.leave_channels();
            self.settings.open = true;
            self.settings.over_channels = over_channels;
            self.settings.wants_keys = true;
        }
        self.turn_to(page, cx);
        cx.notify();
    }

    /// Puts `page` in the column. One of the account's reads Gateway again each time it opens.
    fn turn_to(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        let page = if self.drawn_pages().contains(&page) {
            page
        } else {
            SettingsPage::Preferences
        };
        if self.settings.page != page {
            self.settings.fields.scroll().set_offset(point(px(0.), px(0.)));
        }
        self.settings.page = page;
        let account = self.account.clone();
        self.settings.view = match page {
            SettingsPage::Preferences => None,
            SettingsPage::Repositories => account.map(|account| repositories::build(account, cx)),
        };
    }

    /// Settings are no longer on screen. False: they were not.
    pub(crate) fn leave_settings(&mut self, cx: &mut Context<Self>) -> bool {
        self.settings.status.clear();
        self.settings.view = None;
        self.settings.fields.clear();
        self.settings.language.update(cx, |picker, cx| picker.leave(cx));
        std::mem::take(&mut self.settings.open)
    }

    /// "Back to app": the chat or the channel under Settings.
    pub(crate) fn close_settings(&mut self, cx: &mut Context<Self>) {
        if !self.leave_settings(cx) {
            return;
        }
        if self.settings.over_channels {
            self.want_channels(cx);
        } else {
            self.wants_caret = true;
        }
        self.list_open = false;
        self.set_address(true);
        cx.notify();
    }

    /// What has the keys in Settings while they are open.
    pub(crate) fn settings_keys(&self) -> Option<FocusHandle> {
        self.settings.open.then(|| self.settings.keys.clone())
    }

    /// Gives Settings the keys once they show, so Escape and Tab reach them.
    pub(crate) fn follow_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.open && std::mem::take(&mut self.settings.wants_keys) {
            self.clear_search_words(window, cx);
            // As on Desktop, Settings open with the keys in their search. On a phone that would raise its keyboard.
            if self.sidebar_open(window) && !narrow(window) {
                let words = self.settings.search.words.clone();
                words.update(cx, |words, cx| words.focus(window, cx));
            } else {
                window.focus(&self.settings.keys, cx);
            }
        }
    }

    /// What Preferences has under its title.
    fn render_preferences(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let narrow = narrow(window);
        let status = |anchor| self.settings.status.get(anchor);
        let wear = cx.listener(|this, choice: &ThemeChoice, _, cx| {
            let kept = save_theme(*choice);
            if kept.is_ok() {
                shell::wear_theme(*choice, cx);
            }
            this.changed(THEME, kept, cx);
        });
        let theme = v_flex()
            .child(
                h_flex()
                    .pt(px(20.))
                    .pb(px(10.))
                    .gap(px(16.))
                    .child(div().flex_1().text_size(px(13.)).child(tr("Theme")))
                    .children(status(THEME).and_then(|status| status.tag(palette))),
            )
            .child(theme_cards::render(
                shell::theme(cx),
                &self.settings.themes,
                palette,
                move |choice, window, cx| wear(&choice, window, cx),
            ))
            .children(
                status(THEME)
                    .and_then(RowStatus::failure)
                    .map(|why| kit::error_line(why, palette).mt(px(6.))),
            );
        // On a narrow window every choice is as wide as the screen.
        let width = (!narrow).then(|| {
            let pick = cx.listener(|this, next: &ChatWidth, _, cx| this.save_width(*next, cx));
            width_setting::render(
                &self.shown_width(window, cx),
                self.width_sliders(),
                None,
                status(WIDTH).and_then(RowStatus::failure),
                palette,
                move |next, window, cx| pick(&next, window, cx),
            )
            .pt(px(20.))
        });
        let language = language::render(
            &self.settings.language,
            status(LANGUAGE).and_then(|status| status.tag(palette)),
            status(LANGUAGE).and_then(RowStatus::failure),
            palette,
            cx,
        );
        let pick = cx.listener(|this, mode: &ReplyStreaming, _, cx| {
            let kept = save_replies(*mode);
            if kept.is_ok() {
                cx.set_global(Replies(*mode));
            }
            this.changed(REPLIES, kept, cx);
        });
        let replies = show_replies::render(
            replies(cx),
            None,
            status(REPLIES).and_then(|status| status.tag(palette)),
            status(REPLIES).and_then(RowStatus::failure),
            palette,
            move |mode, window, cx| pick(&mode, window, cx),
        );
        let motion = motion::render(
            nexus_desktop_ui::saved::saved().reduce_motion(),
            status(MOTION),
            palette,
            cx.listener(|this, on: &bool, _, cx| {
                let kept = zoom::set_reduce_motion(*on, cx);
                this.changed(MOTION, kept, cx);
            }),
        );
        let fields = self.settings.fields.clone();
        let theme = fields.field(THEME, theme, None, cx);
        let language = fields.field(LANGUAGE, language, None, cx);
        let motion = fields.field(MOTION, motion, None, cx);
        let replies = fields.field(REPLIES, replies, None, cx);
        let width = width.map(|width| fields.field(WIDTH, width, None, cx));
        v_flex()
            .child(kit::note(tr("Kept in this browser."), palette).pt(px(8.)))
            .child(theme)
            .child(language)
            .child(motion)
            .child(replies)
            .children(width)
    }

    /// The open page.
    pub(crate) fn render_settings(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let body = match &self.settings.view {
            Some(view) => div().pt(px(8.)).child(view.clone()),
            None => self.render_preferences(palette, window, cx),
        };
        let title = settings_pages::dest(self.settings.page).title();
        frame::page(narrow(window))
            .track_scroll(&self.settings.fields.scroll())
            .track_focus(&self.settings.keys)
            .key_context("Settings")
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" if !this.shell.has_menu() => this.close_settings(cx),
                    // The key the search shows. A field on the page keeps it.
                    "/" if this.settings.keys.is_focused(window) && this.sidebar_open(window) => {
                        let words = this.settings.search.words.clone();
                        words.update(cx, |words, cx| words.focus(window, cx));
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(kit::SETTINGS_COLUMN))
                    .mx_auto()
                    .child(frame::page_title(tr(title), palette))
                    .child(body),
            )
            .into_any_element()
    }

    /// Keeps `next` and draws every conversation with it.
    pub(crate) fn save_width(&mut self, next: ChatWidth, cx: &mut Context<Self>) {
        let kept = chat_width::set(next, cx);
        self.changed(WIDTH, kept, cx);
    }

    /// Says what happened to a change beside its control. "Saved" goes after a moment.
    fn changed(&mut self, anchor: &'static str, kept: Result<(), String>, cx: &mut Context<Self>) {
        let status = match kept {
            Ok(()) => RowStatus::Saved(Instant::now()),
            Err(error) => RowStatus::Failed(format!("{} {error}", tr("Not changed.")).into()),
        };
        self.report(anchor, status, cx);
    }

    fn report(&mut self, anchor: &'static str, status: RowStatus, cx: &mut Context<Self>) {
        if matches!(status, RowStatus::Saved(_)) {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVED_FOR).await;
                this.update(cx, |this, cx| {
                    let over = |status: &RowStatus| matches!(status, RowStatus::Saved(at) if at.elapsed() >= SAVED_FOR);
                    if this.settings.status.get(anchor).is_some_and(over) {
                        this.settings.status.remove(anchor);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        self.settings.status.insert(anchor, status);
        cx.notify();
    }

    /// Opens a page of Settings: here, or nexus.inc's with a full page load.
    pub(crate) fn open_page(&mut self, place: Place, cx: &mut Context<Self>) {
        match place {
            Place::Here(page) => {
                self.list_open = false;
                if page != self.settings.page {
                    self.turn_to(page, cx);
                    self.set_address(true);
                }
                cx.notify();
            }
            #[cfg(target_family = "wasm")]
            Place::Nexus(path) => {
                if let Some(org) = self.org.as_deref() {
                    crate::gateway::go(&self.links.workspace(org, path));
                }
            }
            #[cfg(not(target_family = "wasm"))]
            Place::Nexus(_) => {}
        }
    }

    /// Settings' list, in the sidebar's place. A page that nexus.inc draws has the arrow of a link that leaves.
    pub(crate) fn render_settings_list(
        &self,
        width: f32,
        palette: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = crate::shell::names(self.session());
        let account = self.session().and_then(|session| session.account.as_ref());
        let mut rows = div().id("settings-nav").track_scroll(&self.settings.list_scroll);
        let searches = self.settings.search.searches();
        if searches {
            rows = rows.children(self.render_found(palette, window, cx));
        }
        let parts = if searches {
            Vec::new()
        } else {
            settings_pages::rows(account, &self.drawn_pages())
        };
        for (ix, (part, pages)) in parts.into_iter().enumerate() {
            let label = match part {
                Part::You => {
                    let lead = frame::disc(panel::initials(&names.person), palette);
                    frame::part_label(lead.into_any_element(), tr("You"), SharedString::default(), palette)
                }
                Part::Org => {
                    let lead = if names.personal {
                        frame::icon16(Lucide::User, palette.icon).into_any_element()
                    } else {
                        frame::disc(panel::initials(&names.organization), palette).into_any_element()
                    };
                    let role = account.and_then(|account| account.role.as_deref()).unwrap_or_default();
                    let role = if names.personal { "" } else { frame::role_label(role) };
                    frame::part_label(lead, names.organization.clone(), tr(role), palette)
                }
            };
            rows = rows.child(label.when(ix > 0, |label| label.mt(px(16.))));
            for (dest, place) in pages {
                let id = format!("settings-nav-{}", dest.slug());
                let away = matches!(place, Place::Nexus(_));
                let here = place == Place::Here(self.settings.page);
                let row = frame::nav_row(
                    id.into(),
                    frame::dest_icon(dest),
                    tr(dest.title()),
                    here,
                    false,
                    palette,
                )
                .when(away, |row| row.child(glyph(Lucide::ArrowUpRight, palette.faint)));
                rows = rows.child(
                    focusable(row, palette).on_click(cx.listener(move |this, _, _, cx| this.open_page(place, cx))),
                );
            }
        }
        let back = frame::back(palette).on_click(cx.listener(|this, _, _, cx| this.close_settings(cx)));
        let ground = nexus_desktop_ui::frost::Look::now(&palette).panel;
        let search =
            frame::search_box(&self.settings.search.words, palette).debug_selector(|| "settings-search".into());
        frame::nav(back, Some(search), rows, ground, palette)
            .capture_key_down(cx.listener(Self::settings_list_key))
            .debug_selector(|| "settings-list".into())
            .w(px(width))
            .into_any_element()
    }
}
