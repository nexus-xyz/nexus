//! What one yes for the agent's browser covers: a site. A site is the registrable domain of the page's address (its
//! eTLD+1, by the public suffix list), so `mail.example.com` and `example.com` are one site, and http, https and the
//! port make no difference. On a host such as `github.io` each name belongs to someone else, and the list says so:
//! `alice.github.io` is not `bob.github.io`. Every server on this computer is one site, [`THIS_COMPUTER`]: `localhost`
//! and `*.localhost`, `127.0.0.0/8`, `::1` and the unspecified address, on any port. Any other IP address is a site of
//! its own.
//!
//! The browser compares hosts, not sites ([`host_of`]): it needs no list, and a page on a host the engine has not
//! checked is never read or driven.

use std::net::IpAddr;

use url::{Host, Url};

/// The one site of every server on this computer, as the person reads it.
pub const THIS_COMPUTER: &str = "this computer";

/// A site, as [`site_of`] gives it. Its text is also what the person reads.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Site(String);

impl Site {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Site {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The address `text`, when it is an HTTP or HTTPS address with a host.
fn web(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host().is_some()).then_some(url)
}

/// The site of the page at `url`. None: no website, such as `about:blank` or `file:`.
pub fn site_of(url: &str) -> Option<Site> {
    let url = web(url)?;
    let site = match url.host()? {
        Host::Ipv4(ip) => ip_site(IpAddr::V4(ip)),
        Host::Ipv6(ip) => ip_site(IpAddr::V6(ip)),
        Host::Domain(name) => {
            let name = name.trim_end_matches('.');
            if name.is_empty() {
                return None;
            }
            if name == "localhost" || name.ends_with(".localhost") {
                THIS_COMPUTER.to_owned()
            } else {
                // A name that is itself a public suffix, or has one label, is a site of its own.
                psl::domain_str(name).unwrap_or(name).to_owned()
            }
        }
    };
    Some(Site(site))
}

fn ip_site(ip: IpAddr) -> String {
    if ip.is_loopback() || ip.is_unspecified() {
        THIS_COMPUTER.to_owned()
    } else {
        match ip {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        }
    }
}

/// The host of the page at `url`, with its port when it is not the default one: what a browser's `URL.host` says,
/// lowercase and in punycode. The browser compares the host of its tab with these.
pub fn host_of(url: &str) -> Option<String> {
    let url = web(url)?;
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

/// The site of a host that [`host_of`] gave.
pub fn site_of_host(host: &str) -> Option<Site> {
    site_of(&format!("http://{host}/"))
}

#[cfg(test)]
#[path = "site_tests.rs"]
mod tests;
