//! The Gateway models an OpenCode session on Gateway may run. OpenCode lists a custom provider's models only from its
//! config, never from the provider's `/v1/models`, so its launch config names each one
//! (`nexus_local_agents::agents::opencode`). The list goes to the launch as its model catalog: a JSON file
//! `{"models": ["zai/glm-5.3", ...]}` that [`write`] names by its content, so simultaneous launches share it.

use std::path::{Path, PathBuf};

use nexus_client::Client;
use serde_json::{Value, json};

/// The organization's chat models from Gateway, written for the launch. None when Gateway does not answer or lists
/// none: the launch then registers only the session's own model, as before.
pub async fn gateway_catalog(client: &Client, dir: &Path) -> Option<PathBuf> {
    let models = client.get("/v1/models?status=all").await.ok()?;
    write(&chat_models(&models), dir)
}

/// The supported chat models the organization allows, by catalog id, in Gateway's order.
pub fn chat_models(models: &Value) -> Vec<String> {
    models
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|model| model.get("status").and_then(Value::as_str) == Some("supported"))
        .filter(|model| model.get("allowed").and_then(Value::as_bool) != Some(false))
        .filter(|model| {
            model
                .get("surfaces")
                .and_then(Value::as_array)
                .is_some_and(|surfaces| surfaces.iter().any(|surface| surface.as_str() == Some("chat")))
        })
        .filter_map(|model| model.get("id").and_then(Value::as_str))
        .filter(|id| !id.is_empty() && *id != "nexus/auto")
        .map(String::from)
        .collect()
}

fn write(ids: &[String], dir: &Path) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    if ids.is_empty() {
        return None;
    }
    let text = json!({ "models": ids }).to_string();
    let digest = Sha256::digest(text.as_bytes());
    let hash: String = digest.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    let path = dir.join(format!("opencode-models-{hash}.json"));
    if !path.is_file() {
        std::fs::create_dir_all(dir).ok()?;
        let staged = dir.join(format!("opencode-models-{hash}.{}.tmp", std::process::id()));
        std::fs::write(&staged, text).ok()?;
        std::fs::rename(&staged, &path).ok()?;
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_allowed_supported_chat_models() {
        let ids = chat_models(&json!({"data": [
            {"id": "nexus/auto", "status": "supported", "surfaces": ["chat"]},
            {"id": "zai/glm-5.3", "status": "supported", "surfaces": ["chat", "agents"]},
            {"id": "anthropic/claude-opus-4.6", "status": "supported", "allowed": false, "surfaces": ["chat"]},
            {"id": "openai/embed", "status": "supported", "surfaces": ["embeddings"]},
            {"id": "google/soon", "status": "coming_soon", "surfaces": ["chat"]},
            {"id": "deepseek/deepseek-v4.1-flash", "status": "supported", "allowed": true, "surfaces": ["chat"]},
        ]}));
        assert_eq!(ids, ["zai/glm-5.3", "deepseek/deepseek-v4.1-flash"]);
    }

    #[test]
    fn the_file_is_named_by_its_content_and_an_empty_list_writes_none() {
        let dir = std::env::temp_dir().join(format!("nexus-opencode-catalog-{}", uuid::Uuid::new_v4()));
        let ids = vec!["zai/glm-5.3".to_string()];
        let first = write(&ids, &dir).expect("written");
        assert_eq!(write(&ids, &dir), Some(first.clone()));
        let text = std::fs::read_to_string(&first).expect("read");
        assert_eq!(
            serde_json::from_str::<Value>(&text).expect("json"),
            json!({"models": ["zai/glm-5.3"]})
        );
        assert_eq!(write(&[], &dir), None);
        std::fs::remove_dir_all(dir).expect("cleanup");
    }
}
