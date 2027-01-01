//! The link a command on a cloud machine asks to open ([`Link::parse`]), and the loopback address its sign-in sends
//! the browser back to ([`Callback`]).
//!
//! A CLI that signs in with OAuth listens on a port of the machine and names it in the link's `redirect_uri`, such as
//! `http://localhost:8085/`. The page opens in the person's app on another computer, so that address does not reach the
//! CLI there. The app catches the tab's request to it, and the host sends that one request to the port on the machine.

use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::browser_routing::site::{self, Site, THIS_COMPUTER};

/// The longest link Nexus opens.
pub const MAX_LINK: usize = 8192;

/// A web link that a command asked to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The link as the command gave it.
    pub url: String,
    pub site: Site,
    /// Where the sign-in sends the browser back, when it is a loopback address on the machine.
    pub callback: Option<Callback>,
}

/// A loopback address on the machine that a sign-in sends the browser back to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Callback {
    pub port: u16,
    /// The path of the `redirect_uri`. A request to this path, or under it, is the callback.
    pub path: String,
}

impl Link {
    /// The link in `text`, or why Nexus does not open it.
    pub fn parse(text: &str) -> Result<Link, String> {
        const NOT_A_LINK: &str = "This is not a web link.";
        let text = text.trim();
        if text.is_empty() || text.len() > MAX_LINK || text.chars().any(char::is_control) {
            return Err(NOT_A_LINK.into());
        }
        let url = Url::parse(text).map_err(|_| NOT_A_LINK.to_owned())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("Nexus opens only web links (http and https) in the session's browser.".into());
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err("Nexus does not open a link with a user name or a password in it.".into());
        }
        let site = site::site_of(url.as_str()).ok_or_else(|| NOT_A_LINK.to_owned())?;
        if site.as_str() == THIS_COMPUTER {
            return Err(
                "This link is a server on the cloud machine. Open its port with Preview in the Nexus app.".into(),
            );
        }
        Ok(Link {
            url: text.to_owned(),
            site,
            callback: callback(&url),
        })
    }
}

impl Callback {
    /// Whether a request to `url` is this callback: http, a loopback host, this port, and this path or one under it.
    pub fn matches(&self, url: &Url) -> bool {
        url.scheme() == "http"
            && url.port() == Some(self.port)
            && url.username().is_empty()
            && url.password().is_none()
            && url.host().is_some_and(|host| loopback(&host))
            && under(url.path(), &self.path)
    }
}

/// The loopback address in the link's one `redirect_uri`, with its port. None for no such parameter, for more than
/// one, and for any other address.
fn callback(url: &Url) -> Option<Callback> {
    let mut redirects = url
        .query_pairs()
        .filter(|(key, _)| key == "redirect_uri")
        .map(|(_, value)| value.into_owned());
    let redirect = redirects.next()?;
    if redirects.next().is_some() {
        return None;
    }
    let redirect = Url::parse(&redirect).ok()?;
    let local = redirect.scheme() == "http"
        && redirect.username().is_empty()
        && redirect.password().is_none()
        && redirect.host().is_some_and(|host| loopback(&host));
    if !local {
        return None;
    }
    Some(Callback {
        port: redirect.port()?,
        path: redirect.path().to_owned(),
    })
}

fn loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(name) => name.eq_ignore_ascii_case("localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    }
}

/// Whether `path` is `base` or a path under it.
fn under(path: &str, base: &str) -> bool {
    let base = base.trim_end_matches('/');
    path == base || path.strip_prefix(base).is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
