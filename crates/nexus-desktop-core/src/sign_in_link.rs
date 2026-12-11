//! What a sign-in prints, and the one link a screen may offer: the text without terminal escapes ([`strip_ansi`]),
//! its first web address ([`find_url`]), and whether that address is a vendor's own sign-in page ([`vetted`]).
//!
//! An agent's sign-in runs on this computer (nexus-desktop-pages' login) and on a cloud machine (nexus-cloud's
//! `claude_login`). Both read the same words, so the reading lives here.

/// The hosts a sign-in link may point to, and their subdomains.
const HOSTS: [&str; 3] = ["claude.com", "claude.ai", "auth.openai.com"];

/// `text` without terminal escapes (colors, cursor moves, titles) and control characters. A carriage return keeps
/// what follows it, as a terminal would show it.
pub fn strip_ansi(text: &str) -> String {
    let text = text.trim_end_matches(['\r', '\n']);
    let text = text.rsplit('\r').find(|part| !part.trim().is_empty()).unwrap_or("");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            if !c.is_control() || c == '\t' {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            // CSI: parameters, then one final byte from '@' to '~'.
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            // OSC: up to BEL or ESC '\'.
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' {
                        break;
                    }
                    if c == '\x1b' {
                        chars.next_if_eq(&'\\');
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// `url` when it is https on a sign-in host, with no user or port of its own; None otherwise.
pub fn vetted(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return None;
    }
    if parsed.port().is_some() {
        return None;
    }
    let host = match parsed.host()? {
        url::Host::Domain(host) => host.to_ascii_lowercase(),
        _ => return None,
    };
    HOSTS
        .iter()
        .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
        .then(|| parsed.to_string())
}

/// The first web address in `line`, without the punctuation a sentence puts after it.
pub fn find_url(line: &str) -> Option<&str> {
    let start = line.find("https://").or_else(|| line.find("http://"))?;
    let rest = &line[start..];
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', ',', ')', '\'', '"', '>', ']']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colors_titles_and_carriage_returns() {
        assert_eq!(strip_ansi("\x1b[94mNJSZ-6I2YS\x1b[0m\r\n"), "NJSZ-6I2YS");
        assert_eq!(strip_ansi("\x1b]0;title\x07spinner\rdone"), "done");
    }

    #[test]
    fn finds_the_address_after_a_sentence() {
        assert_eq!(
            find_url("If the browser didn't open, visit: https://claude.ai/oauth/authorize?x=1."),
            Some("https://claude.ai/oauth/authorize?x=1")
        );
        assert_eq!(find_url("Paste code here if prompted >"), None);
    }

    #[test]
    fn offers_only_https_links_on_the_sign_in_hosts() {
        for good in [
            "https://claude.com/cai/oauth/authorize?x=1",
            "https://claude.ai/oauth",
            "https://console.claude.ai/x",
            "https://auth.openai.com/codex/device",
            "https://eu.auth.openai.com/x",
        ] {
            assert!(vetted(good).is_some(), "{good}");
        }
        for bad in [
            "http://claude.com/cai/oauth",
            "https://claude.com.evil.test/oauth",
            "https://evilclaude.com/oauth",
            "https://openai.com/x",
            "https://chatgpt.com/x",
            "https://user@claude.com/x",
            "https://claude.com:8443/x",
            "https://127.0.0.1/x",
            "javascript:alert(1)",
        ] {
            assert_eq!(vetted(bad), None, "{bad}");
        }
    }
}
