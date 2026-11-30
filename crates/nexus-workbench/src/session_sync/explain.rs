//! Session sync's fixed error texts, said for a person: what happened and what to do. The fixed texts stay as they are
//! for logs and tests; a page shows [`explain`]'s line instead.

use super::gateway::{NOT_A_PERSON, UNREACHABLE};
use super::trust::{APPROVER_UNCONFIRMED, CHAIN_BROKEN, NOT_TRUSTED, ROOT_CHANGED};

/// A person's line for `error`. A text with no line of its own loses the `session sync:` prefix and starts with a
/// capital letter.
pub fn explain(error: &str) -> String {
    let line = match error {
        NOT_TRUSTED => {
            "This computer is still connecting to your account. Open Settings › Devices to check it, then press Refresh."
        }
        APPROVER_UNCONFIRMED => "Confirm this computer's approver in Settings › Devices, then press Refresh.",
        CHAIN_BROKEN => {
            "This computer's approval does not verify. Revoke it in Settings › Devices on another computer, then set it \
             up again."
        }
        ROOT_CHANGED => "A teammate's first device changed. A member must confirm it in Settings › Devices.",
        UNREACHABLE => "Nexus can't reach your account right now. Check your connection, then press Refresh.",
        NOT_A_PERSON => "Sign in with your own account to use remote control. An API key can't connect computers.",
        other => return plain(other),
    };
    line.to_string()
}

fn plain(error: &str) -> String {
    let rest = error.strip_prefix("session sync: ").unwrap_or(error);
    let mut chars = rest.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_untrusted_device_error_says_what_to_do() {
        let line = explain(NOT_TRUSTED);
        assert!(!line.contains("session sync"), "{line}");
        assert!(
            line.contains("Settings › Devices") && line.contains("Refresh"),
            "{line}"
        );
    }

    #[test]
    fn every_fixed_text_gets_a_line_without_the_prefix() {
        for error in [
            NOT_TRUSTED,
            APPROVER_UNCONFIRMED,
            CHAIN_BROKEN,
            ROOT_CHANGED,
            UNREACHABLE,
            NOT_A_PERSON,
        ] {
            let line = explain(error);
            assert!(!line.starts_with("session sync"), "{error} -> {line}");
            assert_ne!(line, error);
        }
    }

    #[test]
    fn another_text_loses_the_prefix_and_starts_with_a_capital() {
        assert_eq!(
            explain("session sync: Gateway refused the call (409 seq_gap)"),
            "Gateway refused the call (409 seq_gap)"
        );
        assert_eq!(explain("session sync: the key store failed"), "The key store failed");
        assert_eq!(
            explain("Computer transport unavailable."),
            "Computer transport unavailable."
        );
        assert_eq!(explain(""), "");
    }
}
