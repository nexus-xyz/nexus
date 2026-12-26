//! When a theme's web page may open, and when the person must agree first.
//!
//! A theme's layout may open the browser at a page ([`crate::layout::Focus::url`]). A built-in theme, a catalog theme
//! from Nexus or a verified publisher ([`trusted`]), or one the person wrote on this device opens it as the layout says. Any other theme opens it only once the person agreed on
//! this device, to that theme as written and that page ([`ThemePage`]). A changed theme or page asks again.
//!
//! - A theme the person picks here asks first, with Apply and Cancel ([`Decision::Ask`]).
//! - A theme that arrives from the account (picked on another device) is worn, but its page stays closed. A small
//!   notice offers it, with Open and Not now ([`Decision::Offer`]). Not now keeps that version closed for good.
//!
//! A theme with no page asks nothing.

use serde_json::Value;

use crate::layout;

/// A theme's page, and what an answer about it covers: the theme's id, its content as written and the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePage {
    pub theme: String,
    /// The theme's name, for the notice.
    pub name: String,
    /// The theme as written ([`content_hash`]): a new version is a new question.
    pub hash: String,
    pub url: String,
    /// Whether the page opens when Nexus starts (`openOnStart`), or only when the person opens the browser.
    pub on_start: bool,
}

impl ThemePage {
    /// The page of `theme` (in the form the account keeps it) under `id`, when its layout opens the browser at one.
    pub fn of(id: &str, theme: &Value) -> Option<ThemePage> {
        let focus = layout::parse(theme.get("layout")?).ok()?.focus?;
        let url = focus.url.clone()?;
        let name = theme.get("name").and_then(Value::as_str).unwrap_or(id).trim();
        Some(ThemePage {
            theme: id.to_string(),
            name: name.to_string(),
            hash: content_hash(theme),
            on_start: focus.opens_on_start(),
            url,
        })
    }

    /// The page's host, as the notice shows it: never its path.
    pub fn host(&self) -> String {
        let host = layout::https_domain(&self.url).unwrap_or_default();
        host.strip_suffix('.').unwrap_or(&host).to_string()
    }
}

/// A short, stable fingerprint of `theme` as written (FNV-1a, 64 bits): it tells versions apart, nothing more.
pub fn content_hash(theme: &Value) -> String {
    let hash = theme.to_string().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// Whether a catalog theme's `trust` skips the question: Nexus's own (`nexus`) and `verified` do. A `community` theme,
/// or one with no trust value, is asked about. The web app follows the same rule.
pub fn trusted(trust: Option<&str>) -> bool {
    matches!(trust, Some("nexus" | "verified"))
}

/// What the person answered on this device about one [`ThemePage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Agreed,
    NotNow,
}

/// How the theme came to be worn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// The person picks it here.
    Picked,
    /// It came from the account: picked on another device, or before this device asked.
    Synced,
}

/// What to do about a theme's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Nothing to ask: no page, or one that does not open by itself.
    Nothing,
    /// The page opens as the layout says.
    Open,
    /// Ask before the theme is worn: Apply or Cancel.
    Ask,
    /// Wear the theme, keep the page closed, and offer it: Open or Not now.
    Offer,
    /// Wear the theme and keep the page closed: the person said Not now to this version.
    Closed,
}

/// What to do about `page`. `trusted`: a built-in theme, a catalog theme [`trusted`] vouches for, or the person's own
/// on this device. `answer`: what the
/// person answered on this device about this exact page, if anything.
pub fn decide(page: Option<&ThemePage>, trusted: bool, answer: Option<Answer>, arrival: Arrival) -> Decision {
    let Some(page) = page else {
        return Decision::Nothing;
    };
    if trusted || answer == Some(Answer::Agreed) {
        return Decision::Open;
    }
    match arrival {
        Arrival::Picked => Decision::Ask,
        // A page that waits for the browser opens nothing by itself.
        Arrival::Synced if !page.on_start => Decision::Nothing,
        Arrival::Synced if answer == Some(Answer::NotNow) => Decision::Closed,
        Arrival::Synced => Decision::Offer,
    }
}

#[cfg(test)]
#[path = "page_notice_tests.rs"]
mod tests;
