//! Where the interface runs: Nexus Desktop on a computer, or the browser app (`apps/web`). Views ask [`capabilities`]
//! what this place offers, and hide what it lacks, so the same view code serves both. Each app installs its own at
//! start ([`install`]): Desktop's is `nexus_desktop_services::ui_platform`.
//!
//! What GPUI already gives on both stays with GPUI: links open with `App::open_url` (through
//! [`crate::external_link`]), and the clipboard is `App::write_to_clipboard`. This names only what differs.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::saved::{self, Saved};

/// What the interface asks of the place it runs in.
pub trait Platform: Send + Sync {
    /// What this place offers.
    fn capabilities(&self) -> Capabilities;
    /// Where the interface's choices are kept: settings files on Desktop, the browser's storage on the web.
    fn saved(&self) -> &'static dyn Saved;
}

/// What a place offers beyond GPUI. Desktop offers all of it; the browser, none of it yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// This computer runs Code sessions, terminals and local files, so local sessions, machines and folders show.
    pub local_machine: bool,
    /// Web pages draw inside the window (CEF): the Browser tab, pages and rich text.
    pub embedded_web: bool,
    /// A microphone the app opens itself, for voice and dictation.
    pub microphone: bool,
    /// The clipboard reads at once (`App::read_from_clipboard`). The browser reads it later, after the person allows it.
    pub clipboard_reads_at_once: bool,
}

impl Capabilities {
    /// Nexus Desktop on a computer.
    pub const DESKTOP: Capabilities = Capabilities {
        local_machine: true,
        embedded_web: true,
        microphone: true,
        clipboard_reads_at_once: true,
    };
    /// The browser app: cloud sessions only, through Gateway.
    pub const BROWSER: Capabilities = Capabilities {
        local_machine: false,
        embedded_web: false,
        microphone: false,
        clipboard_reads_at_once: false,
    };
}

static PLATFORM: OnceLock<&'static dyn Platform> = OnceLock::new();

/// Run on `platform` from now on, and keep the interface's choices in its store ([`saved::install`]). The first
/// install wins; call it at start, before the ui reads a choice.
pub fn install(platform: &'static dyn Platform) {
    saved::install(platform.saved());
    PLATFORM.get_or_init(|| platform);
}

/// The installed platform's offers. Until one is installed (a test), Desktop's, so views draw as they always have.
pub fn capabilities() -> Capabilities {
    PLATFORM
        .get()
        .map_or(Capabilities::DESKTOP, |platform| platform.capabilities())
}

/// The icons behind [`crate::file_mark::FileMark`]: the Files tab's, by the file's type.
#[cfg(not(target_family = "wasm"))]
pub(crate) mod file_glyph {
    use gpui_kit::*;

    pub(crate) use crate::file_icons::FileIcon as Glyph;
    use crate::palette::Palette;

    pub(crate) fn file(path: &str) -> Glyph {
        Glyph::file(path)
    }

    pub(crate) fn folder(path: &str) -> Glyph {
        Glyph::folder(path, false)
    }

    pub(crate) fn draw(glyph: Glyph, size: Pixels, palette: Palette) -> AnyElement {
        img(glyph.asset(palette.dark)).flex_none().size(size).into_any_element()
    }
}

/// The icons behind [`crate::file_mark::FileMark`]: one for every file and one for every folder. The drawings of
/// `file_icons` would be a sixth of the browser app's download.
#[cfg(target_family = "wasm")]
pub(crate) mod file_glyph {
    pub(crate) use gpui_kit::assets::IconName as Glyph;
    use gpui_kit::*;

    use crate::palette::Palette;

    pub(crate) fn file(_: &str) -> Glyph {
        Glyph::File
    }

    pub(crate) fn folder(_: &str) -> Glyph {
        Glyph::Folder
    }

    pub(crate) fn draw(glyph: Glyph, size: Pixels, palette: Palette) -> AnyElement {
        crate::buttons::glyph(glyph, palette.icon).size(size).into_any_element()
    }
}

/// A page has no `file://` paths to read: a browser hands copied files over as their bytes.
#[cfg(target_family = "wasm")]
pub(crate) fn file_uris(_text: &str) -> Option<Vec<PathBuf>> {
    None
}

/// The paths of a `text/uri-list`: every line a `file://` address (`#` lines are comments). `None` for other text.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn file_uris(text: &str) -> Option<Vec<PathBuf>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    if lines.is_empty() {
        return None;
    }
    lines
        .iter()
        .map(|line| {
            line.starts_with("file://")
                .then(|| url::Url::parse(line).ok()?.to_file_path().ok())
                .flatten()
        })
        .collect()
}
