//! What the app says when something fails: one plain sentence, never a raw browser error.

use crate::gateway::Failure;

/// The sentence for `failure`. `online` is the browser's `navigator.onLine`.
pub fn explain(failure: &Failure, online: bool) -> String {
    match failure {
        Failure::SignedOut => "Your sign-in ended. Sign in again to keep going.".to_string(),
        Failure::NoAccess => "You don't have access to this organization.".to_string(),
        Failure::InviteRequired => "Nexus needs an invitation for this account.".to_string(),
        Failure::Missing => "This chat isn't here. It may have been deleted, or the link is wrong.".to_string(),
        Failure::Dropped => dropped(online).to_string(),
        Failure::Other(message) if is_network(message) => network(online).to_string(),
        // Gateway's own sentence.
        Failure::Other(message) => message.clone(),
    }
}

/// The sentence when an answer stops before its end.
pub fn dropped(online: bool) -> &'static str {
    if online {
        "The connection dropped before the answer finished. Send again to retry."
    } else {
        "You went offline before the answer finished. Reconnect, then send again."
    }
}

fn network(online: bool) -> &'static str {
    if online {
        "Couldn't reach Nexus. Check your connection, then try again."
    } else {
        "You're offline. Reconnect, then try again."
    }
}

/// A failed `fetch` or a broken stream. The gateway module passes the browser's error on as its debug text, such as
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
        // Firefox and Safari word it differently.
        let firefox = Failure::Other("TypeError: NetworkError when attempting to fetch resource.".into());
        assert_eq!(explain(&firefox, true), network(true));
    }

    #[test]
    fn a_dropped_answer_says_to_send_again() {
        assert_eq!(
            explain(&Failure::Dropped, true),
            "The connection dropped before the answer finished. Send again to retry."
        );
        assert_eq!(
            explain(&Failure::Dropped, false),
            "You went offline before the answer finished. Reconnect, then send again."
        );
    }

    #[test]
    fn gateway_sentences_pass_through() {
        let failure = Failure::Other("You have reached your plan's limit.".into());
        assert_eq!(explain(&failure, true), "You have reached your plan's limit.");
    }
}
