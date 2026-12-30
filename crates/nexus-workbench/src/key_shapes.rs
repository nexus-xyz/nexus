//! Keys and tokens in a well-known shape, replaced in text that others can read: a session's name, its branch, a log.

use std::sync::LazyLock;

use regex::Regex;

use crate::personal_files::looks_secret;

pub const REDACTED: &str = "[redacted]";

/// Nexus tokens, provider and Stripe keys, GitHub tokens, Notion and Intercom tokens, PEM blocks and JWTs: the
/// Gateway's list (its `SECRET_SHAPES`).
static SECRET_SHAPES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\bnx(?:sa|[sdro])?_[A-Za-z0-9_.-]{16,}",
        r"\bsk-[A-Za-z0-9_-]{12,}",
        r"\bgh[pousr]_[A-Za-z0-9]{16,}",
        r"github_pat_[A-Za-z0-9_]{22,}",
        r"\bntn_[A-Za-z0-9]{20,}",
        r"\bdG9rO[A-Za-z0-9+/=]{20,}",
        r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
        r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]*\.[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]+)*",
        r"\b[rs]k_(?:live|test)_[A-Za-z0-9]{8,}",
        r"\bwhsec_[A-Za-z0-9+/=_-]{8,}",
        r"\b(?:pi|seti|cs)_(?:(?:live|test)_)?[A-Za-z0-9]+_secret_[A-Za-z0-9]+",
    ]
    .iter()
    .map(|pattern| Regex::new(pattern).expect("valid"))
    .collect()
});

/// `text` with every match of the secret shapes replaced: for a code location, which the word rules would read as a
/// token.
pub fn redact_shapes(text: &str) -> String {
    let mut shaped = text.to_string();
    for shape in SECRET_SHAPES.iter() {
        shaped = shape.replace_all(&shaped, REDACTED).into_owned();
    }
    shaped
}

/// `text` without a key in any shape that Nexus knows: [`redact_shapes`], and each word that [`looks_secret`], which
/// also knows Slack's and AWS's keys. Clean a text before it is cut: a cut key has no known shape.
pub(crate) fn without_keys(text: &str) -> String {
    let shaped = redact_shapes(text);
    if !looks_secret(&shaped) {
        return shaped;
    }
    let mut clean = String::with_capacity(shaped.len());
    let ends_word = |c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-');
    for piece in shaped.split_inclusive(ends_word) {
        let word = piece.trim_end_matches(ends_word);
        clean.push_str(if looks_secret(word) { REDACTED } else { word });
        clean.push_str(&piece[word.len()..]);
    }
    clean
}

/// Whether a cleaned text still says something.
pub(crate) fn says_something(clean: &str) -> bool {
    clean.replace(REDACTED, "").chars().any(char::is_alphanumeric)
}
