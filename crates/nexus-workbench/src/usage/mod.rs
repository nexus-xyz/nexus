//! Read subscription usage for local agent logins.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use futures::stream::{FuturesUnordered, Stream};

use crate::accounts;
use crate::event::SessionAgent;
use crate::harness::{PlanDepth, PlanFuture, PlanProbe, harness};
use crate::plans::PlanUsage;

#[cfg(test)]
mod tests;

/// A batch of plan reads, with each agent's own login before its extra accounts.
pub struct PlanReads {
    logins: Vec<(SessionAgent, Option<String>)>,
    probes: Vec<PlanFuture>,
}

impl PlanReads {
    /// The logins that will be read, in display order. None names the agent's own login.
    pub fn logins(&self) -> &[(SessionAgent, Option<String>)] {
        &self.logins
    }

    /// Run the probes concurrently. Each result carries its index in the login list.
    pub fn into_stream(self) -> impl Stream<Item = (usize, PlanUsage)> {
        self.probes
            .into_iter()
            .enumerate()
            .map(|(index, probe)| async move { (index, probe.await) })
            .collect::<FuturesUnordered<_>>()
    }
}

/// Prepare usage reads in agent order. Skip agents with no executable or no plan reader.
/// Build the environment once per installed agent before listing its extra accounts.
pub fn prepare(
    agents: impl IntoIterator<Item = SessionAgent>,
    find_program: impl FnMut(SessionAgent) -> Option<PathBuf>,
    build_env: impl FnMut(SessionAgent) -> HashMap<String, String>,
    root: Option<&Path>,
    allow_live_probe: bool,
) -> PlanReads {
    prepare_with(
        agents,
        find_program,
        build_env,
        root,
        allow_live_probe,
        |agent, probe, depth| harness(agent).read_plan(probe, depth),
    )
}

fn prepare_with(
    agents: impl IntoIterator<Item = SessionAgent>,
    mut find_program: impl FnMut(SessionAgent) -> Option<PathBuf>,
    mut build_env: impl FnMut(SessionAgent) -> HashMap<String, String>,
    root: Option<&Path>,
    allow_live_probe: bool,
    mut read_plan: impl FnMut(SessionAgent, PlanProbe, PlanDepth) -> Option<PlanFuture>,
) -> PlanReads {
    let mut logins = vec![];
    let mut probes = vec![];
    for agent in agents {
        let Some(program) = find_program(agent) else { continue };
        let env = build_env(agent);
        let depth = if harness(agent).reads_plan_on_demand() && !allow_live_probe {
            PlanDepth::CachedOnly
        } else {
            PlanDepth::Limits
        };
        let ids = root.map(|root| accounts::list(root, agent)).unwrap_or_default();
        for account in std::iter::once(None).chain(ids.into_iter().map(Some)) {
            let dir = root
                .zip(account.as_deref())
                .and_then(|(root, id)| accounts::dir(root, agent, id).ok());
            let probe = PlanProbe {
                program: program.clone(),
                env: env.clone(),
                account: account.clone(),
                dir,
                cwd: None,
            };
            if let Some(read) = read_plan(agent, probe, depth) {
                logins.push((agent, account));
                probes.push(read);
            }
        }
    }
    PlanReads { logins, probes }
}
