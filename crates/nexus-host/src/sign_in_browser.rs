//! A cloud machine's browser: a command on the machine opens a web page, such as a CLI's sign-in, in the session's
//! browser in the person's Nexus app (nexus-workbench's `browser_routing::sign_in`).
//!
//! - The host installs a shim in `~/.local/bin` ([`shim`]): `nexus-browser`, and `xdg-open`, `www-browser`,
//!   `x-www-browser` and `sensible-browser` where the machine has none of its own. `BROWSER` names it.
//! - The shim runs `nexus-host open-url <link>` ([`open_url`]), which asks the host over `run/browser.sock`, a 0600
//!   socket: one JSON line, `{"url"}`, and one back, `{"opened", "message"?}`.
//! - The host finds the command that asked from the socket's peer, and Nexus's gate decides. Then it opens a prompt of
//!   the session for an app that offers `signIn`, and answers the shim at once, as a desktop's opener returns before
//!   the page shows. The shim prints the link in any case: when no app opens it, the person opens it themselves.
//! - When the link names a loopback `redirect_uri`, the app answers with the tab's request to it, and the host sends that
//!   request to the port on this machine ([`replay`]). The prompt then closes ([`left`] keeps it from staying open across
//!   a stop of the host).

/// The file in the host's folder that says the shim is installed: an agent's `BROWSER` names it then.
pub const MARKER: &str = "browser-shim";
/// The shim's name in `~/.local/bin`.
pub const SHIM: &str = "nexus-browser";

#[cfg(unix)]
pub(crate) mod flow;
#[cfg(unix)]
mod left;
#[cfg(unix)]
mod open_url;
#[cfg(unix)]
mod replay;
#[cfg(unix)]
mod shim;

#[cfg(unix)]
pub(crate) use flow::Opener;
#[cfg(unix)]
pub use open_url::command as open_url;
#[cfg(unix)]
pub use shim::install;

/// The socket the shim asks the host on.
#[cfg(unix)]
fn socket(paths: &crate::files::Paths) -> std::path::PathBuf {
    paths.run().join("browser.sock")
}

/// What the host answers the shim.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Answer {
    opened: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
}
