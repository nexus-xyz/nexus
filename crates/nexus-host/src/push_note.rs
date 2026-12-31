//! The line of the app's instructions block that says how work leaves the machine. The app sends one text for every
//! machine, and that text says that `gh` and git are signed in as the person. That holds only on a machine that can
//! push: one with a push grant and its git helper, or one that the app gave a GitHub token. On any other machine, the
//! host writes a line that says what to do instead, so an agent never asks its person to sign in by hand.

/// How the app's push line starts. The line may go on over more lines, each indented.
const PUSH_LINE_START: &str = "- When the work is done, push the branch";

/// What a machine that cannot push tells its agents, in place of the push line.
pub const NO_PUSH_LINE: &str = "\
- This machine cannot push to GitHub: `gh` and git are not signed in here. Do not ask the person to sign in. To
  change code, start a session in the project of the repository (a bot starts a worker with `start_worker`). That
  session pushes a branch and opens the pull request as the person.";

/// `block` as this machine's agents should read it: as the app sent it when the machine can push, else with the push
/// line, and the lines that continue it, replaced by [`NO_PUSH_LINE`]. A block without the push line stays as it is.
pub fn for_machine(block: &str, can_push: bool) -> String {
    if can_push {
        return block.to_string();
    }
    let mut out: Vec<&str> = Vec::new();
    let mut lines = block.split('\n').peekable();
    while let Some(line) = lines.next() {
        if !line.starts_with(PUSH_LINE_START) {
            out.push(line);
            continue;
        }
        while lines.peek().is_some_and(|next| next.starts_with("  ")) {
            lines.next();
        }
        out.push(NO_PUSH_LINE);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "\
# You are on a Nexus cloud machine

- Start dev servers on 0.0.0.0 or 127.0.0.1 with a fixed port, and say the port. The person opens it with Preview in
  the Nexus app.
- When the work is done, push the branch and open a pull request with `gh pr create`. `gh` and git are signed in as
  the person.
- Keep secrets out of commits, logs and replies: tokens, keys, `.env` files, and anything in `~/.nexus`.";

    #[test]
    fn a_machine_that_can_push_keeps_the_app_s_text() {
        assert_eq!(for_machine(APP, true), APP);
    }

    #[test]
    fn a_machine_that_cannot_push_says_what_to_do_instead() {
        let text = for_machine(APP, false);
        assert!(!text.contains("signed in as"), "{text}");
        assert!(text.contains(NO_PUSH_LINE), "{text}");
        assert!(text.contains("Do not ask the person to sign in"), "{text}");
        // The other lines stay, in order, the continued dev server line included.
        assert!(
            text.contains("Preview in\n  the Nexus app.\n- This machine cannot push"),
            "{text}"
        );
        assert!(text.ends_with("anything in `~/.nexus`."), "{text}");
    }

    #[test]
    fn a_block_without_the_push_line_stays_as_it_is() {
        assert_eq!(for_machine("# Hi\n- Be kind.", false), "# Hi\n- Be kind.");
    }

    #[test]
    fn the_app_s_own_text_has_the_push_line() {
        // The host matches the app's text: a change to its push line must change [`PUSH_LINE_START`] too.
        assert!(nexus_cloud_text().contains(PUSH_LINE_START));
    }

    fn nexus_cloud_text() -> &'static str {
        include_str!("../../nexus-cloud/src/desktop/mod.rs")
    }
}
