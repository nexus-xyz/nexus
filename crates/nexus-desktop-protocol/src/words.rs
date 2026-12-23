//! What an app says when Nexus refuses something: one plain sentence, never a trace or a page of HTML.

use nexus_protocol::error::ErrorObject;
use nexus_protocol_client::CallError;

/// What to say when nothing better is known.
pub const BROKE: &str = "Something went wrong at Nexus. Try again in a moment.";
/// What to say when a call got no answer.
pub const UNREACHED: &str = "Couldn't reach Nexus. Check your connection, then try again.";

/// The sentence for a call that did not go through.
pub fn refused(error: &CallError) -> String {
    match error {
        CallError::Refused(error) => said(error),
        CallError::TooLarge { .. } => "This message is too long to send.".to_string(),
        CallError::Lost | CallError::TimedOut | CallError::NotConnected => UNREACHED.to_string(),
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

/// The longest message shown as it is. A longer one is a trace or a page.
const LONGEST: usize = 300;

/// `message` as a sentence. None: it is no sentence for a person, such as a page of HTML or JSON.
pub fn readable(message: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
