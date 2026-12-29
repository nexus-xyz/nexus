//! nexus-theme-rules for JavaScript: each call takes JSON and answers JSON, so the web and any JavaScript runtime with
//! WebAssembly apply the very rules the desktop and the server do.
//!
//! [`check`] takes a kind and a JSON input and answers `{ "ok": true, … }`, or `{ "ok": false, "code", "at", "codes",
//! "refusals" }`: the first refusal's code and place, then every refusal.
//!
//! - `account_theme`: a theme as the account keeps it. Answers `name`, `modes`, `layout` (whether it carries one), each
//!   mode as stored (`light`, `dark`), the layout as stored (`layoutJson`) and the whole theme as stored (`json`).
//! - `catalog_manifest`: a catalog manifest. Answers the same theme fields, without `name` and `json`.
//! - `layout`: a theme's layout. Answers `focus`, `tools` and the layout as stored (`json`).
//! - `account`: the account's choice (`{ selected, imported }`). Answers `imported` (how many), `worn` (an id, or `null`
//!   for Nexus's own look) and, for a worn theme, its theme fields.
//!
//! The kinds and the fields are the shared fixtures' (`crates/nexus-theme-rules/fixtures`), so a JavaScript test runs
//! the same cases.
//!
//! The page notice ([`nexus_theme_rules::page_notice`]): [`theme_page`], [`page_host`], [`decide`] and [`trusted`],
//! with the names and JSON shapes of the kit's TypeScript port.

mod page;
mod report;

use nexus_theme_rules::{Refusal, colour, page_notice};
use serde_json::Value;
use wasm_bindgen::prelude::wasm_bindgen;

pub use report::check_value;

/// `input` (JSON text) checked as `kind`; the answer is JSON text.
#[wasm_bindgen]
pub fn check(kind: &str, input: &str) -> String {
    let answer = match serde_json::from_str::<Value>(input) {
        Ok(value) => check_value(kind, &value),
        Err(_) => report::refused(&[Refusal {
            code: "not_json",
            at: String::new(),
        }]),
    };
    answer.to_string()
}

/// WCAG contrast between two colours in any syntax the rules read, or `NaN` when either is not a colour.
#[wasm_bindgen]
pub fn contrast(a: &str, b: &str) -> f64 {
    let read = |text: &str| colour::parse(text).or_else(|| colour::parse_css(text));
    match (read(a), read(b)) {
        (Some(a), Some(b)) => colour::contrast(a, b),
        _ => f64::NAN,
    }
}

/// JSON text read as a value, or `null` when it is not JSON.
fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

/// The page of `theme` (JSON text, as the account keeps it) under `id`: `{ theme, name, hash, url, onStart }` as JSON
/// text, or `null`.
#[wasm_bindgen(js_name = themePage)]
pub fn theme_page(id: &str, theme: &str) -> String {
    page::theme_page(id, &json(theme)).to_string()
}

/// The host of `page` (JSON text, as [`theme_page`] gave it), as the notice shows it: never its path.
#[wasm_bindgen(js_name = pageHost)]
pub fn page_host(page: &str) -> String {
    page::page_host(&json(page))
}

/// What to do about `page` (JSON text, `null` for none): `nothing`, `open`, `ask`, `offer` or `closed`. `answer`:
/// `agreed`, `not_now` or empty; `arrival`: `picked` or `synced`.
#[wasm_bindgen]
pub fn decide(page: &str, trusted: bool, answer: &str, arrival: &str) -> String {
    page::decide(&json(page), trusted, answer, arrival).to_string()
}

/// Whether a catalog theme's `trust` skips the question.
#[wasm_bindgen]
pub fn trusted(trust: Option<String>) -> bool {
    page_notice::trusted(trust.as_deref())
}
