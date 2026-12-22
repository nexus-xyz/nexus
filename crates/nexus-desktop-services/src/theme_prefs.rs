//! What this computer keeps about a theme's layout, in the app's own settings file (`paths.rs`):
//!
//! - `themeLayout`: false once the person reset the layout to Nexus's own (`layout.theme`); absent is on.
//! - `themePages`: the person's answers about a theme's web page on this computer, each for one theme as written and one
//!   page: `{ theme, hash, url, agreed }`. Agreed, the page opens as the theme's layout says; Not now, it stays closed.
//!
//! And, for trying a layout before Gateway carries one, `theme-layout.json` beside that file.

use std::sync::atomic::{AtomicU8, Ordering};

use serde_json::Value;

use crate::paths;

const ON: &str = "themeLayout";
const PAGES: &str = "themePages";
/// The most answers kept: the oldest goes first.
const PAGES_MAX: usize = 32;

/// `layout_on` in memory, since views read it as they draw: not read yet, off or on.
static LAYOUT_ON: AtomicU8 = AtomicU8::new(UNREAD);
const UNREAD: u8 = 0;
const OFF: u8 = 1;
const YES: u8 = 2;

/// Whether the person wears the theme's layout: on unless they reset it.
pub fn layout_on() -> bool {
    match LAYOUT_ON.load(Ordering::Relaxed) {
        OFF => false,
        YES => true,
        _ => {
            let on = paths::stored_setting(ON)
                .and_then(|value| value.as_bool())
                .unwrap_or(true);
            LAYOUT_ON.store(if on { YES } else { OFF }, Ordering::Relaxed);
            on
        }
    }
}

pub fn save_layout_on(on: bool) -> Result<(), String> {
    paths::try_update_app_settings(|stored| {
        if on {
            stored.remove(ON);
        } else {
            stored.insert(ON.into(), Value::Bool(false));
        }
    })?;
    LAYOUT_ON.store(if on { YES } else { OFF }, Ordering::Relaxed);
    Ok(())
}

fn answers() -> Vec<Value> {
    match paths::stored_setting(PAGES) {
        Some(Value::Array(list)) => list,
        _ => Vec::new(),
    }
}

fn is_page(entry: &Value, theme: &str) -> bool {
    entry.get("theme").and_then(Value::as_str) == Some(theme)
}

/// The person's answer about theme `theme`, as written (`hash`), opening `url`: `Some(true)` agreed, `Some(false)` Not
/// now, `None` not asked yet on this computer.
pub fn page_answer(theme: &str, hash: &str, url: &str) -> Option<bool> {
    answers()
        .iter()
        .find(|entry| {
            is_page(entry, theme)
                && entry.get("hash").and_then(Value::as_str) == Some(hash)
                && entry.get("url").and_then(Value::as_str) == Some(url)
        })
        .and_then(|entry| entry.get("agreed")?.as_bool())
}

/// Keep the person's answer about `theme`, in place of any earlier one about it.
pub fn save_page_answer(theme: &str, hash: &str, url: &str, agreed: bool) -> Result<(), String> {
    let mut kept: Vec<Value> = answers().into_iter().filter(|entry| !is_page(entry, theme)).collect();
    kept.push(serde_json::json!({ "theme": theme, "hash": hash, "url": url, "agreed": agreed }));
    let kept = kept.split_off(kept.len().saturating_sub(PAGES_MAX));
    paths::try_update_app_settings(|stored| {
        stored.insert(PAGES.into(), Value::from(kept));
    })
}

/// `theme-layout.json` beside the app's settings file, as JSON, when there is one.
pub fn local_layout() -> Option<Value> {
    let file = paths::app_settings_file()?.with_file_name("theme-layout.json");
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}
