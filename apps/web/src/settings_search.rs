//! The search over Settings' list, as Desktop's: it takes the keys as Settings open, Up and Down pick a result, Enter opens
//! it, and Escape clears the words, then leaves. What it finds is in `settings_pages.rs`.

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_settings::frame;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::picker_navigation;

use crate::app::{NexusWeb, narrow};
use crate::settings;
use crate::settings_pages::{Found, Place, find};

pub(crate) struct Search {
    pub(crate) words: Entity<InputState>,
    /// The words as last read: the field also tells when nothing changed.
    query: String,
    picked: usize,
    _heard: Subscription,
}

impl Search {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<NexusWeb>) -> Search {
        let words = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search settings")));
        let heard = cx.subscribe_in(
            &words,
            window,
            |this, words, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let value = words.read(cx).value().to_string();
                    let search = &mut this.settings.search;
                    if picker_navigation::query_changed(&mut search.query, &value) {
                        search.picked = 0;
                        this.settings.list_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { .. } => {
                    let found = this.found(window);
                    let at = picker_navigation::clamp(this.settings.search.picked, found.len());
                    if let Some(one) = found.get(at) {
                        this.open_found(one, cx);
                    }
                }
                _ => {}
            },
        );
        Search {
            words,
            query: String::new(),
            picked: 0,
            _heard: heard,
        }
    }

    /// The person looks for something: the results are in the list's place.
    pub(crate) fn searches(&self) -> bool {
        !self.query.trim().is_empty()
    }
}

impl NexusWeb {
    fn found(&self, window: &Window) -> Vec<Found> {
        let account = self.session().and_then(|session| session.account.as_ref());
        find(
            &self.settings.search.query,
            account,
            settings::drawn(narrow(window)),
            &self.drawn_pages(),
        )
    }

    pub(crate) fn clear_search_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.search.query.clear();
        self.settings.search.picked = 0;
        self.settings
            .search
            .words
            .update(cx, |words, cx| words.set_value("", window, cx));
        cx.notify();
    }

    /// Up, Down and Escape in the list, before the field sees them.
    pub(crate) fn settings_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.modified() || self.shell.has_menu() {
            return;
        }
        match key.key.as_str() {
            "up" | "down" if self.settings.search.searches() => {
                let count = self.found(window).len();
                let search = &mut self.settings.search;
                search.picked = picker_navigation::step(search.picked, count, key.key == "down");
                self.settings.list_scroll.scroll_to_item(search.picked);
                cx.notify();
            }
            "escape" if self.settings.search.searches() => self.clear_search_words(window, cx),
            "escape" => self.close_settings(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Opens what a search found. The words stay, so the next result is one press away.
    fn open_found(&mut self, found: &Found, cx: &mut Context<Self>) {
        if let (Place::Here(_), Some(anchor)) = (found.place, found.anchor) {
            self.settings.fields.request(anchor);
        }
        self.open_page(found.place, cx);
    }

    pub(crate) fn render_found(&self, palette: Palette, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let found = self.found(window);
        if found.is_empty() {
            let none = div()
                .px(px(8.))
                .py(px(6.))
                .text_size(px(13.))
                .text_color(palette.faint)
                .child(tr("No settings match."));
            return vec![none.into_any_element()];
        }
        let picked = picker_navigation::clamp(self.settings.search.picked, found.len());
        let rows = found.into_iter().enumerate().map(|(ix, one)| {
            let away = matches!(one.place, Place::Nexus(_));
            frame::hit_row(ix, one.label, one.on.into(), ix == picked, false, away, palette)
                .debug_selector(move || format!("settings-hit-{ix}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.search.picked = ix;
                    this.open_found(&one, cx);
                }))
                .into_any_element()
        });
        rows.collect()
    }
}
