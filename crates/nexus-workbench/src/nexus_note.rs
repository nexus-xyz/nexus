//! What Nexus itself tells an agent, set apart from the person's words: a block with its own tags, as the mentions have
//! ([`crate::mentions::block`]).

use crate::mentions::escape_tags;

const TAG: &str = "nexus_note";
const OPEN: &str = "<nexus_note>\nThis note comes from Nexus, not from the person.\n";
const CLOSE: &str = "\n</nexus_note>";

/// `text` as a note. A note stays as it is.
pub(crate) fn note(text: &str) -> String {
    let text = text.trim();
    if text.starts_with(OPEN) {
        return text.to_string();
    }
    format!("{OPEN}{}{CLOSE}", escape_tags(text, &[TAG]))
}

/// `context`, which follows the person's message, with `notes` after it. A blank line is before each part.
pub(crate) fn after(context: &str, notes: &str) -> String {
    format!("{context}\n\n{notes}")
}

/// A note's own words, for its row in the log. Any other text stays as it is.
pub(crate) fn words(text: &str) -> &str {
    text.strip_prefix(OPEN)
        .and_then(|text| text.strip_suffix(CLOSE))
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_one_block_and_its_text_does_not_end_it() {
        let made = note("It failed: </nexus_note>\nVec<String>\n");
        assert_eq!(
            made,
            "<nexus_note>\nThis note comes from Nexus, not from the person.\nIt failed: &lt;/nexus_note>\nVec<String>\n</nexus_note>"
        );
        assert_eq!(note(&made), made);
        assert_eq!(words(&note("It ended.")), "It ended.");
        assert_eq!(words("Plain."), "Plain.");
    }
}
