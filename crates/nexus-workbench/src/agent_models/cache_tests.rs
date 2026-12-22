use std::collections::VecDeque;
use std::path::PathBuf;

use futures::future::BoxFuture;

use super::*;
use crate::agent_models::Model;

struct Lists {
    answers: Mutex<VecDeque<Result<Option<Vec<Model>>>>>,
    installation: Mutex<AgentInfo>,
    delay: Duration,
}

fn probe_answers<const N: usize>(answers: [Option<Vec<Model>>; N]) -> Lists {
    Lists {
        answers: Mutex::new(answers.map(Ok).into()),
        installation: Mutex::new(AgentInfo {
            agent: SessionAgent::Antigravity,
            path: Some("/bin/agy".into()),
            version: Some("1.5.23".into()),
            models: None,
            problem: None,
        }),
        delay: Duration::ZERO,
    }
}

impl Machine for Lists {
    fn tool_path(&self) -> String {
        String::new()
    }

    fn home(&self) -> Result<PathBuf> {
        Err("No home directory.".into())
    }

    fn agent(&self, agent: SessionAgent) -> AgentInfo {
        if agent == SessionAgent::Antigravity {
            self.installation.lock().expect("installation").clone()
        } else {
            unavailable(agent)
        }
    }

    fn subscriptions_allowed(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { false })
    }

    fn discover_models(&self, info: &AgentInfo, _: &str) -> BoxFuture<'static, Result<Option<Vec<Model>>>> {
        if info.agent != SessionAgent::Antigravity {
            return Box::pin(async { Ok(None) });
        }
        let models = self
            .answers
            .lock()
            .expect("catalog answers")
            .pop_front()
            .expect("expected catalog probe");
        let delay = self.delay;
        Box::pin(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            models
        })
    }
}

fn list(id: &str) -> Vec<Model> {
    vec![Model {
        id: id.into(),
        name: id.into(),
        efforts: vec![],
        synthetic_default: false,
        resolved_id: None,
        fast: false,
    }]
}

#[tokio::test]
async fn custom_acp_model_discovery_is_refused() {
    let cache = Arc::new(Cache::new(Arc::new(probe_answers([]))));
    assert!(
        cache
            .get(SessionAgent::Acp)
            .await
            .is_err_and(|error| error.contains("Model discovery"))
    );
    assert_eq!(
        cache
            .get(SessionAgent::Nexus)
            .await
            .expect("Nexus machine information")
            .info
            .agent,
        SessionAgent::Nexus
    );
}

#[tokio::test]
async fn a_cold_miss_retries_discovery_immediately() {
    let machine = Arc::new(probe_answers([None, Some(list("neon"))]));
    let cache = Arc::new(Cache::new(machine));
    let agent = SessionAgent::Antigravity;
    assert!(cache.get(agent).await.expect("first probe").info.models.is_none());
    assert_eq!(
        cache.get(agent).await.expect("next probe").info.models,
        Some(list("neon"))
    );
}

// Stop after the installation check, with the read in discovery or waiting for the probe lock.
async fn pending_read<'a>(cache: &'a Cache, installed: &'a OnceLock<AgentInfo>) -> BoxFuture<'a, Result<Entry>> {
    let mut read = Box::pin(cache.read(SessionAgent::Antigravity, TTL, Some(installed)));
    std::future::poll_fn(|cx| {
        assert!(read.as_mut().poll(cx).is_pending());
        match installed.get() {
            Some(_) => std::task::Poll::Ready(()),
            None => std::task::Poll::Pending,
        }
    })
    .await;
    read
}

#[tokio::test(start_paused = true)]
async fn concurrent_cold_reads_share_only_the_pending_probe() {
    for answer in [Ok(None), Ok(Some(vec![])), Err("sandbox denied".to_string())] {
        let mut machine = probe_answers([Some(list("neon"))]);
        machine.delay = Duration::from_secs(1);
        let problem = answer.as_ref().err().cloned();
        machine.answers.lock().expect("answers").push_front(answer);
        let machine = Arc::new(machine);
        let cache = Arc::new(Cache::new(machine.clone()));
        let (one, two) = (OnceLock::new(), OnceLock::new());
        let first = pending_read(&cache, &one).await;
        let check_error = Some("version check failed".to_string());
        machine.installation.lock().expect("installation").problem = check_error.clone();
        let waiting = pending_read(&cache, &two).await;
        let first = first.await.expect("first probe").info;
        assert_eq!(first.models, None);
        assert_eq!(first.problem, problem);
        let shared = waiting.await.expect("shared probe").info;
        assert_eq!(shared.models, None);
        assert_eq!(shared.problem, problem.or(check_error));
        machine.installation.lock().expect("installation").problem = None;
        let retry = cache.get(SessionAgent::Antigravity).await.expect("retry after sign-in");
        assert_eq!(retry.info.models, Some(list("neon")));
    }
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_probe_leaves_the_waiter_free_to_discover() {
    let mut machine = probe_answers([None, Some(list("neon"))]);
    machine.delay = Duration::from_secs(1);
    let cache = Cache::new(Arc::new(machine));
    let (one, two) = (OnceLock::new(), OnceLock::new());
    let first = pending_read(&cache, &one).await;
    let waiting = pending_read(&cache, &two).await;
    drop(first);
    assert_eq!(waiting.await.expect("new probe").info.models, Some(list("neon")));
}

#[tokio::test(start_paused = true)]
async fn a_waiter_probes_a_different_installation_after_a_cold_miss() {
    for change_path in [true, false] {
        let mut machine = probe_answers([None, Some(list("neon"))]);
        machine.delay = Duration::from_secs(1);
        let machine = Arc::new(machine);
        let cache = Cache::new(machine.clone());
        let (one, two) = (OnceLock::new(), OnceLock::new());
        let first = pending_read(&cache, &one).await;
        {
            let mut info = machine.installation.lock().expect("installation");
            if change_path {
                info.path = Some("/new/agy".into());
            } else {
                info.version = Some("1.5.24".into());
            }
        }
        let waiting = pending_read(&cache, &two).await;
        assert!(first.await.expect("first probe").info.models.is_none());
        assert_eq!(waiting.await.expect("new installation").info.models, Some(list("neon")));
    }
}

#[tokio::test]
async fn failed_discovery_backs_off_without_extending_an_old_catalog() {
    let machine = Arc::new(probe_answers([Some(list("neon")), None, Some(list("carbon"))]));
    let cache = Arc::new(Cache::new(machine.clone()));
    let agent = SessionAgent::Antigravity;
    assert_eq!(
        cache.get(agent).await.expect("first probe").info.models,
        Some(list("neon"))
    );
    let stale = Instant::now() - UNKNOWN_MODEL_TTL;
    cache
        .entries
        .lock()
        .expect("entries")
        .get_mut(&agent)
        .expect("cached list")
        .at = stale;
    let old = cache.get(agent).await.expect("cached list");
    let failed = cache
        .refresh_unknown(agent, &old)
        .await
        .expect("old list after a failed refresh");
    assert_eq!(failed.at, stale);
    assert_eq!(failed.info.models, Some(list("neon")));
    assert_eq!(
        cache
            .refresh_unknown(agent, &old)
            .await
            .expect("back-off after refresh failure")
            .at,
        stale
    );
    assert_eq!(machine.answers.lock().expect("catalog answers").len(), 1);
    expire_probe(&cache, agent).await;
    assert_eq!(
        cache
            .refresh_unknown(agent, &old)
            .await
            .expect("retry after failure")
            .info
            .models,
        Some(list("carbon"))
    );
}

async fn expire_probe(cache: &Cache, agent: SessionAgent) {
    let mut last_failure = cache.probes[&agent].last_failure.lock().await;
    *last_failure.as_mut().expect("failed probe") -= UNKNOWN_MODEL_TTL;
}

#[tokio::test]
async fn unknown_model_refresh_reuses_the_catalog_a_concurrent_caller_refreshed() {
    let machine = Arc::new(probe_answers([Some(list("neon")), Some(list("carbon"))]));
    let cache = Arc::new(Cache::new(machine));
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

#[tokio::test(start_paused = true)]
async fn a_tool_timeout_only_reuses_a_catalog_from_the_same_path() {
    let agent = SessionAgent::Antigravity;
    let delay = TOOL_DISCOVERY_TIMEOUT + Duration::from_secs(1);
    for (path, expected) in [("/bin/agy", Some(list("neon"))), ("/old/agy", None)] {
        let mut machine = probe_answers([Some(list("carbon"))]);
        machine.delay = delay;
        let mut info = machine.agent(agent);
        info.path = Some(path.into());
        info.models = Some(list("neon"));
        let cache = Arc::new(Cache::new(Arc::new(machine)));
        cache.entries.lock().expect("entries").insert(
            agent,
            Entry {
                at: Instant::now() - TTL,
                info,
            },
        );

        let start = tokio::time::Instant::now();
        let tool = cache.get(agent).await;
        assert!((TOOL_DISCOVERY_TIMEOUT..delay).contains(&start.elapsed()));
        assert_eq!(tool.ok().and_then(|entry| entry.info.models), expected);
    }
}

#[tokio::test(start_paused = true)]
async fn the_picker_can_finish_a_discovery_past_the_tool_deadline() {
    let mut machine = probe_answers([Some(list("neon"))]);
    machine.delay = TOOL_DISCOVERY_TIMEOUT + Duration::from_secs(1);
    let cache = Arc::new(Cache::new(Arc::new(machine)));
    let agent = SessionAgent::Antigravity;
    let (tool, picker) = tokio::join!(cache.get(agent), cache.each(|_| {}));
    assert!(tool.is_err());
    let picker = picker.expect("picker catalog");
    let info = picker
        .iter()
        .find(|info| info.agent == agent)
        .expect("Antigravity catalog");
    assert_eq!(info.models, Some(list("neon")));
}
