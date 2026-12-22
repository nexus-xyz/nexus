//! What the app says when something fails: one plain sentence, never a raw browser error or a page of HTML.

use nexus_desktop_protocol::words::{BROKE, UNREACHED, readable};
pub use nexus_desktop_protocol::words::{failed_answer, refused, said};

use crate::gateway::Failure;

/// The sentence for a sign-in that failed. `online` is the browser's `navigator.onLine`.
pub fn explain(failure: &Failure, online: bool) -> String {
    match failure {
        Failure::SignedOut => "Your sign-in ended. Sign in again to keep going.".to_string(),
        Failure::NoAccess => "You don't have access to this organization.".to_string(),
        Failure::InviteRequired => "Nexus needs an invitation for this account.".to_string(),
        Failure::Other(message) if is_network(message) => network(online).to_string(),
        Failure::Other(message) => readable(message).unwrap_or_else(|| BROKE.to_string()),
    }
}

/// Why something failed, with no advice: the app tries again by itself.
pub fn cause(failure: &Failure) -> String {
    let message = match failure {
        Failure::Other(message) if !is_network(message) => readable(message),
        _ => None,
    };
    message.unwrap_or_else(|| "Couldn't reach Nexus.".to_string())
}

fn network(online: bool) -> &'static str {
    if online {
        UNREACHED
    } else {
        "You're offline. Reconnect, then try again."
    }
}

/// A failed `fetch`. The gateway module passes the browser's error on as its debug text, such as
/// `JsValue(TypeError: Failed to fetch ...)`.
fn is_network(message: &str) -> bool {
    message.starts_with("JsValue(")
        || ["Failed to fetch", "NetworkError", "network error", "Load failed"]
            .iter()
            .any(|sign| message.contains(sign))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_fetch_reads_as_a_connection_problem() {
        let failure =
            Failure::Other("JsValue(TypeError: Failed to fetch\nTypeError: Failed to fetch\n    at x)".into());
        assert_eq!(
            explain(&failure, true),
            "Couldn't reach Nexus. Check your connection, then try again."
        );
        assert_eq!(explain(&failure, false), "You're offline. Reconnect, then try again.");
        assert_eq!(cause(&failure), "Couldn't reach Nexus.");
        // Firefox and Safari word it differently.
        let firefox = Failure::Other("TypeError: NetworkError when attempting to fetch resource.".into());
        assert_eq!(explain(&firefox, true), network(true));
    }
}
