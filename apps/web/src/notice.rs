//! What the app says when something fails: one plain sentence, never a raw browser error or a page of HTML.

use nexus_protocol::error::ErrorObject;
use nexus_protocol_client::CallError;

use crate::gateway::Failure;

/// The sentence for a sign-in that failed. `online` is the browser's `navigator.onLine`.
pub fn explain(failure: &Failure, online: bool) -> String {
    match failure {
        Failure::SignedOut => "Your sign-in ended. Sign in again to keep going.".to_string(),
        Failure::NoAccess => "You don't have access to this organization.".to_string(),
        Failure::InviteRequired => "Nexus needs an invitation for this account.".to_string(),
        Failure::Missing => "This chat isn't here. It may have been deleted, or the link is wrong.".to_string(),
        Failure::Dropped if online => {
            "The connection dropped before the answer finished. Send again to retry.".to_string()
        }
        Failure::Dropped => "You went offline before the answer finished. Reconnect, then send again.".to_string(),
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

/// The sentence for a call that did not go through.
pub fn refused(error: &CallError) -> String {
    match error {
        CallError::Refused(error) => said(error),
        CallError::TooLarge { .. } => "This message is too long to send.".to_string(),
        CallError::Lost | CallError::TimedOut | CallError::NotConnected => network(true).to_string(),
        CallError::Unreadable(_) => BROKE.to_string(),
    }
}

/// The server's own words for `error`, when a person can read them.
pub fn said(error: &ErrorObject) -> String {
    readable(&error.message).unwrap_or_else(|| BROKE.to_string())
}

/// Why an answer failed, from the reason its turn ended with.
pub fn failed_answer(why: Option<&str>) -> String {
    why.and_then(readable)
        .unwrap_or_else(|| "Nexus couldn't finish this answer.".to_string())
}

const BROKE: &str = "Something went wrong at Nexus. Try again in a moment.";

/// The longest message shown as it is. A longer one is a trace or a page.
const LONGEST: usize = 300;

/// `message` as a sentence. None: it is no sentence for a person, such as a page of HTML or JSON.
fn readable(message: &str) -> Option<String> {
    let message = message.trim();
    let raw = message.is_empty()
        || message.len() > LONGEST
        || message.starts_with('[')
        || message.contains('{')
        || message.contains("</")
        || message.contains("<!")
        || message.contains('\n');
    if raw {
        return None;
    }
    let ends = message.ends_with(['.', '!', '?', '…']);
    Some(if ends {
        message.to_string()
    } else {
        format!("{message}.")
    })
}

fn network(online: bool) -> &'static str {
    if online {
        "Couldn't reach Nexus. Check your connection, then try again."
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

    #[test]
    fn the_servers_sentences_pass_and_its_raw_text_does_not() {
        let said = |message: &str| said(&ErrorObject::new("server_error", message));
        assert_eq!(
            said("You have reached your plan's limit"),
            "You have reached your plan's limit."
        );
        for raw in [
            "<!doctype html><html><body>502 Bad Gateway</body></html>",
            r#"{"error":"upstream"}"#,
            "thread panicked\nat main.rs:3",
            "",
        ] {
            assert_eq!(said(raw), BROKE, "{raw}");
        }
        assert_eq!(said(&"long ".repeat(100)), BROKE);
    }
}
