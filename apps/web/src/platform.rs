//! The browser as the interface's platform (`ui/platform.rs`): cloud sessions only, so no local machine, CEF or
//! microphone, and the choices in the page's `localStorage` ([`crate::saved`]). [`crate::start`] installs it.

use nexus_desktop_ui::palette::ThemeChoice;
use nexus_desktop_ui::platform::{Capabilities, Platform};
use nexus_desktop_ui::saved::Saved;
use nexus_session_types::reply_reveal::ReplyStreaming;

use crate::saved::{Shelf, Stored};

/// The `localStorage` key that holds the choices.
const KEY: &str = "nexus.settings";
/// The theme's own key, which nexus.inc's React pages share (`boot.js` reads it too).
const THEME: &str = "nexus.theme";

const FULL: &str = "the browser's storage for this page is full or blocked";

/// The page's `localStorage`. A page that blocks storage (some private windows) keeps nothing.
struct LocalStorage;

impl LocalStorage {
    fn storage() -> Result<web_sys::Storage, String> {
        web_sys::window()
            .ok_or("no window")?
            .local_storage()
            .map_err(|_| "the browser blocks this page's storage")?
            .ok_or_else(|| "the browser gives this page no storage".into())
    }
}

impl Shelf for LocalStorage {
    fn read(&self) -> Option<String> {
        Self::storage().ok()?.get_item(KEY).ok()?
    }
    fn write(&self, text: &str) -> Result<(), String> {
        Self::storage()?.set_item(KEY, text).map_err(|_| FULL.into())
    }
    fn read_theme(&self) -> Option<String> {
        Self::storage().ok()?.get_item(THEME).ok()?
    }
    fn write_theme(&self, theme: Option<&str>) -> Result<(), String> {
        let storage = Self::storage()?;
        match theme {
            Some(theme) => storage.set_item(THEME, theme),
            None => storage.remove_item(THEME),
        }
        .map_err(|_| FULL.into())
    }
}

static STORE: Stored<LocalStorage> = Stored(LocalStorage);

struct Browser;

impl Platform for Browser {
    fn capabilities(&self) -> Capabilities {
        Capabilities::BROWSER
    }
    fn saved(&self) -> &'static dyn Saved {
        &STORE
    }
}

/// Install [`Browser`] as the interface's platform, before the ui reads a choice.
pub fn install() {
    nexus_desktop_ui::platform::install(&Browser);
}

/// "Show replies", as kept in this browser.
pub fn replies() -> ReplyStreaming {
    STORE.replies()
}

pub fn save_replies(mode: ReplyStreaming) -> Result<(), String> {
    STORE.save_replies(mode)
}

pub fn save_theme(choice: ThemeChoice) -> Result<(), String> {
    STORE.save_theme(choice)
}
