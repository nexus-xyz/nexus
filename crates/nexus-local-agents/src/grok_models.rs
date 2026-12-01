use std::collections::{BTreeMap, HashMap};

use nexus_agents::Agent;
use serde::Deserialize;

use crate::models::Model;

#[derive(Deserialize)]
struct Cache {
    models: BTreeMap<String, Entry>,
}

#[derive(Deserialize)]
struct Entry {
    info: Info,
}

#[derive(Deserialize)]
struct Info {
    id: String,
    name: Option<String>,
    hidden: bool,
}

/// Read Grok's own `models_cache.json` from its profile directory.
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
            value
        }
    })?;
    let bytes = tokio::fs::read(profile.join("models_cache.json")).await.ok()?;
    let cache: Cache = serde_json::from_slice(&bytes).ok()?;
    let mut models: Vec<_> = cache
        .models
        .into_values()
        .map(|entry| entry.info)
        .filter(|info| !info.hidden && !info.id.is_empty())
        .map(|info| Model {
            name: info
                .name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| info.id.clone()),
            id: info.id,
            efforts: Vec::new(),
            resolved_id: None,
            fast: false,
        })
        .collect();
    models.sort_by(|left, right| left.id.cmp(&right.id));
    (!models.is_empty()).then_some(models)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::LocalAgentT;

    const CACHE: &str = r#"{
        "grok_version": "1.0.97",
        "models": {
            "first-key": {"info": {"id": "zeta", "name": "Zeta", "hidden": false}},
            "another-key": {"info": {"id": "internal", "name": "Internal", "hidden": true}},
            "last-key": {"info": {"id": "alpha", "name": "", "hidden": false,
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
    async fn lists_visible_models_by_id_from_the_home_cache() {
        let home = tempfile::tempdir().expect("temporary directory");
        write_cache(&home.path().join(".grok"), CACHE);
        let env = fixture_env("HOME", home.path());
        let models = nexus_agents::Grok
            .models(Path::new("grok"), "", None, Some(&env))
            .await
            .expect("visible models");

        assert_eq!(
            models,
            [("alpha", "alpha"), ("zeta", "Zeta")].map(|(id, name)| Model {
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
    async fn uses_userprofile_when_no_home_is_set() {
        let home = tempfile::tempdir().expect("temporary directory");
        write_cache(&home.path().join(".grok"), CACHE);
        let mut env = fixture_env("USERPROFILE", home.path());
        env.insert("GROK_HOME".into(), String::new());
        assert!(discover(Some(&env)).await.is_some());
    }
}
