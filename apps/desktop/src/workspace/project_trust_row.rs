//! What a project menu's trust row offers (`project_trust_menu.rs`). Code projects and Gateway projects draw the same
//! row, so a person can always trust a project whose sessions are refused with `project_untrusted`.
//!
//! The row reads each copy's answer (`store.claude_trust`: `Some(true)`, `Some(false)` or `None`, never answered). It
//! offers Untrust only when every copy answered Trust. A copy that is not trusted, never answered, or could not be
//! read (a sleeping cloud machine, a runner that failed) makes the row offer Trust: the menu must not say the project
//! is trusted while one copy refuses its sessions. A click writes to every copy that answered. A copy that could not be
//! read is skipped: a cloud copy takes this computer's trust when its machine connects (`trust_carry.rs`).
//!
//! While a copy's read runs and no answer says Trust is needed, the row waits ("Checking trust…"). It hides when no
//! copy answered: every read failed, or this window has no runner. Then nothing is known to change, and a write would
//! go to no copy.

/// What the menu knows of one copy's answer since it opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CopyRead {
    /// Its read runs.
    Reading,
    /// Its read failed, or never ran (no runner).
    Unread,
    /// It answered: `Some(true)`, `Some(false)`, or `None` (never answered).
    Answered(Option<bool>),
}

/// The trust row of a project menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TrustRow {
    /// A write runs: a still "Saving…" row.
    Saving,
    /// A copy is not trusted (never answered, Don't trust, or unread): Trust writes `true`.
    Trust,
    /// Every copy answered Trust: Untrust writes `false`.
    Untrust,
}

impl TrustRow {
    /// The row's label, before translation.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Saving => "Saving…",
            Self::Trust => "Trust project",
            Self::Untrust => "Untrust project",
        }
    }

    /// The answer a click writes; None while a write runs.
    pub(super) fn writes(self) -> Option<bool> {
        match self {
            Self::Saving => None,
            Self::Trust => Some(true),
            Self::Untrust => Some(false),
        }
    }
}

/// The row for copies whose write runs (`saving`) and what is known of each copy (`copies`). None hides the row, or
/// shows "Checking trust…" while a read runs.
pub(super) fn trust_row(saving: bool, copies: impl IntoIterator<Item = CopyRead>) -> Option<TrustRow> {
    if saving {
        return Some(TrustRow::Saving);
    }
    let copies: Vec<CopyRead> = copies.into_iter().collect();
    let answered = |copy: &CopyRead| matches!(copy, CopyRead::Answered(_));
    if !copies.iter().any(answered) {
        return None;
    }
    let untrusted = |copy: &CopyRead| matches!(copy, CopyRead::Answered(trusted) if *trusted != Some(true));
    if copies.iter().any(untrusted) {
        return Some(TrustRow::Trust);
    }
    if copies.contains(&CopyRead::Reading) {
        return None;
    }
    if copies.contains(&CopyRead::Unread) {
        return Some(TrustRow::Trust);
    }
    Some(TrustRow::Untrust)
}

#[cfg(test)]
#[path = "project_trust_row_tests.rs"]
mod tests;
