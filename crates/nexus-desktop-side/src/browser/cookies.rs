//! "Import sign-ins": the sites' cookies, copied from a browser profile on this computer into the website profile of
//! the Nexus sign-in (`nexus_browser::profile`), which every browser of that sign-in on this computer shares. Finding
//! the profiles, listing their sites and reading their cookies is `nexus_browser::cookies`. This holds what the form
//! shows and decides; the form is `cookie_form.rs`. The browser writes the cookies into the engine's store through
//! the page's DevTools Protocol (`Network.setCookie`).

use std::collections::HashSet;

use nexus_browser::cookies::listing::Site;
use nexus_browser::cookies::{Cookie, SameSite, matches};
use serde_json::{Value, json};

/// The form's foot while it picks: who can use what it copies.
pub const STAYS: &str = "Stays on this computer, for your sessions and the agents you let browse.";
/// What the import says when no tab has a page to write through.
pub const NO_PAGE: &str = "Open a page in this session's Browser first.";

/// The foot with every site picked: the one thing to know before granting them all.
pub fn all_note(sites: usize) -> String {
    format!("Agents you let browse can act as you on all {sites} sites.")
}

/// The site to suggest for the page shown: its host without `www.`, or nothing for a blank tab or a local server.
pub fn site_of(address: &str) -> String {
    let Some(host) = url::Url::parse(address)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
    else {
        return String::new();
    };
    if host == "localhost" || host.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') {
        return String::new();
    }
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

/// A browser profile and the sites it holds cookies for, or why they could not be listed.
#[derive(Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub sites: Result<Vec<Site>, String>,
}

impl Profile {
    /// The browser's name and the profile's, apart: `Chrome · Ruy` gives `("Chrome", "Ruy")`.
    pub fn names(&self) -> (&str, &str) {
        self.name.split_once(" · ").unwrap_or((self.name.as_str(), ""))
    }
}

/// The profiles found, as the form lists them.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub supported: bool,
    pub profiles: Vec<Profile>,
    pub warnings: Vec<String>,
}

/// Look for the profiles under the person's home folder, and list each one's sites. It reads host names and counts
/// only, no cookie value, so the keyring is never asked.
pub fn discover() -> Sources {
    let found = nexus_browser::cookies::sources::discover_here().unwrap_or_default();
    Sources {
        supported: cfg!(any(target_os = "linux", target_os = "macos")),
        profiles: found
            .sources
            .iter()
            .map(|source| Profile {
                id: source.id.clone(),
                name: source.name.clone(),
                sites: source.sites(),
            })
            .collect(),
        warnings: found.warnings,
    }
}

/// An empty discovery is conclusive only when no browser failed to read.
pub fn source_notice(found: &Sources) -> Option<&'static str> {
    if !found.supported {
        return Some("Importing sign-ins is available on macOS and Linux.");
    }
    if !found.profiles.is_empty() || !found.warnings.is_empty() {
        return None;
    }
    Some(
        "No Chrome, Chromium, Brave, Edge or Firefox profile on this computer. Nexus looked in their usual, Flatpak and Snap folders.",
    )
}

/// The site the page on screen belongs to, among `sites`: the one whose import reaches it.
pub fn page_site(sites: &[Site], page: &str) -> Option<usize> {
    if page.is_empty() {
        return None;
    }
    sites
        .iter()
        .position(|site| matches(page, std::slice::from_ref(&site.name)))
}

/// The rows to show for `query`, in order: the page's site first, then the others as listed. A query keeps the sites
/// whose name or hosts contain it.
pub fn shown(sites: &[Site], page: Option<usize>, query: &str) -> Vec<usize> {
    let query = query.trim().to_ascii_lowercase();
    let hit = |site: &Site| {
        query.is_empty() || site.name.contains(&query) || site.hosts.iter().any(|host| host.contains(&query))
    };
    page.into_iter()
        .chain((0..sites.len()).filter(|index| Some(*index) != page))
        .filter(|index| hit(&sites[*index]))
        .collect()
}

/// The hosts a site's row names after it, short: `studio.youtube.com` under `youtube.com` gives `studio`.
pub fn host_hint(site: &Site) -> String {
    let suffix = format!(".{}", site.name);
    site.hosts
        .iter()
        .map(|host| host.strip_suffix(&suffix).unwrap_or(host))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A round check's state: none, some or every row picked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Off,
    Part,
    On,
}

/// The "All sites" check, for `picked` of `total`.
pub fn all_mark(picked: usize, total: usize) -> Mark {
    match picked {
        0 => Mark::Off,
        picked if picked >= total => Mark::On,
        _ => Mark::Part,
    }
}

/// The primary button's label for `picked` sites.
pub fn import_label(picked: usize) -> String {
    match picked {
        0 => "Import".into(),
        1 => "Import 1 site".into(),
        picked => format!("Import {picked} sites"),
    }
}

/// What a profile gave for the sites picked, before it is written: each cookie with the index of its site.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub cookies: Vec<(usize, Cookie)>,
    pub sites: Vec<String>,
    /// The sites with a cookie that could not be decrypted.
    pub undecrypted: HashSet<usize>,
    pub warning: Option<String>,
}

/// Read the cookies of `sites` (site names from the list) in profile `source`. The keyring may ask the person (the
/// macOS Keychain's prompt), so this runs off the UI thread.
pub fn read(source: &str, sites: Vec<String>) -> Result<Read, String> {
    let found = nexus_browser::cookies::sources::discover_here().unwrap_or_default();
    let source = found.select(Some(source))?;
    let read = source.read(&sites)?;
    Ok(attribute(read, sites))
}

/// Give each cookie, and each failure, the first picked site it belongs to. A parent's domain cookie can reach two
/// picked sites; one copy of it serves both.
pub fn attribute(read: nexus_browser::cookies::Read, sites: Vec<String>) -> Read {
    let site_of = |host: &str| sites.iter().position(|site| matches(host, std::slice::from_ref(site)));
    Read {
        cookies: read
            .cookies
            .into_iter()
            .filter_map(|cookie| site_of(&cookie.domain).map(|site| (site, cookie)))
            .collect(),
        undecrypted: read.undecrypted.iter().filter_map(|host| site_of(host)).collect(),
        warning: read.warning,
        sites,
    }
}

/// How one site's import ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Waiting for its cookies to be written.
    Waiting,
    /// This many cookies set.
    Copied(usize),
    /// None set, and some could not be decrypted.
    Failed,
    /// None to copy.
    Nothing,
}

/// Each site's outcome once the writes ended: `set` holds how many cookies the engine set per site.
pub fn outcomes(read: &Read, set: &[usize]) -> Vec<Outcome> {
    (0..read.sites.len())
        .map(|site| match set.get(site).copied().unwrap_or(0) {
            0 if read.undecrypted.contains(&site) => Outcome::Failed,
            0 => Outcome::Nothing,
            count => Outcome::Copied(count),
        })
        .collect()
}

/// The finished form's title.
pub fn headline(outcomes: &[Outcome]) -> String {
    let copied = outcomes
        .iter()
        .filter(|outcome| matches!(outcome, Outcome::Copied(_)))
        .count();
    match (copied, outcomes.len()) {
        (0, _) => "No sign-ins imported".into(),
        (1, 1) => "Signed in to 1 site".into(),
        (copied, total) if copied == total => format!("Signed in to {total} sites"),
        (copied, total) => format!("Signed in to {copied} of {total} sites"),
    }
}

/// A row's words for its outcome.
pub fn outcome_label(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Waiting => "copying".into(),
        Outcome::Copied(1) => "1 cookie".into(),
        Outcome::Copied(count) => format!("{count} cookies"),
        Outcome::Failed => "could not be read".into(),
        Outcome::Nothing => "nothing to copy".into(),
    }
}

/// Why sites failed, under the list: the keyring's own words when it was the cause.
pub fn failure_note(read: &Read, outcomes: &[Outcome]) -> Option<String> {
    if !outcomes.contains(&Outcome::Failed) {
        return None;
    }
    Some(
        read.warning
            .clone()
            .unwrap_or_else(|| "Some cookies could not be decrypted with this browser's key.".into()),
    )
}

/// The DevTools message that sets `cookie` in the engine's store. A domain cookie (`.example.com`) keeps its domain,
/// so its subdomains get it; a host-only one is set for its address, so they do not.
pub fn set_cookie(id: u64, cookie: &Cookie) -> String {
    let mut params = json!({
        "name": cookie.name,
        "value": cookie.value,
        "path": cookie.path,
        "secure": cookie.secure,
        "httpOnly": cookie.http_only,
    });
    if cookie.domain.starts_with('.') {
        params["domain"] = json!(cookie.domain);
    } else {
        let scheme = if cookie.secure { "https" } else { "http" };
        params["url"] = json!(format!("{scheme}://{}{}", cookie.domain, cookie.path));
    }
    if let Some(expires) = cookie.expires {
        params["expires"] = json!(expires);
    }
    if let Some(same_site) = cookie.same_site {
        params["sameSite"] = json!(match same_site {
            SameSite::None => "None",
            SameSite::Lax => "Lax",
            SameSite::Strict => "Strict",
        });
    }
    json!({ "id": id, "method": "Network.setCookie", "params": params }).to_string()
}

/// The answer to a [`set_cookie`] message: its id, and whether the cookie was set.
pub fn set_answer(message: &str) -> Option<(u64, bool)> {
    let message: Value = serde_json::from_str(message).ok()?;
    let id = message.get("id")?.as_u64()?;
    let set = message
        .get("result")
        .is_some_and(|result| result.get("success").and_then(Value::as_bool) != Some(false));
    Some((id, set))
}

#[cfg(test)]
#[path = "cookies_tests.rs"]
mod tests;
