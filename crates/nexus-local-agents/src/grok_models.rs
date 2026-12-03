//! Model discovery from Grok's local cache.
//!
//! A visible model's reasoning levels are its `reasoning_efforts`: each `value`, or `id` when `value` is missing.
//! Only low, medium, high, and xhigh are kept ([`grok_reasoning_effort`]). An explicit
//! `supports_reasoning_effort: false`, or no list, leaves that model with no levels, so the picker stays hidden
//! for it. A missing field does not drop the model.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::models::{Effort, Model};

#[derive(Deserialize)]
struct Cache {
    // serde_json's preserve_order keeps Grok's catalog order.
    models: Map<String, Value>,
}

#[derive(Deserialize)]
struct Entry {
    info: Info,
}

#[derive(Deserialize)]
struct Info {
    id: String,
    name: Option<String>,
    #[serde(default)]
    hidden: bool,
}

/// Read Grok's own `models_cache.json` from its profile directory.
/// Ignore a relative profile override.
/// Return `None` if the cache is missing, unreadable, invalid, or lists no visible models.
pub(crate) async fn discover(env: Option<&HashMap<String, String>>) -> Option<Vec<Model>> {
    let get = |key: &str| match env {
        Some(env) => env.get(key).cloned(),
        None => std::env::var(key).ok(),
    };
    let profile = crate::grok::profile_dir(&get)?;
    let bytes = tokio::fs::read(profile.join("models_cache.json")).await.ok()?;
    let cache: Cache = serde_json::from_slice(&bytes).ok()?;
    let models: Vec<_> = cache
        .models
        .into_values()
        .filter_map(|value| {
            let efforts = value.get("info").map(efforts_of).unwrap_or_default();
            let info = serde_json::from_value::<Entry>(value).ok()?.info;
            (!info.hidden && !info.id.is_empty()).then_some((info, efforts))
        })
        .map(|(info, efforts)| Model {
            name: info
                .name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| info.id.clone()),
            id: info.id,
            efforts,
            resolved_id: None,
            fast: false,
        })
        .collect();
    (!models.is_empty()).then_some(models)
}

/// The `reasoning_effort` value for a level Grok sets.
/// Its models list low, medium, and high, and some list xhigh. It sets no `none`, `minimal`, `max`, or `ultra`.
pub fn grok_reasoning_effort(effort: Effort) -> Option<&'static str> {
    match effort {
        Effort::Low | Effort::Medium | Effort::High | Effort::Xhigh => Some(effort.as_str()),
        Effort::Disabled | Effort::Minimal | Effort::Max | Effort::Ultra => None,
    }
}

/// The reasoning levels one cache `info` lists, lowest first.
/// An explicit `supports_reasoning_effort: false`, or no list, means none.
/// A level [`grok_reasoning_effort`] does not map is left out, so the picker cannot offer one the session refuses.
fn efforts_of(info: &Value) -> Vec<Effort> {
    if info.get("supports_reasoning_effort").and_then(Value::as_bool) == Some(false) {
        return Vec::new();
    }
    let mut efforts: Vec<Effort> = info
        .get("reasoning_efforts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(level_token)
        .filter_map(Effort::parse)
        .filter(|effort| grok_reasoning_effort(*effort).is_some())
        .collect();
    efforts.sort();
    efforts.dedup();
    efforts
}

/// A level's wire id: `value`, or `id` when `value` is missing or empty.
fn level_token(level: &Value) -> Option<&str> {
    let text = |key: &str| level.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    text("value").or_else(|| text("id"))
}

#[cfg(test)]
#[path = "grok_models_tests.rs"]
mod tests;
