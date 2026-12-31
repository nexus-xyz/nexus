//! Property tests: whatever the rules accept comes out inert. A theme is only ever colours (lower-case hex), a layout
//! of known ids and one https page; no other key or text passes through, accepting what was stored gives it back
//! unchanged, and no input panics.
//!
//! The inputs are hostile: random JSON trees, valid themes with fields replaced or spliced with attack fragments
//! (markup, CSS functions, script schemes, control and direction characters, confusables, very long text), repeated
//! keys, odd escapes, numbers JSON cannot hold and deep nesting.
//!
//! Each property runs 512 cases from a fixed seed, so CI sees the same inputs every run. For a deeper local run set
//! `PROPTEST_CASES` (and `PROPTEST_RNG_SEED` for other inputs). A failure is saved under `proptest-regressions/` and
//! replayed first from then on.

use nexus_theme_rules::{account, account_theme, background, colour, layout, theme, tokens};
use proptest::prelude::*;
use proptest::test_runner::{Config, FileFailurePersistence, RngSeed};
use serde_json::{Map, Value, json};

const CASES: u32 = 512;
const SEED: u64 = 0x7e3e_5eed;

fn config() -> Config {
    // The default reads PROPTEST_CASES and PROPTEST_RNG_SEED; only an unset one takes ours.
    let mut config = Config {
        failure_persistence: Some(Box::new(FileFailurePersistence::Direct(
            "proptest-regressions/properties.txt",
        ))),
        ..Config::default()
    };
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = CASES;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        config.rng_seed = RngSeed::Fixed(SEED);
    }
    config
}

// ---- What may come out -------------------------------------------------------------------------------------------

/// Text that must never reach a stored theme outside its description and page.
const UNSAFE: &[&str] = &[
    "url(",
    "var(",
    "expression(",
    "javascript:",
    "data:",
    ";",
    "<",
    ">",
    "{",
    "}",
    "\\",
];

/// `#rrggbb` or `#rrggbbaa`, lower case.
fn hex_ok(text: &str) -> bool {
    matches!(text.len(), 7 | 9)
        && text.starts_with('#')
        && text[1..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// An id, key or name: none of [`UNSAFE`] and no control character.
fn assert_plain(text: &str) {
    let lower = text.to_lowercase();
    for bad in UNSAFE {
        assert!(!lower.contains(bad), "{text:?} holds {bad:?}");
    }
    assert!(
        !text.chars().any(char::is_control),
        "{text:?} holds a control character"
    );
}

/// The page a layout opens: https, a host the reader accepts, nothing a browser would strip or rewrite.
fn assert_page(url: &str) {
    assert!(
        url.get(..8)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://")),
        "{url:?} is not https"
    );
    assert!(
        layout::https_domain(url).is_some(),
        "{url:?} has no host the reader accepts"
    );
    assert!(
        !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\'),
        "{url:?} holds white space, a control character or a backslash"
    );
    let rest = &url[8..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    assert!(!authority.contains('@'), "{url:?} has credentials");
}

/// A list of ids from `known`, each once.
fn assert_ids(value: &Value, known: &[&str]) {
    let list = value.as_array().expect("a list of ids");
    for (at, id) in list.iter().enumerate() {
        let id = id.as_str().expect("an id");
        assert!(known.contains(&id), "unknown id {id:?}");
        assert!(!list[..at].contains(&Value::from(id)), "{id:?} twice");
    }
}

fn assert_keys(object: &Map<String, Value>, allowed: &[&str]) {
    for key in object.keys() {
        assert!(allowed.contains(&key.as_str()), "key {key:?} survived");
    }
}

/// A stored layout: known parts, known ids, one https page for the browser.
fn assert_layout(value: &Value) {
    let object = value.as_object().expect("a layout object");
    assert_keys(object, &["focus", "sidePane", "sidebar"]);
    if let Some(focus) = object.get("focus") {
        let focus = focus.as_object().expect("a focus object");
        assert_keys(focus, &["tool", "width", "openOnStart", "url"]);
        let tool = focus["tool"].as_str().expect("a tool");
        assert!(layout::FOCUS_TOOLS.contains(&tool), "focus tool {tool:?}");
        if let Some(width) = focus.get("width") {
            let width = width.as_f64().expect("a width");
            assert!(
                (layout::WIDTH_MIN..=layout::WIDTH_MAX).contains(&width),
                "width {width}"
            );
        }
        if let Some(open) = focus.get("openOnStart") {
            assert!(open.is_boolean(), "openOnStart {open}");
        }
        if let Some(url) = focus.get("url") {
            assert_eq!(tool, "browser", "a page for {tool}");
            assert_page(url.as_str().expect("a page address"));
        }
    }
    if let Some(pane) = object.get("sidePane") {
        let pane = pane.as_object().expect("a side pane object");
        assert_keys(pane, &["tabs"]);
        assert_ids(&pane["tabs"], layout::TOOLS);
    }
    if let Some(places) = object.get("sidebar") {
        assert_ids(places, layout::PLACES);
    }
}

/// One stored mode: known tokens of `set`, each a lower-case hex colour.
fn assert_mode(value: &Value, set: &tokens::TokenSet) {
    let object = value.as_object().expect("a mode object");
    assert!(!object.is_empty(), "an empty mode");
    for (token, colour) in object {
        assert!(set.tokens.contains(&token.as_str()), "unknown token {token:?}");
        let colour = colour.as_str().expect("a colour");
        assert!(hex_ok(colour), "{token}: {colour:?} is not lower-case hex");
    }
}

/// A stored background: its keys, two asset references, numbers in range and lower-case `#rrggbb` sky colours.
fn assert_background(value: &Value) {
    let object = value.as_object().expect("a background object");
    assert_keys(object, background::KEYS);
    assert_eq!(object["kind"], background::KIND);
    for key in ["scene", "mask"] {
        let asset = object[key].as_str().expect("an asset");
        assert!(background::asset_ok(asset), "{key}: {asset:?}");
    }
    let size = object["size"].as_array().expect("a size");
    assert_eq!(size.len(), 2);
    let width = size[0].as_u64().expect("a width");
    let height = size[1].as_u64().expect("a height");
    assert!(
        (background::WIDTH_MIN..=background::WIDTH_MAX).contains(&width),
        "width {width}"
    );
    assert!(
        (background::HEIGHT_MIN..=background::HEIGHT_MAX).contains(&height),
        "height {height}"
    );
    let in_range = |key: &str, min: f64, max: f64| {
        let n = object[key].as_f64().expect("a number");
        assert!((min..=max).contains(&n), "{key} {n}");
        // A whole number is stored as an integer, so JavaScript writes it the same way.
        assert!(
            n.fract() != 0.0 || object[key].is_u64(),
            "{key} {n} is not stored as an integer"
        );
    };
    in_range("horizon", background::HORIZON_MIN, background::HORIZON_MAX);
    in_range("clouds", 0.0, background::CLOUDS_MAX);
    in_range("wind", 0.0, background::WIND_MAX);
    let sky = object["sky"].as_array().expect("a sky");
    assert!((background::SKY_MIN..=background::SKY_MAX).contains(&sky.len()));
    for colour in sky {
        let colour = colour.as_str().expect("a colour");
        assert!(hex_ok(colour) && colour.len() == 7, "sky {colour:?}");
    }
}

/// A stored theme of `set`: `{ light?, dark?, layout?, background? }`, a mode at least.
fn assert_theme(value: &Value, set: &tokens::TokenSet) {
    let object = value.as_object().expect("a theme object");
    assert_keys(object, &["light", "dark", "layout", "background"]);
    if let Some(background) = object.get("background") {
        assert_background(background);
    }
    assert!(object.contains_key("light") || object.contains_key("dark"), "no mode");
    for mode in ["light", "dark"] {
        if let Some(colours) = object.get(mode) {
            assert_mode(colours, set);
        }
    }
    if let Some(layout) = object.get("layout") {
        assert_layout(layout);
    }
}

/// A theme as the account stores it.
fn assert_account_theme(value: &Value) {
    let object = value.as_object().expect("a theme object");
    assert_keys(object, account_theme::KEYS);
    assert_eq!(object["version"], 1);
    let name = object["name"].as_str().expect("a name");
    assert!(account_theme::name_ok(name) && name == name.trim(), "name {name:?}");
    assert_plain(name);
    if let Some(description) = object.get("description") {
        let text = description.as_str().expect("a description");
        assert!(
            !text.is_empty() && text == text.trim(),
            "description {text:?} is not trimmed"
        );
        assert!(
            text.chars().count() <= account_theme::DESCRIPTION_MAX,
            "description too long"
        );
        // Format characters: bidi marks, embeddings, overrides and isolates, zero-width characters, the byte order mark.
        let format = |c: char| matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
        assert!(
            !text
                .chars()
                .any(|c| c == '<' || c == '>' || c.is_control() || format(c)),
            "description {text:?} holds markup, a control or a format character"
        );
    }
    let mut theme = object.clone();
    theme.retain(|key, _| ["light", "dark", "layout", "background"].contains(&key.as_str()));
    assert_theme(&Value::Object(theme), &tokens::ACCOUNT);
}

/// The account's record as it would be sent back: `{ selected, imported: [{ id, theme }] }`.
fn record_json(record: &account::Record) -> Value {
    json!({
        "selected": record.selected,
        "imported": record
            .imported
            .iter()
            .map(|(id, theme)| json!({ "id": id, "theme": theme }))
            .collect::<Vec<_>>(),
    })
}

fn assert_record(record: &account::Record) {
    assert_plain(&record.selected);
    assert!(account::is_slug(&record.selected), "selected {:?}", record.selected);
    assert!(record.imported.len() <= account::MAX_IMPORTED);
    for (at, (id, theme)) in record.imported.iter().enumerate() {
        assert!(account::is_custom_id(id), "id {id:?}");
        assert!(
            !record.imported[..at].iter().any(|(seen, _)| seen == id),
            "{id:?} twice"
        );
        assert_account_theme(theme);
    }
}

fn assert_worn(worn: &nexus_theme_rules::Theme) {
    for colours in [&worn.light, &worn.dark].into_iter().flatten() {
        assert_mode(&theme::mode_json(colours), &tokens::ACCOUNT);
    }
    if let Some(layout) = &worn.layout {
        assert_layout(&layout::to_json(layout));
    }
    if let Some(scene) = &worn.background {
        assert_background(&background::to_json(scene));
    }
}

/// Every entry point on `input`: each answer it accepts is inert, and accepting that answer again changes nothing.
fn check_everything(input: &Value) {
    if let Ok(checked) = account_theme::check(input) {
        let stored = account_theme::to_json(&checked);
        assert_account_theme(&stored);
        let again = account_theme::check(&stored).expect("the stored theme is accepted");
        assert_eq!(again, checked);
        assert_eq!(account_theme::to_json(&again), stored);
    }
    for set in [&tokens::ACCOUNT, &tokens::CATALOG] {
        if let Ok(parsed) = theme::parse(input, set) {
            let stored = theme::stored_json(input, set).expect("a parsed theme is stored");
            assert_theme(&stored, set);
            assert_eq!(theme::parse(&stored, set).as_ref(), Ok(&parsed));
            assert_eq!(theme::stored_json(&stored, set).as_ref(), Ok(&stored));
        }
    }
    if let Ok(parsed) = layout::parse(input) {
        let stored = layout::to_json(&parsed);
        assert_layout(&stored);
        assert_eq!(layout::parse(&stored).as_ref(), Ok(&parsed));
    }
    let records = [
        account::check(input),
        account::check_write(input),
        account::read(input).map_err(|refusal| vec![refusal]),
    ];
    for record in records.into_iter().flatten() {
        assert_record(&record);
        let sent = record_json(&record);
        assert_eq!(account::check_write(&sent).as_ref(), Ok(&record));
        if let Ok(Some(worn)) = record.resolve() {
            assert_plain(&worn.id);
            assert_worn(&worn.theme);
        }
    }
    if let Some(Ok(parsed)) = layout::from_account(input) {
        assert_layout(&layout::to_json(&parsed));
    }
}

// ---- Hostile input -----------------------------------------------------------------------------------------------

const FRAGMENTS: &[&str] = &[
    "<script>",
    "</script>",
    "</style>",
    "<",
    ">",
    ";",
    "}",
    "{",
    "url(",
    "var(",
    "expression(",
    "javascript:",
    "JavaScript:",
    "data:",
    "!important",
    "/*",
    "*/",
    "&lt;",
    "&#60;",
    "\\3c",
    "\\u003c",
    "\0",
    "\u{1}",
    "\u{1b}",
    "\t",
    "\n",
    "\r",
    "\u{b}",
    "\u{7f}",
    "\u{85}",
    "\u{9f}",
    "\u{a0}",
    "\u{2028}",
    "\u{3000}",
    "\u{202e}",
    "\u{202d}",
    "\u{2066}",
    "\u{200b}",
    "\u{200d}",
    "\u{feff}",
    "\u{fffd}",
    "\u{10ffff}",
    "\\",
    "@",
    "/",
    "?",
    "#",
    "%",
    "%00",
    "%2e",
    "'",
    "\"",
    "(",
    ")",
    ",",
    ":",
    ".",
    " ",
    "-",
    "_",
    "\u{3002}",
    "\u{ff0e}",
    "\u{ff03}",
    "\u{ff08}",
    "\u{ff1c}",
    "\u{430}",
    "\u{212a}",
    "\u{301}",
    "\u{660}",
    "xn--",
    "https://",
    "HTTPS://",
    "http://",
    "//",
    "0x",
    "ff",
    "1e999",
    "NaN",
    "Infinity",
    "-1",
    "255",
];

/// Valid pieces, so a splice often stays close to something the rules accept.
const VALID: &[&str] = &[
    "#1c1c1e",
    "#ABCDEF",
    "#abc",
    "#ffffff80",
    "rgb(10 20 30)",
    "oklch(50% 0.1 120)",
    "https://example.com",
    "https://b\u{fc}cher.example/a",
    "https://arxiv.org:8443/",
    "browser",
    "terminal",
    "files",
    "changes",
    "artifacts",
    "agents",
    "side-chat",
    "assistant",
    "new-session",
    "search",
    "inbox",
    "more",
    "custom-a",
    "custom-b",
    "nexus",
    "graphite",
    "Quiet",
    "Caf\u{e9} 2",
];

fn piece() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => prop::sample::select(FRAGMENTS).prop_map(str::to_string),
        2 => "[a-zA-Z0-9.-]{0,8}",
        2 => prop::sample::select(VALID).prop_map(str::to_string),
        1 => any::<char>().prop_map(String::from),
    ]
}

/// Text built from attack fragments, valid pieces and any character; now and then very long.
fn hostile() -> impl Strategy<Value = String> {
    prop_oneof![
        20 => prop::collection::vec(piece(), 0..8).prop_map(|pieces| pieces.concat()),
        1 => (piece(), 1usize..4000).prop_map(|(piece, times)| piece.repeat(times)),
    ]
}

/// Colours in every syntax the account form reads, in mixed case and spacing.
fn colour_text() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<[u8; 3]>().prop_map(|[r, g, b]| format!("#{r:02X}{g:02x}{b:02X}")),
        any::<[u8; 4]>().prop_map(|[r, g, b, a]| format!("#{r:02x}{g:02X}{b:02x}{a:02X}")),
        (0u8..16, 0u8..16, 0u8..16).prop_map(|(r, g, b)| format!("#{r:X}{g:x}{b:X}")),
        (any::<u8>(), any::<u8>(), any::<u8>(), 0.0f64..=1.0)
            .prop_map(|(r, g, b, a)| format!(" rgba({r}, {g} ,{b} / {a:.3}) ")),
        (0.0f64..=1.0, 0.0f64..=0.5, -720.0f64..720.0)
            .prop_map(|(l, c, h)| format!("OKLCH({:.1}% {c:.3} {h:.1}deg)", l * 100.)),
    ]
}

/// Every key the schemas know, so a random tree often has the right shape.
fn known_keys() -> Vec<&'static str> {
    let mut keys = vec![
        "focus",
        "sidePane",
        "sidebar",
        "tabs",
        "tool",
        "width",
        "openOnStart",
        "url",
        "selected",
        "imported",
        "id",
        "theme",
    ];
    keys.extend(account_theme::KEYS);
    keys.extend(tokens::ACCOUNT.tokens);
    keys.extend(tokens::CATALOG.tokens);
    keys
}

fn key() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => prop::sample::select(known_keys()).prop_map(str::to_string),
        1 => hostile(),
    ]
}

fn json_leaf() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        prop::num::f64::NORMAL.prop_map(Value::from),
        prop::sample::select(
            &[
                0.0,
                -0.0,
                0.3,
                0.5,
                0.7,
                0.700_000_000_000_000_1,
                1.,
                1e308,
                f64::MIN_POSITIVE
            ][..]
        )
        .prop_map(Value::from),
        hostile().prop_map(Value::from),
        colour_text().prop_map(Value::from),
    ]
}

/// A random JSON tree, at most 5 deep.
fn json_tree() -> impl Strategy<Value = Value> {
    json_leaf().prop_recursive(5, 48, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::from),
            prop::collection::vec((key(), inner), 0..6)
                .prop_map(|entries| Value::Object(entries.into_iter().collect())),
        ]
    })
}

fn any_value() -> impl Strategy<Value = Value> {
    prop_oneof![
        3 => hostile().prop_map(Value::from),
        2 => colour_text().prop_map(Value::from),
        2 => prop::sample::select(VALID).prop_map(Value::from),
        2 => json_tree(),
    ]
}

// ---- Valid inputs and their mutations ----------------------------------------------------------------------------

fn layout_json() -> Value {
    json!({
        "focus": { "tool": "browser", "width": 0.5, "openOnStart": true, "url": "https://example.com/start" },
        "sidePane": { "tabs": layout::TOOLS },
        "sidebar": layout::PLACES,
    })
}

fn background_json() -> Value {
    json!({
        "kind": "pixel-scene",
        "scene": format!("sha256:{}", "a1".repeat(32)),
        "mask": format!("sha256:{}", "0f".repeat(32)),
        "size": [384, 216],
        "horizon": 0.514,
        "sky": ["#24193F", "#4e2a66", "#b9466a", "#f8bd92"],
        "clouds": 1.1,
        "wind": 1.0,
    })
}

fn account_theme_json() -> Value {
    json!({
        "version": 1,
        "name": "Quiet Harbor",
        "description": "Calm blues.",
        "light": { "nx-bg": "#ffffff", "nx-fg": "#1C1C1E" },
        "dark": { "nx-bg": "rgb(16 24 32)" },
        "layout": layout_json(),
        "background": background_json(),
    })
}

fn catalog_json() -> Value {
    json!({
        "light": { "main": "#FBFBFC", "text": "#1C1C1E", "hover": "#00000010" },
        "dark": { "main": "#18181A" },
        "layout": layout_json(),
        "background": background_json(),
    })
}

fn account_json() -> Value {
    json!({
        "selected": "custom-a",
        "imported": [
            { "id": "custom-a", "theme": account_theme_json() },
            { "id": "custom-b", "theme": { "version": 1, "name": "B", "dark": { "nx-bg": "#000000" } } },
        ],
        "version": 3,
    })
}

const LAYOUT_PATHS: &[&str] = &[
    "",
    "focus",
    "focus/tool",
    "focus/url",
    "focus/url",
    "focus/width",
    "focus/openOnStart",
    "sidePane",
    "sidePane/tabs",
    "sidePane/tabs/0",
    "sidePane/tabs/6",
    "sidebar",
    "sidebar/0",
    "sidebar/4",
];

const THEME_PATHS: &[&str] = &[
    "",
    "version",
    "name",
    "description",
    "description",
    "light",
    "light/nx-bg",
    "light/nx-fg",
    "dark",
    "dark/nx-bg",
    "layout",
    "layout/focus/tool",
    "layout/focus/url",
    "layout/focus/url",
    "layout/focus/width",
    "layout/sidePane/tabs/0",
    "layout/sidebar/4",
    "background",
    "background/kind",
    "background/scene",
    "background/size/0",
    "background/horizon",
    "background/sky/1",
    "background/wind",
];

const CATALOG_PATHS: &[&str] = &[
    "",
    "light",
    "light/main",
    "light/text",
    "light/hover",
    "dark",
    "dark/main",
    "layout",
    "layout/focus/url",
    "layout/sidePane/tabs",
    "background",
    "background/mask",
    "background/size",
    "background/sky",
    "background/sky/0",
    "background/clouds",
];

const ACCOUNT_PATHS: &[&str] = &[
    "",
    "selected",
    "version",
    "imported",
    "imported/0",
    "imported/0/id",
    "imported/1/id",
    "imported/0/theme",
    "imported/0/theme/name",
    "imported/0/theme/description",
    "imported/0/theme/light/nx-bg",
    "imported/0/theme/layout/focus/url",
    "imported/0/theme/layout/sidebar/0",
    "imported/1/theme/dark/nx-bg",
];

#[derive(Debug, Clone)]
enum Edit {
    /// Replace the value at a path.
    Set(Vec<String>, Value),
    /// Splice text at the start (`true`) or end of the text at a path.
    Splice(Vec<String>, String, bool),
    /// Remove the value at a path.
    Remove(Vec<String>),
}

fn path(bases: &'static [&'static str]) -> impl Strategy<Value = Vec<String>> {
    (prop::sample::select(bases), prop::option::weighted(0.25, key())).prop_map(|(base, extra)| {
        let mut path: Vec<String> = base
            .split('/')
            .filter(|part| !part.is_empty())
            .map(String::from)
            .collect();
        path.extend(extra);
        path
    })
}

fn edit(bases: &'static [&'static str]) -> impl Strategy<Value = Edit> {
    prop_oneof![
        3 => (path(bases), any_value()).prop_map(|(path, value)| Edit::Set(path, value)),
        4 => (path(bases), hostile(), any::<bool>()).prop_map(|(path, text, front)| Edit::Splice(path, text, front)),
        1 => path(bases).prop_map(Edit::Remove),
    ]
}

/// The value at `path`, made if missing: an object key, or an array index (wrapped to the array's length).
fn slot<'a>(value: &'a mut Value, path: &[String]) -> &'a mut Value {
    let Some((first, rest)) = path.split_first() else {
        return value;
    };
    if !matches!(value, Value::Object(_)) && !matches!(value, Value::Array(list) if !list.is_empty()) {
        *value = Value::Object(Map::new());
    }
    let next = match value {
        Value::Array(list) => {
            let at = first.parse::<usize>().unwrap_or(0) % list.len();
            &mut list[at]
        }
        Value::Object(map) => map.entry(first.clone()).or_insert(Value::Null),
        _ => unreachable!("made an object above"),
    };
    slot(next, rest)
}

fn apply(value: &mut Value, edit: &Edit) {
    match edit {
        Edit::Set(path, new) => *slot(value, path) = new.clone(),
        Edit::Splice(path, text, front) => match slot(value, path) {
            Value::String(old) if *front => old.insert_str(0, text),
            Value::String(old) => old.push_str(text),
            other => *other = Value::from(text.as_str()),
        },
        Edit::Remove(path) => {
            let Some((last, parent)) = path.split_last() else {
                *value = Value::Null;
                return;
            };
            match slot(value, parent) {
                Value::Object(map) => {
                    map.shift_remove(last);
                }
                Value::Array(list) if !list.is_empty() => {
                    let at = last.parse::<usize>().unwrap_or(0) % list.len();
                    list.remove(at);
                }
                _ => {}
            }
        }
    }
}

/// `base` with one to three edits.
fn mutated(base: fn() -> Value, bases: &'static [&'static str]) -> impl Strategy<Value = Value> {
    prop::collection::vec(edit(bases), 1..4).prop_map(move |edits| {
        let mut value = base();
        for edit in &edits {
            apply(&mut value, edit);
        }
        value
    })
}

/// JSON text a parser must get through: repeated keys, odd escapes, numbers JSON cannot hold, deep nesting, noise.
fn json_text() -> impl Strategy<Value = String> {
    const ESCAPES: &[&str] = &[
        "\\u0000",
        "\\u001f",
        "\\u007f",
        "\\ud800",
        "\\udfff",
        "\\ud83d\\ude00",
        "\\u202e",
        "\\u003c",
        "\\u003e",
        r"\/",
        r"\\",
        r#"\""#,
        r"\x41",
        r"\u12",
        "\0",
        "\n",
    ];
    const NUMBERS: &[&str] = &[
        "NaN",
        "Infinity",
        "-Infinity",
        "1e999",
        "-1e999",
        "1e-999",
        "5e-1",
        "0.5e0",
        "0.30000000000000004",
        "0.7000000000000001",
        "-0",
        "00.5",
        ".5",
        "0x1",
        "1_0",
    ];
    prop_oneof![
        // A key repeated after a valid theme: the parser keeps the last.
        (key(), any_value()).prop_map(|(key, value)| {
            let text = account_theme_json().to_string();
            format!("{},{}:{value}}}", &text[..text.len() - 1], Value::from(key))
        }),
        // A key repeated before: the first place, the last value.
        (key(), any_value()).prop_map(|(key, value)| {
            let text = account_theme_json().to_string();
            format!("{{{}:{value},{}", Value::from(key), &text[1..])
        }),
        prop::collection::vec(prop::sample::select(ESCAPES), 0..6).prop_map(|escapes| {
            format!(
                r##"{{"version":1,"name":"Q","description":"a{}","dark":{{"nx-bg":"#101820"}}}}"##,
                escapes.concat()
            )
        }),
        prop::sample::select(NUMBERS)
            .prop_map(|n| format!(r#"{{"focus":{{"tool":"browser","width":{n}}},"sidebar":{n}}}"#)),
        (1usize..300, any::<bool>()).prop_map(|(depth, object)| {
            if object {
                format!("{}1{}", r#"{"layout":"#.repeat(depth), "}".repeat(depth))
            } else {
                format!("{}{}", "[".repeat(depth), "]".repeat(depth))
            }
        }),
        prop::collection::vec(piece(), 0..12).prop_map(|pieces| pieces.concat()),
    ]
}

// ---- The properties ----------------------------------------------------------------------------------------------

#[test]
fn the_valid_bases_are_accepted() {
    assert!(account_theme::check(&account_theme_json()).is_ok());
    assert!(theme::parse(&catalog_json(), &tokens::CATALOG).is_ok());
    assert!(layout::parse(&layout_json()).is_ok());
    assert!(account::check(&account_json()).is_ok());
    check_everything(&account_json());
    check_everything(&account_theme_json());
    check_everything(&catalog_json());
    check_everything(&layout_json());
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn random_trees_come_out_inert(input in json_tree()) {
        check_everything(&input);
    }

    #[test]
    fn mutated_account_themes_come_out_inert(input in mutated(account_theme_json, THEME_PATHS)) {
        check_everything(&input);
    }

    #[test]
    fn mutated_catalog_manifests_come_out_inert(input in mutated(catalog_json, CATALOG_PATHS)) {
        check_everything(&input);
    }

    #[test]
    fn mutated_layouts_come_out_inert(input in mutated(layout_json, LAYOUT_PATHS)) {
        check_everything(&input);
    }

    #[test]
    fn mutated_accounts_come_out_inert(input in mutated(account_json, ACCOUNT_PATHS)) {
        check_everything(&input);
    }

    #[test]
    fn hostile_json_text_never_panics(text in json_text()) {
        if let Ok(input) = serde_json::from_str::<Value>(&text) {
            check_everything(&input);
        }
    }

    #[test]
    fn colours_come_out_as_lower_case_hex(
        text in prop_oneof![
            colour_text(),
            hostile(),
            (colour_text(), hostile(), any::<bool>())
                .prop_map(|(colour, text, front)| if front { text + &colour } else { colour + &text }),
        ]
    ) {
        if colour::parse(&text).is_some() {
            prop_assert!(hex_ok(&text.to_ascii_lowercase()), "{:?} read as hex", text);
        }
        for parsed in [colour::parse(&text), colour::parse_css(&text)].into_iter().flatten() {
            let hex = colour::to_hex(parsed);
            prop_assert!(hex_ok(&hex), "{:?} wrote {:?}", text, hex);
            prop_assert_eq!(colour::parse_css(&hex), Some(parsed));
            prop_assert_eq!(colour::parse(&hex), Some(parsed));
        }
    }

    #[test]
    fn a_page_host_is_plain(
        address in prop_oneof![
            hostile(),
            hostile().prop_map(|text| format!("https://{text}")),
            (prop::sample::select(VALID), hostile()).prop_map(|(valid, text)| format!("{valid}{text}")),
        ]
    ) {
        if let Some(host) = layout::https_domain(&address) {
            prop_assert!(!host.is_empty());
            prop_assert_eq!(&host, &host.to_lowercase());
            prop_assert!(
                !host.chars().any(|c| c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '\\' | '@' | '/' | '?' | '#' | '%' | '<' | '>' | '(' | ')' | ';')),
                "{:?} gave host {:?}", address, host
            );
        }
    }
}
