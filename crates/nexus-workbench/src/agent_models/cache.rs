use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::StreamExt;

use crate::Result;
use crate::api::{AgentInfo, Machine};
use crate::event::SessionAgent;

const TTL: Duration = Duration::from_secs(5 * 60);
const UNKNOWN_MODEL_TTL: Duration = Duration::from_secs(30);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(20);

/// The installed catalog shared by the API and linked sessions on this workbench.
pub(crate) struct Cache {
    machine: Arc<dyn Machine>,
    entries: Mutex<HashMap<SessionAgent, Entry>>,
    probes: HashMap<SessionAgent, tokio::sync::Mutex<Option<Probe>>>,
}

#[derive(Clone)]
pub(super) struct Entry {
    at: Instant,
    pub(super) info: AgentInfo,
}

// Callers already waiting for a refresh share its result even when it fails.
struct Probe {
    finished: Instant,
    entry: Entry,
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

    fn fresh(&self, agent: SessionAgent, max_age: Duration) -> Option<Entry> {
        self.cached(agent).filter(|entry| entry.at.elapsed() < max_age)
    }

    /// Read one catalog, with concurrent callers sharing its refresh.
    pub(super) async fn get(&self, agent: SessionAgent) -> Result<Entry> {
        self.read(agent, TTL).await
    }

    /// An unknown model may have appeared since discovery. A catalog outside the normal TTL was already refreshed.
    pub(super) async fn refresh_unknown(&self, agent: SessionAgent, entry: &Entry) -> Option<Entry> {
        let age = entry.at.elapsed();
        if !(UNKNOWN_MODEL_TTL..TTL).contains(&age) {
            return None;
        }
        self.read(agent, UNKNOWN_MODEL_TTL).await.ok()
    }

    async fn read(&self, agent: SessionAgent, max_age: Duration) -> Result<Entry> {
        if agent.coding().is_none() {
            let machine = self.machine.clone();
            let info = tokio::task::spawn_blocking(move || machine.agent(agent))
                .await
                .map_err(|error| error.to_string())?;
            return Ok(Entry {
                at: Instant::now(),
                info,
            });
        }
        if let Some(entry) = self.fresh(agent, max_age) {
            return Ok(entry);
        }
        let requested = Instant::now();
        let mut probe = self.probes[&agent].lock().await;
        if let Some(entry) = self.fresh(agent, max_age) {
            return Ok(entry);
        }
        if let Some(previous) = probe.as_ref().filter(|previous| previous.finished >= requested) {
            return Ok(previous.entry.clone());
        }

        let machine = self.machine.clone();
        let (mut info, path) = tokio::task::spawn_blocking(move || (machine.agent(agent), machine.tool_path()))
            .await
            .map_err(|error| error.to_string())?;
        info.models = tokio::time::timeout(DISCOVERY_TIMEOUT, self.machine.discover_models(&info, &path))
            .await
            .ok()
            .flatten()
            .filter(|models| !models.is_empty());
        let finished = Instant::now();
        let entry = Entry { at: finished, info };
        let entry = if entry.info.models.is_some() {
            self.entries
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(agent, entry.clone());
            entry
        } else {
            self.cached(agent).unwrap_or(entry)
        };
        *probe = Some(Probe {
            finished,
            entry: entry.clone(),
        });
        Ok(entry)
    }

    /// Report the whole list as each agent finishes so a slow agent does not hold back other choices.
    pub(crate) async fn each(&self, mut landed: impl FnMut(Vec<AgentInfo>) + Send) -> Result<Vec<AgentInfo>> {
        let mut agents: Vec<_> = SessionAgent::ALL
            .into_iter()
            .map(|agent| {
                self.cached(agent).map_or_else(
                    || AgentInfo {
                        agent,
                        path: None,
                        version: None,
                        models: None,
                        problem: None,
                    },
                    |entry| entry.info,
                )
            })
            .collect();
        let mut pending = futures::stream::FuturesUnordered::new();
        for (at, agent) in SessionAgent::ALL.into_iter().enumerate() {
            if let Some(entry) = self.fresh(agent, TTL) {
                agents[at] = entry.info;
            } else {
                pending.push(async move { (at, self.get(agent).await) });
            }
        }
        while let Some((at, entry)) = pending.next().await {
            agents[at] = entry?.info;
            landed(agents.clone());
        }
        Ok(agents)
    }
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
