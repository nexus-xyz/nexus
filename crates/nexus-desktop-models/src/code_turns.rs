//! Rules a Code transcript's turns follow, at their old path (`nexus-desktop-transcript`), and what a rewind puts back.

pub use nexus_desktop_transcript::code_turns::*;

/// The composer's text after a rewind puts the message back (`edit-prompt.ts`'s `withRestored`): what is already
/// typed stays first.
pub fn restored_draft(draft: &str, prompt: &str) -> String {
    nexus_desktop_core::chat_rewind::restored_text(draft, prompt)
}

#[cfg(test)]
mod tests {
    use super::restored_draft;

    #[test]
    fn a_rewind_puts_the_message_back_under_what_is_typed() {
        assert_eq!(restored_draft("", "fix the bug"), "fix the bug");
        assert_eq!(restored_draft("  ", "fix the bug"), "fix the bug");
        assert_eq!(
            restored_draft("also this \n", "fix the bug"),
            "also this\n\nfix the bug"
        );
    }
}
