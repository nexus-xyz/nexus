//! The footer on a pull request Nexus opens from a session: "Made with Nexus · <link>". Off unless the
//! person turns it on (`Settings.pr_footer`). In its default-on-for-me mode it goes only on repositories the person owns,
//! never on a pull request into someone else's repository (a fork or an open source project): that takes the
//! person choosing `always`. Only the text of the new pull request changes; an open one is never edited.

use serde::{Deserialize, Serialize};

/// What the desktop sends with a pull request: the footer's text, and whether it may go only on the person's own repositories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrFooter {
    pub text: String,
    #[serde(default)]
    pub own_repos_only: bool,
}

/// The address the footer links to: the person's invite page while their handle is known, else Nexus's home.
pub fn footer_link(handle: Option<&str>) -> String {
    match handle.map(str::trim).filter(|handle| !handle.is_empty()) {
        Some(handle) => format!("https://nexus.inc?via={}", encode(handle)),
        None => "https://nexus.inc".into(),
    }
}

/// `Made with Nexus · <link>`.
pub fn footer_text(link: &str) -> String {
    format!("Made with Nexus · {link}")
}

/// `body` with `footer` on a last line of its own, once: a body that already holds it, or an empty one, gets it
/// without a doubled blank line.
pub fn with_footer(body: &str, footer: &str) -> String {
    let body = body.trim_end();
    if body.contains(footer) {
        return body.to_string();
    }
    if body.is_empty() {
        return footer.to_string();
    }
    format!("{body}\n\n{footer}")
}

/// Whether the repository belongs to the person: its owner is their own login (case does not matter on GitHub).
pub fn owns(repo_owner: &str, login: &str) -> bool {
    let (owner, login) = (repo_owner.trim(), login.trim());
    !owner.is_empty() && owner.eq_ignore_ascii_case(login)
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (byte as char).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_to_the_invite_page_with_a_handle_and_home_without() {
        assert_eq!(footer_link(Some("maya")), "https://nexus.inc?via=maya");
        assert_eq!(footer_link(Some(" ")), "https://nexus.inc");
        assert_eq!(footer_link(None), "https://nexus.inc");
        assert_eq!(footer_link(Some("a b")), "https://nexus.inc?via=a%20b");
    }

    #[test]
    fn puts_the_footer_last_once() {
        let footer = footer_text("https://nexus.inc");
        assert_eq!(footer, "Made with Nexus · https://nexus.inc");
        assert_eq!(
            with_footer("Why\n\nBecause.\n", &footer),
            format!("Why\n\nBecause.\n\n{footer}")
        );
        assert_eq!(with_footer("", &footer), footer);
        let once = with_footer("Body", &footer);
        assert_eq!(with_footer(&once, &footer), once);
    }

    #[test]
    fn owns_only_its_own_login() {
        assert!(owns("Maya", "maya"));
        assert!(!owns("rust-lang", "maya"));
        assert!(!owns("", ""));
    }
}
