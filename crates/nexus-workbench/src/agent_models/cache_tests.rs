use std::collections::VecDeque;
use std::path::PathBuf;

use futures::future::BoxFuture;

use super::*;
use crate::agent_models::Model;

struct Lists(Mutex<VecDeque<Option<Vec<Model>>>>);

impl Machine for Lists {
    fn tool_path(&self) -> String {
        String::new()
    }

    fn home(&self) -> Result<PathBuf> {
        Err("No home directory.".into())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        AgentInfo {
            agent,
            path: None,
            version: Some("1.5.23".into()),
            models: None,
            problem: None,
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { false })
    }

    fn discover_models(&self, _: &AgentInfo, _: &str) -> BoxFuture<'static, Option<Vec<Model>>> {
        let models = self
            .0
            .lock()
            .expect("catalog answers")
            .pop_front()
            .expect("expected catalog probe");
        Box::pin(async move { models })
    }
}

fn list(id: &str) -> Vec<Model> {
    vec![Model {
        id: id.into(),
        name: id.into(),
        efforts: vec![],
        resolved_id: None,
        fast: false,
    }]
}

#[tokio::test]
async fn failed_discovery_does_not_cache_a_miss_or_extend_an_old_catalog() {
    let machine = Arc::new(Lists(Mutex::new(
        [None, Some(list("neon")), None, Some(list("carbon"))].into(),
    )));
    let cache = Cache::new(machine);
    let agent = SessionAgent::Antigravity;
    assert!(cache.get(agent).await.expect("first probe").info.models.is_none());
    assert_eq!(cache.get(agent).await.expect("retry").info.models, Some(list("neon")));
    let stale = Instant::now() - TTL;
    cache
        .entries
        .lock()
        .expect("entries")
        .get_mut(&agent)
        .expect("cached list")
        .at = stale;
    let failed = cache.get(agent).await.expect("old list after a failed refresh");
    assert_eq!(failed.at, stale);
    assert_eq!(failed.info.models, Some(list("neon")));
    assert_eq!(
        cache.get(agent).await.expect("retry after failure").info.models,
        Some(list("carbon"))
    );
}

#[tokio::test]
async fn unknown_model_refresh_reuses_the_catalog_a_concurrent_caller_refreshed() {
    let machine = Arc::new(Lists(Mutex::new([Some(list("neon")), Some(list("carbon"))].into())));
    let cache = Cache::new(machine);
    let agent = SessionAgent::Antigravity;
    let fresh = cache.get(agent).await.expect("cached list");
    assert!(cache.refresh_unknown(agent, &fresh).await.is_none());
    cache
        .entries
        .lock()
        .expect("entries")
        .get_mut(&agent)
        .expect("cached list")
        .at = Instant::now() - UNKNOWN_MODEL_TTL;
    let old = cache.get(agent).await.expect("list within the normal TTL");
    let (one, two) = tokio::join!(cache.refresh_unknown(agent, &old), cache.refresh_unknown(agent, &old));
    assert_eq!(one.expect("first refresh").info.models, Some(list("carbon")));
    assert_eq!(two.expect("shared refresh").info.models, Some(list("carbon")));
}
