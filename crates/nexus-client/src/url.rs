//! Paths and query strings as the browser builds them, so every client sends the same bytes as `kit`'s TypeScript.

/// What every Gateway route starts with.
pub const API_PREFIX: &str = "/v1/";

/// `encodeURIComponent`.
pub fn enc(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Form encoding, as `application/x-www-form-urlencoded` writes it: `A-Z a-z 0-9 * - . _` stay, a space is `+`, every
/// other byte is percent-encoded. It is the encoding of the `url` crate's `form_urlencoded::byte_serialize`.
pub fn form(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(byte as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A path segment with every byte but RFC 3986's unreserved characters (`A-Z a-z 0-9 - _ . ~`) percent-encoded, as
/// the desktop's pages always encoded theirs. It keeps `!*'()` encoded, which [`enc`] leaves as they are.
pub fn segment(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A query string (`?a=1&b=2`, form-encoded as `URLSearchParams`) from the set, non-empty values.
pub fn search(query: &[(&str, Option<String>)]) -> String {
    let Ok(mut url) = reqwest::Url::parse("http://query.invalid/") else {
        return String::new();
    };
    let mut any = false;
    {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in query {
            if let Some(value) = value.as_ref().filter(|value| !value.is_empty()) {
                pairs.append_pair(key, value);
                any = true;
            }
        }
    }
    if any {
        format!("?{}", url.query().unwrap_or(""))
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_paths_and_queries_as_the_browser_does() {
        assert_eq!(enc("a b/c@d"), "a%20b%2Fc%40d");
        assert_eq!(enc("it's(ok)"), "it's(ok)");
        assert_eq!(form("a b/c@d*~é"), "a+b%2Fc%40d*%7E%C3%A9");
        assert_eq!(segment("it's(ok) a~b.c_d-e"), "it%27s%28ok%29%20a~b.c_d-e");
        assert_eq!(
            search(&[("a", Some("x y".into())), ("b", None), ("c", Some(String::new()))]),
            "?a=x+y"
        );
        assert_eq!(search(&[("b", None)]), "");
    }
}
