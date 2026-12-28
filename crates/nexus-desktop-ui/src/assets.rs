//! The app's assets: GPUI Kit's Lucide icons, Nexus's wordmark, the panel's resize grip, and the model makers' marks the model menu draws (`assets/marks/`,
//! from Nexus UI's `model-mark.ts`: simple-icons, CC0, and OpenAI's monochrome Blossom from its brand kit). NVIDIA also comes from simple-icons.
//! Z.ai comes from lobe-icons (`@lobehub/icons-static-svg`, MIT). OpenCode, Grok and SpaceXAI use their official
//! light- and dark-theme artwork.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

/// A logo the app embeds: a third-party mark or Nexus's own. build.rs stages it in `$OUT_DIR/held/`, with a generic
/// stand-in when the file is not in the tree (the open-source repo, while Legal reviews the marks).
#[macro_export]
macro_rules! held {
    ($path:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/held/", $path))
    };
}

pub struct Assets;

/// Nexus's wordmark (Nexus UI's `public/brand/nexus-wordmark.svg`): "by NEXUS" under an organization's logo.
pub const WORDMARK: &str = "brand/nexus-wordmark.svg";
/// Whether `WORDMARK` is build.rs's generic ring, not the wordmark: the open-source tree leaves Nexus's marks out.
pub const WORDMARK_HELD: bool = cfg!(nexus_wordmark_held);

/// The app's icon (a dark tile and the white Nexus AI spiral), drawn in colour with `img`. Where the app shows Nexus's
/// own logo as a picture (the app tile), it shows this.
pub const APP_ICON: &str = "brand/app-icon.svg";

/// The panel's resize grip at its bottom-left corner.
pub const PANEL_GRIP: &str = "panel/grip.svg";

/// The app's mark, a tinted stand-in for `APP_ICON` where the theme's ink should colour it: the app icon's 16-layer
/// Nexus AI spiral without its dark tile, one colour so `svg().text_color` tints it with the theme's ink (Home, the
/// Auto model, the Nexus agent).
pub const APP_MARK: &str = "brand/app-mark.svg";
/// The arc that turns on Stop's ring while a turn runs: a quarter of a 28px circle, 1.5px, drawn on the ring itself.
pub const STOP_ARC: &str = "composer/stop-arc.svg";
/// A background session's 12px ring in the sidebar, 1.5px, in a 16px box that leaves room for its dot.
pub const ORBIT_RING: &str = "sidebar/orbit-ring.svg";
/// The dot that goes round that ring, at the top of the same 16px box, centred on the ring's line: the mark turns it
/// as a sprite, so it moves between device pixels.
pub const ORBIT_DOT: &str = "sidebar/orbit-dot.svg";
/// A scheduled session's clock hands, in the same 16px box as [`ORBIT_RING`]: drawn in that ring, they make its
/// still clock face (`sidebar_marks::wake_mark`).
pub const WAKE_HANDS: &str = "sidebar/wake-hands.svg";

/// Where the app mark's layers are, one SVG each, rim first (`mark_layer`): the breathing mark dims each on its own.
const MARK_LAYER: &str = "brand/mark-layer-";

/// The app mark's layer `index` (0 is the rim) as its own SVG, in the whole mark's frame, so the layers stack exactly.
pub fn mark_layer(index: usize) -> SharedString {
    format!("{MARK_LAYER}{index}.svg").into()
}

/// The app mark cut into its layers, once: each `<path>` of `app-mark.svg` in the mark's own `<svg>` and `<g>`.
pub fn mark_layers() -> &'static [Vec<u8>] {
    static LAYERS: std::sync::OnceLock<Vec<Vec<u8>>> = std::sync::OnceLock::new();
    LAYERS.get_or_init(|| {
        let mark = std::str::from_utf8(held!("brand/app-mark.svg")).expect("the mark is UTF-8");
        let (head, rest) = mark.split_at(mark.find("<path").expect("the mark has paths"));
        let tail = &rest[rest.rfind("/>").expect("the last path closes") + 2..];
        rest.split_inclusive("/>")
            .filter(|path| path.trim_start().starts_with("<path"))
            .map(|path| format!("{head}{}{tail}", path.trim()).into_bytes())
            .collect()
    })
}

const MARKS: &[(&str, &[u8])] = &[
    ("anthropic", held!("marks/anthropic.svg")),
    ("openai", held!("marks/openai.svg")),
    ("google", held!("marks/google.svg")),
    ("deepseek", held!("marks/deepseek.svg")),
    ("meta", held!("marks/meta.svg")),
    ("mistral", held!("marks/mistral.svg")),
    ("qwen", held!("marks/qwen.svg")),
    ("alibaba", held!("marks/qwen.svg")),
    ("nvidia", held!("marks/nvidia.svg")),
    ("zai", held!("marks/zai.svg")),
    ("z-ai", held!("marks/zai.svg")),
    ("zhipu", held!("marks/zai.svg")),
    ("nexus", held!("marks/nexus.svg")),
];

pub const MARK_STAND_IN: &str = "held/stand-in.svg";
const MARK_STAND_IN_BYTES: &[u8] = include_bytes!("../../../apps/desktop/assets/held/stand-in.svg");

type MarkFile = (&'static str, &'static [u8]);

// Maker, light theme, dark theme, one-device-pixel inset.
const COLORED_MARKS: &[(&str, MarkFile, MarkFile, bool)] = &[
    (
        "opencode",
        ("marks/opencode-light.svg", held!("marks/opencode-light.svg")),
        ("marks/opencode-dark.svg", held!("marks/opencode-dark.svg")),
        false,
    ),
    (
        "grok",
        ("marks/grok-on-light.svg", held!("marks/grok-on-light.svg")),
        ("marks/grok-on-dark.svg", held!("marks/grok-on-dark.svg")),
        false,
    ),
    // At device size the SpaceXAI symbol touches the side pixels. Leave one device pixel around it.
    (
        "xai",
        ("marks/spacexai-on-light.svg", held!("marks/spacexai-on-light.svg")),
        ("marks/spacexai-on-dark.svg", held!("marks/spacexai-on-dark.svg")),
        true,
    ),
];

/// Services' marks: the conversation's MCP calls and Settings › Connectors' rows. The first 16 are the exact paths and
/// colours of Nexus UI's `session-timeline/mcp-marks.tsx` (simple-icons 16.35, CC0). Slack uses the same existing
/// landing path. Marks remain their owners' trademarks.
const CONNECTORS: &[(&str, &str, &[u8], Option<u32>)] = &[
    ("Linear", "linear", held!("connectors/linear.svg"), Some(0x5E6AD2)),
    ("Slack", "slack", held!("connectors/slack.svg"), Some(0xE3066A)),
    ("GitHub", "github", held!("connectors/github.svg"), None),
    ("Notion", "notion", held!("connectors/notion.svg"), None),
    (
        "Google Drive",
        "googleDrive",
        held!("connectors/googleDrive.svg"),
        Some(0x4285F4),
    ),
    ("Gmail", "gmail", held!("connectors/gmail.svg"), Some(0xEA4335)),
    (
        "Google Calendar",
        "googleCalendar",
        held!("connectors/googleCalendar.svg"),
        Some(0x4285F4),
    ),
    ("Vercel", "vercel", held!("connectors/vercel.svg"), None),
    ("Figma", "figma", held!("connectors/figma.svg"), Some(0xF24E1E)),
    ("Sentry", "sentry", held!("connectors/sentry.svg"), None),
    ("Stripe", "stripe", held!("connectors/stripe.svg"), Some(0x635BFF)),
    (
        "Atlassian",
        "atlassian",
        held!("connectors/atlassian.svg"),
        Some(0x0052CC),
    ),
    ("Jira", "jira", held!("connectors/jira.svg"), Some(0x0052CC)),
    ("Confluence", "confluence", held!("connectors/confluence.svg"), None),
    ("PostHog", "posthog", held!("connectors/posthog.svg"), None),
    (
        "Chrome DevTools",
        "chrome",
        held!("connectors/chrome.svg"),
        Some(0x4285F4),
    ),
    // Settings › Connectors' other Gateway connectors: simple-icons 16.35 (CC0), padded to the same 28px box as the
    // marks above. Salesforce, Microsoft Teams and Outlook have no simple-icons mark and keep a letter tile. Intercom
    // and Zendesk draw in the text colour: their hex is lost on a light or a dark page. Airtable draws in the text
    // colour too: its trademark guidelines say the logo is never modified, and the NOTICE calls the drawing unaltered.
    ("Airtable", "airtable", held!("connectors/airtable.svg"), None),
    ("Asana", "asana", held!("connectors/asana.svg"), Some(0xF06A6A)),
    (
        "Bitbucket",
        "bitbucket",
        held!("connectors/bitbucket.svg"),
        Some(0x0052CC),
    ),
    (
        "Cloudflare",
        "cloudflare",
        held!("connectors/cloudflare.svg"),
        Some(0xF38020),
    ),
    ("Datadog", "datadog", held!("connectors/datadog.svg"), Some(0x632CA6)),
    ("Dropbox", "dropbox", held!("connectors/dropbox.svg"), Some(0x0061FF)),
    ("GitLab", "gitlab", held!("connectors/gitlab.svg"), Some(0xFC6D26)),
    (
        "Google Sheets",
        "googleSheets",
        held!("connectors/googleSheets.svg"),
        Some(0x34A853),
    ),
    ("HubSpot", "hubspot", held!("connectors/hubspot.svg"), Some(0xFF7A59)),
    ("Intercom", "intercom", held!("connectors/intercom.svg"), None),
    ("Okta", "okta", held!("connectors/okta.svg"), Some(0x007DC1)),
    (
        "PagerDuty",
        "pagerduty",
        held!("connectors/pagerduty.svg"),
        Some(0x06AC38),
    ),
    ("Postgres", "postgres", held!("connectors/postgres.svg"), Some(0x4169E1)),
    (
        "QuickBooks",
        "quickbooks",
        held!("connectors/quickbooks.svg"),
        Some(0x2CA01C),
    ),
    ("Shopify", "shopify", held!("connectors/shopify.svg"), Some(0x7AB55C)),
    (
        "Snowflake",
        "snowflake",
        held!("connectors/snowflake.svg"),
        Some(0x29B5E8),
    ),
    ("Zendesk", "zendesk", held!("connectors/zendesk.svg"), None),
    ("Zoom", "zoom", held!("connectors/zoom.svg"), Some(0x0B5CFF)),
    // The Gateway catalog's own marks for these two, so both apps draw the same one.
    ("Context7", "context7", held!("connectors/context7.svg"), Some(0x059669)),
    (
        "Firecrawl",
        "firecrawl",
        held!("connectors/firecrawl.svg"),
        Some(0xFA5D19),
    ),
];

pub fn connector(name: &str) -> Option<(SharedString, Option<gpui_kit::Hsla>)> {
    CONNECTORS
        .iter()
        .find(|(app, _, _, _)| *app == name)
        .map(connector_asset)
}

/// A service's mark by a name a person typed (an MCP server's `linear`, `GitHub`): its display name or its asset id,
/// any case. `connector` stays exact, for the names the app itself writes.
pub fn connector_named(name: &str) -> Option<(SharedString, Option<gpui_kit::Hsla>)> {
    let name = name.trim();
    CONNECTORS
        .iter()
        .find(|(app, id, _, _)| app.eq_ignore_ascii_case(name) || id.eq_ignore_ascii_case(name))
        .map(connector_asset)
}

fn connector_asset((_, id, _, color): &(&str, &str, &[u8], Option<u32>)) -> (SharedString, Option<gpui_kit::Hsla>) {
    (
        format!("connectors/{id}.svg").into(),
        color.map(|color| gpui_kit::rgb(color).into()),
    )
}

/// The brand colour for a tinted mark. The caller uses theme ink when this returns `None`.
pub fn mark_color(maker: &str) -> Option<gpui_kit::Hsla> {
    let hex = match maker {
        "anthropic" => 0xD97757,
        "deepseek" => 0x5786FE,
        "google" => 0x8E75B2,
        "meta" => 0x0467DF,
        "mistral" => 0xFA520F,
        "qwen" | "alibaba" => 0x6950EF,
        "nvidia" => 0x76B900,
        _ => return None,
    };
    Some(gpui_kit::rgb(hex).into())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Mark {
    Tinted(SharedString),
    Colored { path: &'static str, inset: bool },
}

pub fn has_mark(maker: &str) -> bool {
    COLORED_MARKS.iter().any(|(name, _, _, _)| *name == maker) || MARKS.iter().any(|(name, _)| *name == maker)
}

pub fn mark(maker: &str, dark: bool) -> Option<Mark> {
    if let Some((_, light, dark_file, inset)) = COLORED_MARKS.iter().find(|(name, _, _, _)| *name == maker) {
        return Some(colored_or_stand_in(if dark { *dark_file } else { *light }, *inset));
    }
    if maker == "nexus" {
        return Some(Mark::Tinted(APP_MARK.into()));
    }
    MARKS
        .iter()
        .any(|(name, _)| *name == maker)
        .then(|| Mark::Tinted(format!("marks/{maker}.svg").into()))
}

fn colored_or_stand_in((path, bytes): MarkFile, inset: bool) -> Mark {
    if bytes == MARK_STAND_IN_BYTES {
        Mark::Tinted(MARK_STAND_IN.into())
    } else {
        Mark::Colored { path, inset }
    }
}

/// The makers' marks a model or an agent draws ([`mark`]). The browser app has these too.
fn mark_file(path: &str) -> Option<&'static [u8]> {
    if path == MARK_STAND_IN {
        return Some(MARK_STAND_IN_BYTES);
    }
    let colored = COLORED_MARKS.iter().flat_map(|(_, light, dark, _)| [light, dark]);
    if let Some((_, bytes)) = colored.into_iter().find(|(file, _)| *file == path) {
        return Some(bytes);
    }
    let name = path.strip_prefix("marks/")?.strip_suffix(".svg")?;
    MARKS.iter().find(|(mark, _)| *mark == name).map(|(_, bytes)| *bytes)
}

/// The app's own small drawings: its mark, whole and in layers, and the marks its controls and rows draw. The browser
/// app has these too ([`web_icons::WebAssets`]).
fn drawing(path: &str) -> Option<&'static [u8]> {
    Some(match path {
        APP_MARK => held!("brand/app-mark.svg"),
        PANEL_GRIP => include_bytes!("../../../apps/desktop/assets/panel/grip.svg"),
        STOP_ARC => include_bytes!("../../../apps/desktop/assets/composer/stop-arc.svg"),
        ORBIT_RING => include_bytes!("../../../apps/desktop/assets/sidebar/orbit-ring.svg"),
        ORBIT_DOT => include_bytes!("../../../apps/desktop/assets/sidebar/orbit-dot.svg"),
        WAKE_HANDS => include_bytes!("../../../apps/desktop/assets/sidebar/wake-hands.svg"),
        _ => {
            let index = path
                .strip_prefix(MARK_LAYER)?
                .strip_suffix(".svg")?
                .parse::<usize>()
                .ok()?;
            return mark_layers().get(index).map(Vec::as_slice);
        }
    })
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(mark) = mark_file(path) {
            return Ok(Some(Cow::Borrowed(mark)));
        }
        if path == WORDMARK {
            return Ok(Some(Cow::Borrowed(held!("brand/nexus-wordmark.svg"))));
        }
        if path == APP_ICON {
            return Ok(Some(Cow::Borrowed(held!("brand/app-icon.svg"))));
        }
        if let Some(drawing) = drawing(path) {
            return Ok(Some(Cow::Borrowed(drawing)));
        }
        if path.starts_with(MARK_LAYER) {
            // Past the mark's last layer.
            return Ok(None);
        }
        #[cfg(not(target_family = "wasm"))]
        if path.starts_with("file_icons/") {
            return Ok(crate::file_icons::load(path));
        }
        if let Some(name) = path
            .strip_prefix("connectors/")
            .and_then(|file| file.strip_suffix(".svg"))
        {
            return Ok(CONNECTORS
                .iter()
                .find(|(_, id, _, _)| *id == name)
                .map(|(_, _, bytes, _)| Cow::Borrowed(*bytes)));
        }
        kit().load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        kit().list(path)
    }
}

/// GPUI Kit's icons: built in natively.
#[cfg(not(target_family = "wasm"))]
fn kit() -> &'static gpui_kit::assets::AllAssets {
    &gpui_kit::assets::AllAssets
}

/// GPUI Kit's icons in the browser, built into the bundle ([`web_icons`]). Kit's own web source would fetch each icon
/// from the page's origin, which does not serve them.
#[cfg(target_family = "wasm")]
fn kit() -> &'static web_icons::WebIcons {
    &web_icons::WebIcons
}

/// The browser app's assets, embedded: the icons GPUI Kit's components draw by default (its `default-icons.txt`), the
/// ones this crate's widgets and the sidebar draw on top of those, the agents' and models' marks, and the app's own
/// [`drawing`]s. The whole catalog would add about 64 KB to the compressed bundle, and [`Assets`] also the file icons
/// and the services' logos, about 1 MB: nothing the browser app draws may name [`Assets`]. An icon that is not here draws nothing: the browser console names it (`WebAssets::load`).
#[cfg(any(target_family = "wasm", test))]
pub mod web_icons {
    use std::borrow::Cow;

    use gpui_kit::{AssetSource, Result, SharedString};

    gpui_kit::assets::icon_assets!(pub WebIcons, [
        // GPUI Kit's default set.
        ALargeSmall, ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Asterisk, Ban, BatteryCharging, BatteryFull,
        BatteryLow, BatteryMedium, BatteryWarning, Battery, Bell, BookOpen, Bot, Building2, Calendar, CaseSensitive,
        ChartPie, Check, ChevronDown, ChevronLeft, ChevronRight, ChevronUp, ChevronsUpDown, CircleAlert, CircleCheck,
        CircleUser, CircleX, Close, Copy, Cpu, Dash, Delete, EllipsisVertical, Ellipsis, ExternalLink, EyeOff, Eye,
        FileText, File, FolderClosed, FolderOpen, Folder, Frame, GalleryVerticalEnd, Github, Globe, HardDrive,
        HeartOff, Heart, Inbox, Info, Inspector, LayoutDashboard, LoaderCircle, Loader, Map, Maximize, MemoryStick,
        Menu, Mic, Minimize, Minus, Moon, Network, Palette, PanelBottomOpen, PanelBottom, PanelLeftClose,
        PanelLeftOpen, PanelLeft, PanelRightClose, PanelRightOpen, PanelRight, Pause, Play, Plus, Redo2, Redo,
        RefreshCw, Replace, ResizeCorner, RotateCw, Search, Settings2, Settings, SortAscending, SortDescending,
        SquareTerminal, Square, StarFill, StarOff, Star, Sun, ThumbsDown, ThumbsUp, TriangleAlert, Undo2, Undo, User,
        WholeWord, WindowClose, WindowMaximize, WindowMinimize, WindowRestore,
        // What this crate's widgets and the sidebar draw besides.
        Archive, ArchiveRestore, Bookmark, CircleQuestionMark, CloudOff, FilePenLine, FilePlus, FolderSearch, Gauge,
        GripVertical, House, Kanban, KeyRound, Laptop, ListFilter, ListOrdered, ListPlus, ListTodo, Lock, LogOut,
        MessageCircle, Monitor, Pencil, Pin, PinOff, Plug, RotateCcw, Rows3, Server, ShieldCheck, ShieldOff, SquarePen,
        Trash, Wallet, Wrench, X,
        // A Code session's transcript and dock.
        AppWindow, ArrowUpRight, Circle, CircleDot, CirclePause, Image, ListChecks, SquareCheck,
        // Its side pane.
        FileDiff, Files, GitBranch,
        // A session put aside comes back.
        AlarmClockOff,
        // What starts one.
        Cloud, MessageSquare,
        // Settings.
        AlarmClock, Blocks, BotMessageSquare, Brain, ChartColumn, Clock, FolderGit2, Gift, ScrollText, SlidersHorizontal,
        Smartphone, Sparkles,
        // Channels.
        AtSign, Bold, Code, Download, FaceSlightlySmiling, FolderPlus, Hash, Italic, Link, List, MessagesSquare, Reply,
        SquareArrowOutUpRight, Strikethrough, Users,
        // What the search finds.
        Share2, UsersRound,
        // The mode a session runs in, on its model chip.
        Shield, ShieldX,
        // The Inbox.
        CreditCard, Hand,
    ]);

    /// What the browser app draws with: [`WebIcons`], the makers' marks and the app's own [`super::drawing`]s.
    pub struct WebAssets;

    impl AssetSource for WebAssets {
        fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
            if let Some(drawing) = super::drawing(path).or_else(|| super::mark_file(path)) {
                return Ok(Some(Cow::Borrowed(drawing)));
            }
            let icon = WebIcons.load(path)?;
            if icon.is_none() {
                log::error!("{path} is not in the browser app's icons (web_icons): it draws nothing");
            }
            Ok(icon)
        }

        fn list(&self, path: &str) -> Result<Vec<SharedString>> {
            WebIcons.list(path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The browser build has every icon GPUI Kit's components draw: the default set native builds embed.
    #[test]
    fn the_browser_has_the_kit_default_icons() {
        for path in gpui_kit::assets::Assets.list("icons/").unwrap() {
            assert!(
                web_icons::WebAssets.load(&path).unwrap().is_some(),
                "{path} is not in web_icons"
            );
        }
    }

    /// The source files under these folders, as (path, text).
    fn sources(folders: &[&str]) -> Vec<(String, String)> {
        let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut folders: Vec<_> = folders.iter().map(|folder| crate_dir.join(folder)).collect();
        let mut found = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).expect("the views' source") {
                let path = entry.expect("a file").path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let text = std::fs::read_to_string(&path).expect("a source file");
                    found.push((path.display().to_string(), text));
                }
            }
        }
        found
    }

    /// The browser build has every icon the browser app, the shared Code session views, Channels, the Inbox and
    /// Settings name: a missing one draws nothing there.
    #[test]
    fn the_browser_has_the_code_session_icons() {
        let listed = include_str!("assets.rs")
            .split("icon_assets!(")
            .nth(1)
            .expect("the browser's icons");
        let listed = listed.split("]);").next().expect("the end of the list");
        // Without the comments: their words are no icons.
        let listed = listed.lines().filter(|line| !line.trim_start().starts_with("//"));
        let known: Vec<&str> = listed
            .flat_map(|line| line.split(|c: char| !c.is_alphanumeric()))
            .collect();
        let mut named = 0;
        for (path, text) in sources(&[
            "../nexus-desktop-transcript/src",
            "../nexus-desktop-assistant/src",
            "../nexus-desktop-channels/src",
            "../nexus-desktop-inbox/src",
            "../nexus-desktop-settings/src",
            "../../apps/web/src",
        ]) {
            for part in text.split("Lucide::").skip(1) {
                let icon = part.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
                named += 1;
                assert!(known.contains(&icon), "{path} draws {icon}, which web_icons lacks");
            }
        }
        assert!(named > 20, "the views name their icons as Lucide::Name: {named} found");
    }

    /// The browser build has the mark of every agent and maker a session names.
    #[test]
    fn the_browser_has_the_makers_marks() {
        for maker in MARKS
            .iter()
            .map(|(maker, _)| *maker)
            .chain(COLORED_MARKS.iter().map(|(maker, ..)| *maker))
        {
            for dark in [false, true] {
                let path = match mark(maker, dark).expect("the maker has a mark") {
                    Mark::Tinted(path) => path.to_string(),
                    Mark::Colored { path, .. } => path.to_owned(),
                };
                let loaded = web_icons::WebAssets.load(&path).expect("the mark loads");
                assert!(loaded.is_some(), "{maker} draws {path}, which web_icons lacks");
            }
        }
    }

    /// The views the browser draws name only fonts the app brings: any other name stops the page there.
    #[test]
    fn the_browser_has_the_fonts_the_views_name() {
        let call = concat!(".font_family", "(\"");
        let mut named = 0;
        for (path, text) in sources(&[
            "src",
            "../nexus-desktop-transcript/src",
            "../nexus-desktop-assistant/src",
            "../nexus-desktop-sidebar/src",
            "../nexus-desktop-rich-text/src",
            "../../apps/web/src",
        ]) {
            for part in text.split(call).skip(1) {
                let font = part.split('"').next().unwrap_or_default();
                named += 1;
                assert!(
                    ["Geist Mono", "DM Sans", ".SystemUIFont"].contains(&font),
                    "{path} asks for {font}, which the browser does not have"
                );
            }
        }
        assert!(named > 10, "the views name their fonts: {named} found");
    }

    #[test]
    #[cfg_attr(nexus_marks_held, ignore = "this build uses stand-in marks")]
    fn colored_mark_files_match_the_artwork() {
        use sha2::{Digest, Sha256};

        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/assets");
        for &(maker, light, dark, _) in COLORED_MARKS {
            for (path, _) in [light, dark] {
                let loaded = Assets.load(path).unwrap().unwrap();
                assert_eq!(&*loaded, std::fs::read(assets.join(path)).unwrap(), "{maker}: {path}");
                let expected = match path {
                    "marks/opencode-light.svg" => "0192e1384d474d2d2d4fef81c02bf6aa0d75d2d47b28a529e86c01a1664c842a",
                    "marks/opencode-dark.svg" => "c6e736136fe3c57f98ea73228907c6ac7cc1ced6216ddef1feb637d84737a2b5",
                    "marks/grok-on-light.svg" => "a127a7cd42b0450f7d3827a331b0730aab49fd99c3fe920d172475b9ffc83992",
                    "marks/grok-on-dark.svg" => "b20648e2f111d7fbc91f58b22d1e76e9885b68a163cb5a1010f7f11bf5840491",
                    "marks/spacexai-on-light.svg" => "435f412250a243399c6af46c83dbbc720d55e29dc4570fc046d9bec254d998a2",
                    "marks/spacexai-on-dark.svg" => "ce4ba444ff916e1f51cde773e69519bd9e5c7477b883a4bc1b7d39306075852f",
                    _ => panic!("missing SHA-256 for {path}"),
                };
                let digest: String = Sha256::digest(&*loaded)
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                assert_eq!(digest, expected, "{maker}: official artwork changed at {path}");
            }
        }
    }

    #[test]
    fn a_missing_colored_mark_uses_a_tinted_ring() {
        let staged = ("marks/missing.svg", MARK_STAND_IN_BYTES);
        let Mark::Tinted(path) = colored_or_stand_in(staged, true) else {
            panic!("expected the tinted stand-in");
        };
        let loaded = Assets.load(&path).unwrap().unwrap();
        assert_eq!(&*loaded, MARK_STAND_IN_BYTES);
        assert!(std::str::from_utf8(&loaded).unwrap().contains("currentColor"));
    }

    #[test]
    fn one_color_maker_marks_are_tinted_in_both_themes() {
        for maker in [
            "anthropic",
            "openai",
            "google",
            "deepseek",
            "zai",
            "meta",
            "mistral",
            "qwen",
            "nvidia",
            "nexus",
        ] {
            let path: SharedString = if maker == "nexus" {
                APP_MARK.into()
            } else {
                format!("marks/{maker}.svg").into()
            };
            for dark in [false, true] {
                assert_eq!(mark(maker, dark), Some(Mark::Tinted(path.clone())), "{maker}");
            }
        }
    }

    #[test]
    #[cfg_attr(nexus_marks_held, ignore = "the app mark is a stand-in in this tree")]
    fn the_mark_cuts_into_its_eleven_layers_each_in_the_marks_frame() {
        let layers = mark_layers();
        assert_eq!(layers.len(), 11, "the mark's 11-layer cut");
        for (index, layer) in layers.iter().enumerate() {
            let svg = std::str::from_utf8(layer).unwrap();
            assert!(
                svg.starts_with("<svg") && svg.trim_end().ends_with("</svg>"),
                "layer {index}: {svg:.80}"
            );
            assert!(svg.contains(r#"viewBox="-84 -84 168 168""#) && svg.contains("scale(0.8853)"));
            assert_eq!(svg.matches("<path").count(), 1);
            let loaded = Assets.load(&mark_layer(index)).unwrap().unwrap();
            assert_eq!(&*loaded, layer.as_slice());
        }
        // The rim is the thinnest edge, drawn first; nothing past the last layer loads.
        assert!(
            std::str::from_utf8(&layers[0])
                .unwrap()
                .contains(r#"stroke-width="0.59""#)
        );
        assert!(Assets.load(&mark_layer(11)).unwrap().is_none());
    }
}
