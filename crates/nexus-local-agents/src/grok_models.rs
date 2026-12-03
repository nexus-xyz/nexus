//! Model discovery from Grok's local cache.
//!
//! A visible model's reasoning levels are its `reasoning_efforts`: each `value`, or `id` when `value` is missing.
//! An explicit `supports_reasoning_effort: false`, or no list, leaves that model with no levels, so the picker stays
//! hidden for it. A missing field does not drop the model.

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

/// The reasoning levels one cache `info` lists, lowest first.
/// An explicit `supports_reasoning_effort: false`, or no list, means none.
/// Unknown ids are skipped. `ultra` is skipped: Grok does not offer it.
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
        .filter(|effort| *effort != Effort::Ultra)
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
mod tests {
    use std::path::Path;

    use super::*;
    use crate::LocalAgentT;

    const CACHE: &str = r#"{
        "grok_version": "1.0.97",
        "models": {
            "z-key": {"info": {"id": "zeta", "name": "Zeta", "hidden": false}},
            "another-key": {"info": {"id": "internal", "name": "Internal", "hidden": true}},
            "a-key": {"info": {"id": "alpha", "name": "", "hidden": false,
                                  "reasoning_efforts": [{"value": "high"}]}}
        }
    }"#;

    fn write_cache(profile: &Path, contents: &str) {
        std::fs::create_dir_all(profile).expect("create profile directory");
        std::fs::write(profile.join("models_cache.json"), contents).expect("write cache fixture");
    }

    fn fixture_env(var: &str, dir: &Path) -> HashMap<String, String> {
        HashMap::from([(var.into(), dir.to_str().expect("UTF-8 fixture path").into())])
    }

    #[tokio::test]
    async fn lists_visible_models_in_cache_file_order() {
        let home = tempfile::tempdir().expect("temporary directory");
        write_cache(&home.path().join(".grok"), CACHE);
        let env = fixture_env("HOME", home.path());
        let models = nexus_agents::Grok
            .models(Path::new("grok"), "", None, Some(&env))
            .await
            .expect("visible models");

        assert_eq!(
            models,
            [listed("zeta", "Zeta", &[]), listed("alpha", "alpha", &[Effort::High]),]
        );
    }

    fn listed(id: &str, name: &str, efforts: &[Effort]) -> Model {
        Model {
            id: id.into(),
            name: name.into(),
            efforts: efforts.to_vec(),
            resolved_id: None,
            fast: false,
        }
    }

    #[tokio::test]
    async fn reads_each_models_reasoning_levels_and_hides_a_model_with_none() {
        let profile = tempfile::tempdir().expect("temporary directory");
        write_cache(
            profile.path(),
            r#"{
            "models": {
                "wide": {"info": {
                    "id": "grok-4.7",
                    "name": "Grok 4.7",
                    "supports_reasoning_effort": true,
                    "reasoning_effort": "high",
                    "reasoning_efforts": [
                        {"id": "xhigh", "value": "xhigh", "label": "Extra high"},
                        {"id": "low", "value": "low"},
                        {"id": "high", "value": "high"},
                        {"id": "medium", "value": "medium"},
                        {"id": "again", "value": "high"},
                        {"id": "ultra", "value": "ultra"},
                        {"id": "weird", "value": "ultra-think"}
                    ]
                }},
                "narrow": {"info": {
                    "id": "grok-4.5",
                    "name": "Grok 4.5",
                    "reasoning_efforts": [
                        {"id": "high", "value": "high"},
                        {"id": "low", "value": "low"},
                        {"id": "medium", "value": "medium"}
                    ]
                }},
                "from-id": {"info": {
                    "id": "from-id",
                    "name": "From id",
                    "reasoning_efforts": [{"id": "medium"}, {"value": "", "id": "low"}]
                }},
                "plain": {"info": {"id": "plain", "name": "Plain"}},
                "off": {"info": {
                    "id": "off",
                    "name": "Off",
                    "supports_reasoning_effort": false,
                    "reasoning_efforts": [{"value": "high"}, {"value": "xhigh"}]
                }}
            }
        }"#,
        );
        let env = fixture_env("GROK_HOME", profile.path());
        let models = discover(Some(&env)).await.expect("visible models");
        let efforts = |id: &str| {
            models
                .iter()
                .find(|model| model.id == id)
                .map(|model| model.efforts.as_slice())
        };
        assert_eq!(
            models.iter().map(|model| model.id.as_str()).collect::<Vec<_>>(),
            ["grok-4.7", "grok-4.5", "from-id", "plain", "off"]
        );
        assert_eq!(
            efforts("grok-4.7"),
            Some([Effort::Low, Effort::Medium, Effort::High, Effort::Xhigh].as_slice())
        );
        assert_eq!(
            efforts("grok-4.5"),
            Some([Effort::Low, Effort::Medium, Effort::High].as_slice())
        );
        assert_eq!(efforts("from-id"), Some([Effort::Low, Effort::Medium].as_slice()));
        assert_eq!(efforts("plain"), Some([].as_slice()));
        assert_eq!(efforts("off"), Some([].as_slice()));
    }

    #[tokio::test]
    async fn returns_none_for_missing_unreadable_invalid_or_hidden_only_cache() {
        let profile = tempfile::tempdir().expect("temporary directory");
        let env = fixture_env("GROK_HOME", profile.path());
        assert_eq!(discover(Some(&env)).await, None);

        let path = profile.path().join("models_cache.json");
        std::fs::create_dir(&path).expect("create directory at cache path");
        assert_eq!(discover(Some(&env)).await, None);
        std::fs::remove_dir(&path).expect("remove directory at cache path");

        write_cache(profile.path(), "{");
        assert_eq!(discover(Some(&env)).await, None);

        write_cache(profile.path(), r#"{"models":{"h":{"info":{"id":"h","hidden":true}}}}"#);
        assert_eq!(discover(Some(&env)).await, None);
    }

    #[tokio::test]
    async fn uses_grok_home_before_home() {
        let home = tempfile::tempdir().expect("temporary directory");
        let profile = home.path().join("custom");
        write_cache(&profile, CACHE);
        write_cache(&home.path().join(".grok"), r#"{"models":{}}"#);
        let mut env = fixture_env("HOME", home.path());
        env.extend(fixture_env("GROK_HOME", &profile));
        assert!(discover(Some(&env)).await.is_some());
    }

    #[tokio::test]
    async fn skips_invalid_entries_and_keeps_models_without_a_hidden_flag() {
        let profile = tempfile::tempdir().expect("temporary directory");
        write_cache(
            profile.path(),
            r#"{
            "models": {
                "broken": {"info": {"id": 123}},
                "missing-id": {"info": {"name": "Missing"}},
                "empty-id": {"info": {"id": ""}},
                "good": {"info": {"id": "visible"}}
            }
        }"#,
        );
        let env = fixture_env("GROK_HOME", profile.path());
        let models = discover(Some(&env)).await.expect("visible models");
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "visible");
        assert_eq!(models[0].name, "visible");
    }

    #[tokio::test]
    async fn ignores_relative_grok_home() {
        let home = tempfile::tempdir().expect("temporary directory");
        write_cache(&home.path().join(".grok"), CACHE);
        let mut env = fixture_env("HOME", home.path());
        env.insert("GROK_HOME".into(), "relative/cache".into());
        assert!(discover(Some(&env)).await.is_some());
    }

    #[tokio::test]
    async fn uses_userprofile_when_no_home_is_set() {
        let home = tempfile::tempdir().expect("temporary directory");
        write_cache(&home.path().join(".grok"), CACHE);
        let mut env = fixture_env("USERPROFILE", home.path());
        env.insert("GROK_HOME".into(), String::new());
        assert!(discover(Some(&env)).await.is_some());
    }
}
