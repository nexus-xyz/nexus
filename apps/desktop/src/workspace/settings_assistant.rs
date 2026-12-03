//! Why Settings › Assistant cannot show the Assistant in this window (Local mode, the panel, no agent API, no account),
//! and what the page says then. The page and its views are drawn by `assistant.rs`; it offers Sign in or the browser
//! where this window has them. Only then does anything there open the browser.

/// Why the Assistant is not in this window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Away {
    Local,
    Panel,
    SignedOut,
    NoAgent,
}

pub(super) const AWAY_TITLE: &str = "The Assistant runs on your organization's Gateway";

impl Away {
    /// The first reason that holds, or None when the Assistant is here.
    pub(super) fn of(local: bool, panel: bool, signed_in: bool, agent: bool) -> Option<Away> {
        if local {
            Some(Away::Local)
        } else if panel {
            Some(Away::Panel)
        } else if !signed_in {
            Some(Away::SignedOut)
        } else if !agent {
            Some(Away::NoAgent)
        } else {
            None
        }
    }

    pub(super) fn reason(self) -> &'static str {
        match self {
            Away::Local => {
                "This window is in Local mode, so Memory, Approvals and the rest are not here. Sign in to your organization to use them in the app, or manage them in Nexus UI."
            }
            Away::Panel => {
                "This is the panel, so Memory, Approvals and the rest are not here. Open them in the main window, or manage them in Nexus UI."
            }
            Away::SignedOut => {
                "You are not signed in, so Memory, Approvals and the rest are not here. Sign in to your organization to use them in the app."
            }
            Away::NoAgent => {
                "This app has no agent API set up, so Memory, Approvals and the rest are not here. Manage them in Nexus UI."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Away;

    #[test]
    fn the_assistant_says_why_it_is_not_in_this_window() {
        assert_eq!(Away::of(false, false, true, true), None);
        assert_eq!(Away::of(true, false, false, false), Some(Away::Local));
        assert_eq!(Away::of(false, true, true, true), Some(Away::Panel));
        assert_eq!(Away::of(false, false, false, true), Some(Away::SignedOut));
        assert_eq!(Away::of(false, false, true, false), Some(Away::NoAgent));
        assert!(Away::Local.reason().starts_with("This window is in Local mode"));
        for away in [Away::Local, Away::Panel, Away::SignedOut, Away::NoAgent] {
            assert!(away.reason().contains("Memory, Approvals and the rest are not here"));
        }
    }
}
