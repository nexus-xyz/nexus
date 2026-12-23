//! The app's address: which workspace and which chat are open, as a URL the browser's address bar, history and
//! links understand.
//!
//! Routes follow nexus.inc's workspace URLs, under a base path the page names:
//!
//! - `<base>/<org>`: the workspace, with a new chat open.
//! - `<base>/<org>/sessions/<id>`: chat `<id>`.
//! - `<base>/<org>/board`: Channels, as they were last open.
//! - `<base>/<org>/notifications`: the Inbox.
//! - `<base>/<org>/agent`: the Assistant, and `?c=<id>` one conversation with it.
//! - `<base>/<org>/settings/preferences`: Settings.
//! - Any other page of the organization is not in this app. It keeps its address.
//!
//! The base is empty when the app owns the origin's root (`nexus.inc/acme/sessions/cs_1`). The page sets it with
//! `<meta name="nexus-base" content="/app/gpui">`, so the same bundle also works under a path. The preview with
//! sample chats uses the org [`PREVIEW_ORG`].
//!
//! Sign-in and sign-out are nexus.inc's own pages ([`Links`]). nexus.inc's page says where they are in its boot data
//! ([`Boot`]); the app never names its own path for them.

/// The org segment of the preview's sample chats.
pub const PREVIEW_ORG: &str = "preview";

/// The page of Channels, at nexus.inc's own address for them.
const BOARD: &str = "board";
/// The page of the Inbox, at nexus.inc's own address for it.
const INBOX: &str = "notifications";
/// Settings' address, and the one page they have here. Any other page of nexus.inc's Settings opens this one.
const SETTINGS: &str = "settings";
const PREFERENCES: &str = "preferences";

/// The Assistant's page, at nexus.inc's own address for it. The conversation is its one parameter, as there.
const AGENT: &str = "agent";
/// nexus.inc's list of cloud sessions, which is under the chats' address but is not a chat.
const CLOUD: &str = "cloud";
pub const CONVERSATION: &str = "c";

/// Where the app is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Route {
    /// The organization's slug. None: nexus.inc picks one.
    pub org: Option<String>,
    /// The open chat. None: a new chat.
    pub chat: Option<String>,
    /// Channels are open, over whatever chat.
    pub board: bool,
    /// The Inbox is open, over whatever chat.
    pub inbox: bool,
    /// The Assistant is open, over whatever chat, at this conversation. None in it: a new one.
    pub agent: Option<Option<String>>,
    /// Settings are open, over whatever chat or channel.
    pub settings: bool,
    /// A page this app does not have: its path below the organization, as the address spells it.
    pub elsewhere: Option<String>,
}

impl Route {
    /// Reads `path` (the URL's path, with at most the Assistant's conversation after it) under `base`. A path outside `base` is the root.
    pub fn parse(base: &str, path: &str) -> Route {
        let base = base.trim_end_matches('/');
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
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
            [org, sessions, id] if sessions == "sessions" && id != CLOUD => Route {
                org: Some(org.clone()),
                chat: Some(id.clone()),
                ..Route::default()
            },
            [org, agent] if agent == AGENT => Route {
                org: Some(org.clone()),
                agent: Some(conversation(query)),
                ..Route::default()
            },
            [org] => Route {
                org: Some(org.clone()),
                ..Route::default()
            },
            [org, page, ..] if page == BOARD || page == INBOX || page == SETTINGS => Route {
                org: Some(org.clone()),
                board: page == BOARD,
                inbox: page == INBOX,
                settings: page == SETTINGS,
                ..Route::default()
            },
            [org, ..] => Route {
                org: Some(org.clone()),
                elsewhere: rest
                    .trim_start_matches('/')
                    .split_once('/')
                    .map(|(_, page)| page.to_string()),
                ..Route::default()
            },
        }
    }

    /// The path for this route under `base`.
    pub fn path(&self, base: &str) -> String {
        let base = base.trim_end_matches('/');
        match (&self.org, &self.chat) {
            (None, _) => format!("{base}/"),
            (Some(org), _) if self.settings => format!("{base}/{}/{SETTINGS}/{PREFERENCES}", encode(org)),
            (Some(org), _) if self.board => format!("{base}/{}/{BOARD}", encode(org)),
            (Some(org), _) if self.inbox => format!("{base}/{}/{INBOX}", encode(org)),
            (Some(org), _) if self.agent.is_some() => {
                let page = format!("{base}/{}/{AGENT}", encode(org));
                match self.agent.iter().flatten().next() {
                    Some(id) => format!("{page}?{CONVERSATION}={}", encode(id)),
                    None => page,
                }
            }
            (Some(org), chat) => match (&self.elsewhere, chat) {
                (Some(page), _) => format!("{base}/{}/{page}", encode(org)),
                (None, None) => format!("{base}/{}", encode(org)),
                (None, Some(chat)) => format!("{base}/{}/sessions/{}", encode(org), encode(chat)),
            },
        }
    }
}

/// The conversation the Assistant's address names.
fn conversation(query: &str) -> Option<String> {
    let name = |pair: &str| Some(decode(pair.strip_prefix(CONVERSATION)?.strip_prefix('=')?));
    query.split('&').find_map(name).filter(|id| !id.is_empty())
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

/// What nexus.inc's page tells the app, as JSON in `<script id="nexus-boot" type="application/json">` (version 1, which
/// only ever adds fields). The app reads the fields it uses; a page without the block (the preview host) has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Boot {
    /// Where `POST` trades the nexus.inc sign-in for a Gateway token.
    pub session: Option<String>,
    /// Where Sign out goes, with a full page load.
    pub sign_out: Option<String>,
    /// Where Gateway speaks the core protocol: a `wss://` address, or a path on this page's origin. A page's own origin
    /// may not carry WebSockets to Gateway, and only the page knows Gateway's own address.
    pub core: Option<String>,
    /// Where the Board of the organization in the address answers, a path on this page's origin that ends with the
    /// organization's id. None: the organization has no Channels.
    pub board: Option<String>,
    /// Where nexus.inc serves the person's Assistant, a path on this page's origin. None: it has none here.
    pub agent: Option<String>,
    /// The workspace pages this app draws at nexus.inc's root, below the organization. The others are nexus.inc's own.
    #[serde(default)]
    pub owns: Vec<Owned>,
}

/// One page of [`Boot::owns`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Owned {
    pub pattern: String,
}

impl Boot {
    /// The boot data in `json`, or None when it is not version 1's shape.
    pub fn read(json: &str) -> Option<Boot> {
        serde_json::from_str(json).ok()
    }
}

/// The nexus.inc pages the app sends people to, and the session route it calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Links {
    /// Whether nexus.inc's web app serves this page: it has a `nexus-base` meta tag or boot data (nexus.inc's page
    /// always writes both), or an older page's base path under `/app/`. Then nexus.inc's pages are on this origin,
    /// whatever its host (nexus.inc, a preview, a local run). Else the bundle is on its own host (`web/index.html`,
    /// which has neither) and nexus.inc's pages are on [`NEXUS_ORIGIN`].
    on_nexus: bool,
    base: String,
    boot: Boot,
}

/// Where the signed-in app lives when this bundle is opened from its own host.
pub const NEXUS_ORIGIN: &str = "https://nexus.inc";
/// nexus.inc's sign-in page. It returns to `redirect_url` once the person is in.
const SIGN_IN: &str = "/app/sign-in";
/// nexus.inc's session route, when the boot data names none.
const SESSION: &str = "/app/api/session";
/// Gateway's core protocol, when the boot data names no address.
pub const CORE: &str = "/v1/core";
/// nexus.inc's sign-out before its pages named one in their boot data.
const LEGACY_SIGN_OUT: &str = "/app/gpui/sign-out";
/// nexus.inc's way into the person's last workspace.
const APP: &str = "/app";
/// nexus.inc's account picker.
const CHOOSE_ACCOUNT: &str = "/app/select-org";
/// nexus.inc's page for a new person who needs an invitation.
const INVITE: &str = "/app/invite";

/// Where the page says it is: its `nexus-base` meta value (None when it has no such tag), its boot data's text and
/// its path. nexus.inc's page has the meta tag and boot data; the bundle's own `web/index.html` has neither.
#[derive(Debug, Clone, Copy, Default)]
pub struct Page<'a> {
    pub meta: Option<&'a str>,
    pub boot: Option<&'a str>,
    pub path: &'a str,
}

impl Page<'_> {
    /// The base path, the route and nexus.inc's pages for this page.
    pub fn read(&self) -> (String, Route, Links) {
        let base = base(self.meta, self.path);
        let route = Route::parse(&base, self.path);
        let boot = self.boot.and_then(Boot::read);
        let on_nexus = self.meta.is_some() || boot.is_some() || base.starts_with("/app/");
        let links = Links::new(boot, &base, on_nexus);
        (base, route, links)
    }
}

impl Links {
    pub fn new(boot: Option<Boot>, base: &str, on_nexus: bool) -> Links {
        Links {
            on_nexus,
            base: base.trim_end_matches('/').to_string(),
            boot: boot.unwrap_or_default(),
        }
    }

    /// The session route on this origin.
    pub fn session(&self) -> &str {
        self.boot.session.as_deref().unwrap_or(SESSION)
    }

    /// The core protocol's socket: the boot data's, else [`CORE`] on `origin`, this page's origin.
    pub fn core(&self, origin: &str) -> String {
        let core = self.boot.core.as_deref().unwrap_or(CORE);
        let url = if core.starts_with('/') {
            format!("{origin}{core}")
        } else {
            core.to_string()
        };
        // `http` to `ws`, and `https` to `wss`.
        match url.strip_prefix("http") {
            Some(rest) => format!("ws{rest}"),
            None => url,
        }
    }

    /// The organization's Board on `origin`, this page's origin. The person's token goes there, so an address anywhere
    /// else counts as none.
    pub fn board(&self, origin: &str) -> Option<String> {
        own(self.boot.board.as_deref()).map(|path| format!("{origin}{path}"))
    }

    /// Where the person's Assistant answers, a path on this page's origin. Any other address counts as none.
    pub fn agent(&self) -> Option<&str> {
        own(self.boot.agent.as_deref())
    }

    /// Whether Settings open in this app. At nexus.inc's root they are nexus.inc's own page until it hands them over.
    pub fn settings_here(&self) -> bool {
        let ours = |page: &Owned| page.pattern == format!("/{SETTINGS}/{PREFERENCES}");
        !self.on_nexus || !self.base.is_empty() || self.boot.owns.iter().any(ours)
    }

    /// nexus.inc's sign-in, coming back to `here` (path, query and fragment of this page). From the bundle's own host
    /// it goes to nexus.inc, which opens the person's last workspace after sign-in.
    pub fn sign_in(&self, here: &str) -> String {
        if self.on_nexus {
            format!("{SIGN_IN}?redirect_url={}", query_encode(here))
        } else {
            format!("{NEXUS_ORIGIN}/app")
        }
    }

    /// nexus.inc's sign-out: the boot data's, else the sign-out under the page's base path (`/app/gpui`'s at the root).
    pub fn sign_out(&self) -> String {
        match (&self.boot.sign_out, self.on_nexus) {
            (Some(sign_out), _) => sign_out.clone(),
            (None, true) if self.base.is_empty() => LEGACY_SIGN_OUT.to_string(),
            (None, true) => format!("{}/sign-out", self.base),
            (None, false) => format!("{NEXUS_ORIGIN}/app"),
        }
    }

    /// nexus.inc's page at `path`: on this origin when nexus.inc serves the page, else on [`NEXUS_ORIGIN`].
    pub(crate) fn page(&self, path: &str) -> String {
        if self.on_nexus {
            path.to_string()
        } else {
            format!("{NEXUS_ORIGIN}{path}")
        }
    }

    /// The person's own last workspace.
    pub fn app(&self) -> String {
        self.page(APP)
    }

    /// nexus.inc's page at `path` of the organization `org`.
    pub fn workspace(&self, org: &str, path: &str) -> String {
        self.page(&format!("{APP}/{}/{path}", encode(org)))
    }

    /// The way into the organization `org`. nexus.inc's root address may belong to a page of its own with the same
    /// name, and only nexus.inc knows which names those are. Its `/app/<org>` opens the organization at either address.
    pub fn account(&self, org: &str) -> String {
        if self.on_nexus && (self.base.is_empty() || self.base == APP) {
            format!("{APP}/{}", encode(org))
        } else {
            let route = Route {
                org: Some(org.to_string()),
                ..Route::default()
            };
            route.path(&self.base)
        }
    }

    /// nexus.inc's account picker, for someone in an organization that is not theirs.
    pub fn choose_account(&self) -> String {
        self.page(CHOOSE_ACCOUNT)
    }

    /// nexus.inc's invitation page, for a new person Gateway does not let in yet.
    pub fn invite(&self) -> String {
        self.page(INVITE)
    }
}

/// `path` when it is a plain path on this page's origin.
fn own(path: Option<&str>) -> Option<&str> {
    path.filter(|path| path.starts_with('/') && !path.starts_with("//") && !path.contains(['?', '#', '\\']))
}

/// `value` as one query parameter value. `/` stays readable; a URL parser reads it either way.
fn query_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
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

/// Where the page is in the tab's history. The browser does not tell a page whether it can go back or forward, so each
/// entry the app adds carries its place.
#[derive(Debug, Clone, Copy)]
pub struct History {
    at: u32,
    last: u32,
}

impl History {
    /// The page opened, or loaded again, at `place`. A reload does not know of the entries after it.
    pub fn new(place: u32) -> Self {
        History { at: place, last: place }
    }

    pub fn at(&self) -> u32 {
        self.at
    }

    /// A new entry, which drops the entries after the current one. Its place.
    pub fn push(&mut self) -> u32 {
        self.at += 1;
        self.last = self.at;
        self.at
    }

    /// The browser went to the entry at `place`.
    pub fn moved(&mut self, place: u32) {
        self.at = place;
        self.last = self.last.max(place);
    }

    pub fn back(&self) -> bool {
        self.at > 0
    }

    pub fn forward(&self) -> bool {
        self.at < self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(org: Option<&str>, chat: Option<&str>) -> Route {
        Route {
            org: org.map(String::from),
            chat: chat.map(String::from),
            ..Route::default()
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
    }

    #[test]
    fn a_page_this_app_does_not_have_keeps_its_address() {
        for path in [
            "/acme/artifacts",
            "/acme/usage",
            "/acme/%75sage",
            "/acme/sessions",
            "/acme/sessions/cloud",
            "/acme/sessions/cs_1/usage",
            "/acme/agent/more",
        ] {
            let route = Route::parse("", path);
            assert_eq!(route.org.as_deref(), Some("acme"), "{path}");
            assert!(route.elsewhere.is_some() && route.chat.is_none(), "{path}");
            assert_eq!(route.path(""), path);
        }
        let usage = Route::parse("/app/gpui", "/app/gpui/acme/usage");
        assert_eq!(usage.path("/app/gpui"), "/app/gpui/acme/usage");
        // The chat behind it is not in the address.
        let over = Route {
            chat: Some("cs_1".into()),
            ..usage
        };
        assert_eq!(over.path(""), "/acme/usage");
        assert_eq!(Route::parse("", "/acme/").elsewhere, None);
    }

    #[test]
    fn the_inbox_has_the_address_nexus_inc_gives_it() {
        let inbox = Route {
            inbox: true,
            ..route(Some("acme"), None)
        };
        assert_eq!(Route::parse("", "/acme/notifications"), inbox);
        assert_eq!(inbox.path(""), "/acme/notifications");
        let over = Route {
            chat: Some("cs_1".into()),
            ..inbox
        };
        assert_eq!(over.path("/app/gpui"), "/app/gpui/acme/notifications");
    }

    #[test]
    fn channels_have_the_address_nexus_inc_gives_them() {
        let board = Route {
            board: true,
            ..route(Some("acme"), None)
        };
        assert_eq!(Route::parse("", "/acme/board"), board);
        assert_eq!(board.path(""), "/acme/board");
        // The chat behind them is not in it.
        let over = Route {
            chat: Some("cs_1".into()),
            ..board.clone()
        };
        assert_eq!(over.path("/app/gpui"), "/app/gpui/acme/board");
        assert_eq!(Route::parse("", "/board"), route(Some("board"), None));
    }

    #[test]
    fn settings_have_the_address_nexus_inc_gives_them() {
        let settings = Route {
            settings: true,
            ..route(Some("acme"), None)
        };
        assert_eq!(settings.path("/app/gpui"), "/app/gpui/acme/settings/preferences");
        assert_eq!(Route::parse("", "/acme/settings/preferences"), settings);
        assert_eq!(Route::parse("", "/acme/settings"), settings);
    }

    #[test]
    fn settings_stay_nexus_incs_page_until_it_hands_them_over() {
        let at = |base: &str, owns: &str| {
            let boot = Boot::read(&format!(r#"{{"v":1,"owns":{owns}}}"#)).expect("boot data");
            Links::new(Some(boot), base, true).settings_here()
        };
        let chats = r#"[{"pattern":""},{"pattern":"/sessions/:id","not":["cloud"]}]"#;
        assert!(!at("", chats), "at the root the React page has every setting");
        assert!(at("", r#"[{"pattern":"/settings/preferences"}]"#));
        assert!(at("/app/gpui", chats), "the app's own page");
        assert!(Links::new(None, "", false).settings_here(), "the bundle's own host");
    }

    #[test]
    fn the_board_is_on_this_origin_or_nowhere() {
        let at = |board: Option<&str>| {
            let boot = Boot {
                board: board.map(String::from),
                ..Boot::default()
            };
            Links::new(Some(boot), "", true).board("https://nexus.inc")
        };
        assert_eq!(
            at(Some("/app/api/board/ten_1")).as_deref(),
            Some("https://nexus.inc/app/api/board/ten_1")
        );
        for elsewhere in [
            "https://board.example/ten_1",
            "//board.example/ten_1",
            "/\\board.example/ten_1",
            "board/ten_1",
            "/board/ten_1?to=x",
        ] {
            assert_eq!(at(Some(elsewhere)), None, "{elsewhere}");
        }
        assert_eq!(at(None), None);
    }

    #[test]
    fn the_core_socket_is_on_this_origin_or_where_the_page_says() {
        let at = |core: Option<&str>| {
            let boot = Boot {
                core: core.map(String::from),
                ..Boot::default()
            };
            Links::new(Some(boot), "", true).core("https://nexus.inc")
        };
        assert_eq!(at(None), "wss://nexus.inc/v1/core");
        assert_eq!(at(Some("/socket")), "wss://nexus.inc/socket");
        assert_eq!(
            at(Some("wss://gateway.example/v1/core")),
            "wss://gateway.example/v1/core"
        );
        assert_eq!(
            Links::new(None, "", false).core("http://localhost:3000"),
            "ws://localhost:3000/v1/core"
        );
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
    fn sign_in_and_out_are_nexus_pages_at_clean_addresses() {
        let boot = Boot::read(
            r#"{"v":1,"org":"acme","base":"","route":"/sessions/cs_1","user":null,"session":"/app/api/session","signOut":"/out","bundle":"/b","owns":[]}"#,
        );
        let links = Links::new(boot, "", true);
        assert_eq!(
            links.sign_in("/acme/sessions/cs_1?x=1#m-2"),
            "/app/sign-in?redirect_url=/acme/sessions/cs_1%3Fx%3D1%23m-2"
        );
        assert_eq!(links.sign_out(), "/out");
        assert_eq!(links.session(), "/app/api/session");
        // An older page with no boot data, under a base path.
        let legacy = Links::new(None, "/app/gpui", true);
        assert_eq!(
            legacy.sign_in("/app/gpui/acme"),
            "/app/sign-in?redirect_url=/app/gpui/acme"
        );
        assert_eq!(legacy.sign_out(), "/app/gpui/sign-out");
        // The bundle's own host: nexus.inc is elsewhere.
        let preview = Links::new(None, "", false);
        assert_eq!(preview.sign_in("/preview"), "https://nexus.inc/app");
        assert_eq!(preview.sign_out(), "https://nexus.inc/app");
        assert_eq!(preview.choose_account(), "https://nexus.inc/app/select-org");
    }

    /// nexus.inc's page has the meta tag on any host: a preview or a local run signs in and out on its own origin,
    /// not on nexus.inc. The bundle's own page has no meta tag.
    #[test]
    fn the_meta_tag_marks_a_nexus_page_on_any_host() {
        let page = |meta, boot, path| Page { meta, boot, path }.read();
        let (base, route, links) = page(Some(""), None, "/acme/sessions/cs_1");
        assert_eq!((base.as_str(), route.chat.as_deref()), ("", Some("cs_1")));
        assert_eq!(links.sign_in("/acme"), "/app/sign-in?redirect_url=/acme");
        assert_eq!(links.sign_out(), "/app/gpui/sign-out");
        assert_eq!(links.app(), "/app");
        assert_eq!(links.choose_account(), "/app/select-org");
        // nexus.inc's page with its boot data names its own sign-out.
        let (_, _, links) = page(Some(""), Some(r#"{"v":1,"signOut":"/app/gpui/sign-out"}"#), "/acme");
        assert_eq!(links.sign_out(), "/app/gpui/sign-out");
        // The bundle's own host: no meta tag, no boot data, a root path.
        let (base, _, links) = page(None, None, "/preview");
        assert_eq!(base, "");
        assert_eq!(links.sign_in("/preview"), "https://nexus.inc/app");
        assert_eq!(links.invite(), "https://nexus.inc/app/invite");
    }

    /// A company may have the name of a page at nexus.inc's root, so the switcher never guesses a root address there.
    #[test]
    fn an_account_opens_where_nexus_keeps_it() {
        let account = |base, on_nexus| Links::new(None, base, on_nexus).account("a b");
        assert_eq!(account("", true), "/app/a%20b");
        assert_eq!(account("/app", true), "/app/a%20b");
        assert_eq!(account("/app/gpui", true), "/app/gpui/a%20b");
        assert_eq!(account("", false), "/a%20b", "the bundle's own host");
    }

    #[test]
    fn boot_data_of_another_shape_is_none() {
        assert_eq!(Boot::read("[]"), None);
        assert_eq!(Boot::read("{}"), Some(Boot::default()));
    }

    #[test]
    fn titles_name_the_chat() {
        assert_eq!(title(Some("Plans")), "Plans · Nexus");
        assert_eq!(title(Some("  ")), "Nexus");
        assert_eq!(title(None), "Nexus");
    }

    #[test]
    fn back_and_forward_follow_the_tabs_history() {
        let mut history = History::new(0);
        assert!(!history.back() && !history.forward());
        history.push();
        history.push();
        history.moved(1);
        assert!(history.back() && history.forward());
        // A chat opened from the middle drops what was ahead.
        assert_eq!(history.push(), 2);
        assert!(!history.forward());
        // After a reload, Forward is known again once the person has been there.
        let mut reloaded = History::new(1);
        assert!(reloaded.back() && !reloaded.forward());
        reloaded.moved(2);
        reloaded.moved(1);
        assert!(reloaded.forward());
    }

    #[test]
    fn the_assistant_has_nexus_incs_address() {
        for path in ["/acme/agent", "/acme/agent?c=c-1"] {
            let route = Route::parse("", path);
            assert_eq!(route.agent, Some(path.strip_prefix("/acme/agent?c=").map(String::from)));
            assert_eq!(route.path(""), path);
        }
        assert_eq!(Route::parse("", "/acme/agent?at=need").agent, Some(None));
        assert_eq!(Route::parse("", "/acme?c=c-1").agent, None);
        let links = |agent: &str| Links::new(Boot::read(&format!(r#"{{"agent":"{agent}"}}"#)), "", true);
        assert_eq!(links("/app/api/agent").agent(), Some("/app/api/agent"));
        for other in ["https://other.test/agent", "//other.test", "/a?b"] {
            assert_eq!(links(other).agent(), None, "the page's own origin only");
        }
    }
}
