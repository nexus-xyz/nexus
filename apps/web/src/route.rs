//! The app's address: which workspace and which chat are open, as a URL the browser's address bar, history and
//! links understand.
//!
//! Routes follow nexus.inc's workspace URLs, under a base path the page names:
//!
//! - `<base>/<org>`: the workspace, with a new chat open.
//! - `<base>/<org>/sessions/<id>`: chat `<id>`.
//!
//! The base is empty when the app owns the origin's root (`nexus.inc/acme/sessions/cs_1`). The page sets it with
//! `<meta name="nexus-base" content="/app/gpui">`, so the same bundle also works under a path. The preview with
//! sample chats uses the org [`PREVIEW_ORG`].

/// The org segment of the preview's sample chats.
pub const PREVIEW_ORG: &str = "preview";

/// Where the app is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Route {
    /// The organization's slug. None: nexus.inc picks one.
    pub org: Option<String>,
    /// The open chat. None: a new chat.
    pub chat: Option<String>,
}

impl Route {
    /// Reads `path` (the URL's path, without query or fragment) under `base`. A path outside `base` is the root.
    pub fn parse(base: &str, path: &str) -> Route {
        let base = base.trim_end_matches('/');
        let Some(rest) = path.strip_prefix(base) else {
            return Route::default();
        };
        if !(rest.is_empty() || rest.starts_with('/')) {
            return Route::default();
        }
        let segments: Vec<String> = rest
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(decode)
            .collect();
        match segments.as_slice() {
            [] => Route::default(),
            [org, sessions, id, ..] if sessions == "sessions" => Route {
                org: Some(org.clone()),
                chat: Some(id.clone()),
            },
            [org, ..] => Route {
                org: Some(org.clone()),
                chat: None,
            },
        }
    }

    /// The path for this route under `base`.
    pub fn path(&self, base: &str) -> String {
        let base = base.trim_end_matches('/');
        match (&self.org, &self.chat) {
            (None, _) => format!("{base}/"),
            (Some(org), None) => format!("{base}/{}", encode(org)),
            (Some(org), Some(chat)) => format!("{base}/{}/sessions/{}", encode(org), encode(chat)),
        }
    }
}

/// The document title for an open chat.
pub fn title(chat: Option<&str>) -> String {
    match chat.map(str::trim).filter(|title| !title.is_empty()) {
        Some(title) => format!("{title} · Nexus"),
        None => "Nexus".to_string(),
    }
}

/// The base path a page names, from its `nexus-base` meta value and its path. Without a meta tag, a page under
/// nexus.inc's `/app/gpui` keeps that base; anything else is the root.
pub fn base(meta: Option<&str>, path: &str) -> String {
    if let Some(meta) = meta {
        return meta.trim().trim_end_matches('/').to_string();
    }
    const LEGACY: &str = "/app/gpui";
    if path == LEGACY || path.starts_with("/app/gpui/") {
        return LEGACY.to_string();
    }
    String::new()
}

fn encode(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = segment.get(i + 1..i + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(org: Option<&str>, chat: Option<&str>) -> Route {
        Route {
            org: org.map(String::from),
            chat: chat.map(String::from),
        }
    }

    #[test]
    fn reads_routes_under_a_base_and_at_the_root() {
        assert_eq!(Route::parse("/app/gpui", "/app/gpui"), Route::default());
        assert_eq!(Route::parse("/app/gpui", "/app/gpui/acme/"), route(Some("acme"), None));
        assert_eq!(
            Route::parse("/app/gpui", "/app/gpui/acme/sessions/cs_1"),
            route(Some("acme"), Some("cs_1"))
        );
        assert_eq!(
            Route::parse("", "/acme/sessions/cs_1"),
            route(Some("acme"), Some("cs_1"))
        );
        // A workspace area GPUI does not have yet still names the org.
        assert_eq!(Route::parse("", "/acme/settings"), route(Some("acme"), None));
    }

    #[test]
    fn a_path_outside_the_base_is_the_root() {
        assert_eq!(Route::parse("/app/gpui", "/app/gpuix/acme"), Route::default());
        assert_eq!(Route::parse("/app/gpui", "/acme"), Route::default());
    }

    #[test]
    fn paths_round_trip_through_percent_encoding() {
        let chat = route(Some("acme co"), Some("cs_1/2"));
        let path = chat.path("/app/gpui");
        assert_eq!(path, "/app/gpui/acme%20co/sessions/cs_1%2F2");
        assert_eq!(Route::parse("/app/gpui", &path), chat);
        assert_eq!(Route::default().path(""), "/");
        assert_eq!(route(Some("acme"), None).path("/app/gpui/"), "/app/gpui/acme");
    }

    #[test]
    fn the_base_comes_from_the_page() {
        assert_eq!(base(Some("/app/gpui/"), "/x"), "/app/gpui");
        assert_eq!(base(Some(""), "/app/gpui/acme"), "");
        assert_eq!(base(None, "/app/gpui/acme"), "/app/gpui");
        assert_eq!(base(None, "/acme/sessions/cs_1"), "");
    }

    #[test]
    fn titles_name_the_chat() {
        assert_eq!(title(Some("Plans")), "Plans · Nexus");
        assert_eq!(title(Some("  ")), "Nexus");
        assert_eq!(title(None), "Nexus");
    }
}
