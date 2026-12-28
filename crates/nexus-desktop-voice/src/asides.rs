//! What the person asks of the call itself, not of the agent: "say more" after a cut brief, and "status" for the step
//! the agent is on. Nexus answers these at once, from what it already has, with no model call (`notes.rs`).
//!
//! Only a short, whole phrase counts. "Continue with the refactor" is an instruction and goes to the agent. "The rest"
//! alone does not count: the microphone may hear it back from the closing line ("The rest is in the session.").

/// A phrase the call answers itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
    /// Say the rest of the last brief.
    More,
    /// Say the step the agent is on now.
    Status,
}

const MORE: &[&str] = &[
    "more",
    "say more",
    "tell me more",
    "continue",
    "go on",
    "keep going",
    "read the rest",
    "read me the rest",
    "what else",
];

const STATUS: &[&str] = &[
    "status",
    "status update",
    "whats the status",
    "what are you doing",
    "what are you working on",
    "whats happening",
    "what is happening",
    "where are you",
    "where are you at",
    "hows it going",
    "how is it going",
    "progress",
];

/// Words the person may add around a phrase.
const FILLERS: &[&str] = &["nexus", "ok", "okay", "please", "so", "and", "hey", "now"];

/// The aside `words` ask for, if they are one of the phrases, alone.
pub fn aside(words: &str) -> Option<Aside> {
    let phrase = normal(words);
    if MORE.contains(&phrase.as_str()) {
        return Some(Aside::More);
    }
    if STATUS.contains(&phrase.as_str()) {
        return Some(Aside::Status);
    }
    None
}

/// Lower case, no punctuation or apostrophes, and no filler words at either end.
fn normal(words: &str) -> String {
    let cleaned: String = words
        .chars()
        .filter(|c| *c != '\'' && *c != '’')
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    let mut parts: Vec<&str> = cleaned.split_whitespace().collect();
    while parts.first().is_some_and(|word| FILLERS.contains(word)) {
        parts.remove(0);
    }
    while parts.last().is_some_and(|word| FILLERS.contains(word)) {
        parts.pop();
    }
    parts.join(" ")
}

#[cfg(test)]
#[path = "asides_tests.rs"]
mod tests;
