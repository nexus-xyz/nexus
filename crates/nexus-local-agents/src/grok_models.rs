//! Model discovery from Grok's local cache.

use std::collections::HashMap;
use std::path::Path;

use nexus_agents::Agent;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::models::Model;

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
    let profile = crate::profile_dir(Agent::Grok, &|key| {
        let value = get(key).filter(|value| !value.is_empty());
        if key == "HOME" {
            value.or_else(|| get("USERPROFILE"))
        } else {
            value.filter(|dir| Path::new(dir).is_absolute())
        }
    })?;
    let bytes = tokio::fs::read(profile.join("models_cache.json")).await.ok()?;
    let cache: Cache = serde_json::from_slice(&bytes).ok()?;
    let models: Vec<_> = cache
        .models
        .into_values()
        .filter_map(|value| serde_json::from_value::<Entry>(value).ok())
        .map(|entry| entry.info)
        .filter(|info| !info.hidden && !info.id.is_empty())
        .map(|info| Model {
            name: info
                .name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| info.id.clone()),
            id: info.id,
            // The Grok harness disables effort selection.
            efforts: Vec::new(),
            resolved_id: None,
            fast: false,
        })
        .collect();
    (!models.is_empty()).then_some(models)
}

#[cfg(test)]
mod tests {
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
            [("zeta", "Zeta"), ("alpha", "alpha")].map(|(id, name)| Model {
                id: id.into(),
                name: name.into(),
                efforts: Vec::new(),
                resolved_id: None,
                fast: false,
            })
        );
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
