use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::StreamExt;

use crate::Result;
use crate::api::{AgentInfo, Machine};
use crate::event::SessionAgent;
use crate::harness::harness;

const TTL: Duration = Duration::from_secs(5 * 60);
const UNKNOWN_MODEL_TTL: Duration = Duration::from_secs(30);
const TOOL_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(20);
const PICKER_DISCOVERY_TIMEOUT: Duration = Duration::from_secs(60);

/// The installed catalog shared by the API and linked sessions on this workbench.
pub(crate) struct Cache {
    machine: Arc<dyn Machine>,
    entries: Mutex<HashMap<SessionAgent, Entry>>,
    probes: HashMap<SessionAgent, Probe>,
}

#[derive(Default)]
struct Probe {
    last_failure: tokio::sync::Mutex<Option<Instant>>,
    cold_miss: tokio::sync::watch::Sender<Option<Entry>>,
}

#[derive(Clone)]
pub(super) struct Entry {
    at: Instant,
    pub(super) info: AgentInfo,
}

impl Entry {
    fn matches(&self, info: &AgentInfo) -> bool {
        self.info.path == info.path && self.info.version == info.version
    }

    fn with_current_info(self, mut info: AgentInfo) -> Self {
        info.models = self.info.models;
        Self { at: self.at, info }
    }
}

impl Cache {
    pub(crate) fn new(machine: Arc<dyn Machine>) -> Self {
        Self {
            machine,
            entries: Mutex::default(),
            probes: SessionAgent::ALL
                .into_iter()
                .map(|agent| (agent, Default::default()))
                .collect(),
        }
    }

    fn cached(&self, agent: SessionAgent) -> Option<Entry> {
        self.entries
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&agent)
            .cloned()
    }

    fn compatible(&self, info: &AgentInfo) -> Option<Entry> {
        self.cached(info.agent).filter(|entry| entry.matches(info))
    }

    fn fresh(&self, agent: SessionAgent, max_age: Duration) -> Option<Entry> {
        self.cached(agent).filter(|entry| entry.at.elapsed() < max_age)
    }

    /// Read one catalog, with concurrent callers sharing its refresh.
    pub(super) async fn get(self: &Arc<Self>, agent: SessionAgent) -> Result<Entry> {
        self.read_for_tool(agent, TTL).await
    }

    /// An unknown model may have appeared since discovery. A catalog outside the normal TTL was already refreshed.
    pub(super) async fn refresh_unknown(self: &Arc<Self>, agent: SessionAgent, entry: &Entry) -> Option<Entry> {
        let age = entry.at.elapsed();
        if !(UNKNOWN_MODEL_TTL..TTL).contains(&age) {
            return None;
        }
        self.read_for_tool(agent, UNKNOWN_MODEL_TTL).await.ok()
    }

    async fn read_for_tool(self: &Arc<Self>, agent: SessionAgent, max_age: Duration) -> Result<Entry> {
        // The tool can time out while the picker continues waiting for the same catalog.
        let cache = self.clone();
        let installed = Arc::new(OnceLock::new());
        let current = installed.clone();
        let read = nexus_task::spawn(async move { cache.read(agent, max_age, Some(&installed)).await });
        match tokio::time::timeout(TOOL_DISCOVERY_TIMEOUT, read).await {
            Ok(result) => result.map_err(|error| error.to_string())?,
            // Never wait past the deadline or assume the cached agent is still installed.
            Err(_) => current
                .get()
                .and_then(|info| self.compatible(info))
                .ok_or_else(|| "Model discovery timed out.".into()),
        }
    }

    async fn read(
        &self,
        agent: SessionAgent,
        max_age: Duration,
        installed: Option<&OnceLock<AgentInfo>>,
    ) -> Result<Entry> {
        if !harness(agent).reads_model_catalog() {
            return Err("Model discovery is unavailable for this agent.".into());
        }
        // Only reads already in progress share a cold miss. The next read can retry immediately after sign-in.
        let probe = &self.probes[&agent];
        let misses = probe.cold_miss.subscribe();
        let machine = self.machine.clone();
        let (mut info, path) = nexus_task::spawn_blocking(move || (machine.agent(agent), machine.tool_path()))
            .await
            .map_err(|error| error.to_string())?;
        if agent.coding().is_none() {
            return Ok(Entry {
                at: Instant::now(),
                info,
            });
        }
        if let Some(installed) = installed {
            installed.get_or_init(|| info.clone());
        }
        if let Some(entry) = self.compatible(&info).filter(|entry| entry.at.elapsed() < max_age) {
            return Ok(entry.with_current_info(info));
        }
        let mut last_failure = probe.last_failure.lock().await;
        let previous = self.compatible(&info);
        if let Some(entry) = previous.as_ref()
            && (entry.at.elapsed() < max_age || last_failure.is_some_and(|at| at.elapsed() < UNKNOWN_MODEL_TTL))
        {
            return Ok(entry.clone().with_current_info(info));
        }

        {
            let miss = misses.borrow();
            if miss.has_changed()
                && let Some(entry) = miss.as_ref().filter(|entry| entry.matches(&info))
            {
                info.problem = entry.info.problem.clone().or(info.problem);
                return Ok(Entry { at: entry.at, info });
            }
        }

        let result = self.machine.discover_models(&info, &path).await;
        // Share discovery errors, not problems from this caller's installation check.
        let check_problem = info.problem.take();
        match result {
            Ok(models) => info.models = models.filter(|models| !models.is_empty()),
            Err(error) => info.problem = Some(error),
        }
        let finished = Instant::now();
        if info.models.is_none() && previous.is_none() {
            probe.cold_miss.send_replace(Some(Entry {
                at: finished,
                info: info.clone(),
            }));
        }
        info.problem = info.problem.or(check_problem);
        if info.models.is_none() {
            *last_failure = previous.as_ref().map(|_| finished);
            return Ok(match previous {
                Some(entry) => entry.with_current_info(info),
                None => Entry { at: finished, info },
            });
        }
        *last_failure = None;
        let entry = Entry { at: finished, info };
        self.entries
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(agent, entry.clone());
        Ok(entry)
    }

    /// Report the whole list as each agent finishes so a slow agent does not hold back other choices.
    pub(crate) async fn each(&self, mut landed: impl FnMut(Vec<AgentInfo>) + Send) -> Result<Vec<AgentInfo>> {
        let mut agents: Vec<_> = SessionAgent::ALL
            .into_iter()
            .map(|agent| {
                self.cached(agent)
                    .map_or_else(|| unavailable(agent), |entry| entry.info)
            })
            .collect();
        let publish_partial = SessionAgent::ALL
            .into_iter()
            .any(|agent| agent.coding().is_some() && self.fresh(agent, TTL).is_none());
        let mut pending = futures::stream::FuturesUnordered::new();
        for (at, agent) in SessionAgent::ALL.into_iter().enumerate() {
            pending.push(async move {
                // Agents have their own discovery timeouts. This backstop keeps a hung probe from blocking the form.
                let read = tokio::time::timeout(PICKER_DISCOVERY_TIMEOUT, self.read(agent, TTL, None)).await;
                (at, read.ok().transpose())
            });
        }
        while let Some((at, entry)) = pending.next().await {
            if let Some(entry) = entry? {
                agents[at] = entry.info;
            }
            if publish_partial {
                landed(agents.clone());
            }
        }
        if !publish_partial {
            landed(agents.clone());
        }
        Ok(agents)
    }
}

fn unavailable(agent: SessionAgent) -> AgentInfo {
    AgentInfo {
        agent,
        path: None,
        version: None,
        models: None,
        problem: None,
    }
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
