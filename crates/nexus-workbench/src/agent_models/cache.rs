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
/// How long [`Cache::installed`] waits for one agent.
const LOOK_TIMEOUT: Duration = Duration::from_secs(1);

/// The installed catalog shared by the API and linked sessions on this workbench.
pub(crate) struct Cache {
    machine: Arc<dyn Machine>,
    entries: Mutex<HashMap<SessionAgent, Entry>>,
    probes: HashMap<SessionAgent, tokio::sync::Mutex<Option<Instant>>>,
    /// When [`Cache::warm`] last began.
    warmed: Mutex<Option<Instant>>,
}

#[derive(Clone)]
pub(super) struct Entry {
    at: Instant,
    pub(super) info: AgentInfo,
}

impl Entry {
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
            warmed: Mutex::default(),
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
        self.cached(info.agent)
            .filter(|entry| entry.info.path == info.path && entry.info.version == info.version)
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
        let mut last_failure = self.probes[&agent].lock().await;
        let previous = self.compatible(&info);
        if let Some(entry) = previous.as_ref()
            && (entry.at.elapsed() < max_age || last_failure.is_some_and(|at| at.elapsed() < UNKNOWN_MODEL_TTL))
        {
            return Ok(entry.clone().with_current_info(info));
        }

        match self.machine.discover_models(&info, &path).await {
            Ok(models) => info.models = models.filter(|models| !models.is_empty()),
            Err(error) => info.problem = Some(error),
        }
        let finished = Instant::now();
        if info.models.is_none() {
            // Keep retrying cold discovery so a new sign-in can populate the picker immediately.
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

    /// Each agent of this machine and whether it is installed now. It reads no version and no models, and no agent
    /// holds up another. Only a program that is there can be slow to look at, so one that is slow counts as installed.
    pub(crate) async fn installed(&self) -> Vec<(SessionAgent, bool)> {
        let listed = SessionAgent::ALL
            .into_iter()
            .filter(|agent| self.machine.offers(*agent));
        let looks = listed.map(|agent| {
            let machine = self.machine.clone();
            let look = nexus_task::spawn_blocking(move || machine.has_agent(agent));
            async move {
                match tokio::time::timeout(LOOK_TIMEOUT, look).await {
                    Ok(found) => (agent, found.unwrap_or(false)),
                    Err(_) => (agent, true),
                }
            }
        });
        futures::future::join_all(looks).await
    }

    /// [`Cache::get`]'s answer. None: there is none, or it did not come in time.
    pub(crate) async fn info(self: &Arc<Self>, agent: SessionAgent) -> Option<AgentInfo> {
        Some(self.get(agent).await.ok()?.info)
    }

    /// Reads every agent's models behind the caller, at most once per [`TTL`], so that a later pick finds them.
    pub(crate) fn warm(self: &Arc<Self>) {
        {
            let mut warmed = self.warmed.lock().unwrap_or_else(|p| p.into_inner());
            if warmed.is_some_and(|at| at.elapsed() < TTL) {
                return;
            }
            *warmed = Some(Instant::now());
        }
        let cache = self.clone();
        drop(nexus_task::spawn(async move { cache.each(|_| {}).await }));
    }

    /// `agent` as it is installed now, with the models already read from it. It never waits for a read of them.
    pub(crate) async fn known(&self, agent: SessionAgent) -> Result<AgentInfo> {
        let machine = self.machine.clone();
        let mut info = nexus_task::spawn_blocking(move || machine.agent(agent))
            .await
            .map_err(|error| error.to_string())?;
        info.models = self.compatible(&info).and_then(|entry| entry.info.models);
        Ok(info)
    }

    /// Report the whole list as each agent finishes so a slow agent does not hold back other choices.
    pub(crate) async fn each(&self, mut landed: impl FnMut(Vec<AgentInfo>) + Send) -> Result<Vec<AgentInfo>> {
        let listed: Vec<_> = SessionAgent::ALL
            .into_iter()
            .filter(|agent| self.machine.offers(*agent))
            .collect();
        let mut agents: Vec<_> = listed
            .iter()
            .map(|&agent| {
                self.cached(agent)
                    .map_or_else(|| unavailable(agent), |entry| entry.info)
            })
            .collect();
        let publish_partial = listed.iter().any(|&agent| {
            agent.coding().is_some() && harness(agent).reads_model_catalog() && self.fresh(agent, TTL).is_none()
        });
        let mut pending = futures::stream::FuturesUnordered::new();
        for (at, agent) in listed.into_iter().enumerate() {
            pending.push(async move {
                if !harness(agent).reads_model_catalog() {
                    return (at, Ok(None));
                }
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
