//! Incognito sessions (`StartIntent::incognito`): nothing of them is kept after they close.
//!
//! An incognito session does not sync, reads and writes no shared memory, exports no usage and gets no title from a
//! model. Its agent keeps no history of its own ([`nexus_local_agents::incognito`]), so it cannot go on once its agent
//! ends. Deleting it overwrites its rows ([`crate::store::Store::delete_incognito`]), and the next start deletes one
//! that a crash left. Its rows are in the session store while it is open: the engine has one store for all sessions.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use crate::event::SessionAgent;
use crate::{Launch, Result, Workbench};

/// The incognito sessions of this process.
static SESSIONS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

/// A message to an incognito session whose agent ended.
pub(crate) const ENDED: &str =
    "This incognito session ended, and its agent kept nothing to go on from. Start a new incognito session.";
/// A fork, side chat or handoff of an incognito session.
pub(crate) const NO_COPY: &str = "An incognito session can't be copied to another session.";
/// The title every incognito session has: a model never names it.
pub(crate) const TITLE: &str = "Incognito session";

fn sessions() -> std::sync::MutexGuard<'static, HashSet<String>> {
    SESSIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether session `id` is incognito.
pub(crate) fn is(id: &str) -> bool {
    sessions().contains(id)
}

pub(crate) fn forget(id: &str) {
    sessions().remove(id);
    remove_scratch(id);
}

/// The folder for what session `id`'s agent writes whatever it is told. It goes with the session.
pub(crate) fn scratch(id: &str) -> PathBuf {
    std::env::temp_dir().join("nexus-incognito").join(id)
}

fn remove_scratch(id: &str) {
    let folder = scratch(id);
    if let Err(error) = std::fs::remove_dir_all(&folder)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("nexus-workbench: {id}: could not delete its incognito folder: {error}");
    }
}

/// Whether `agent` can run incognito: on its own login when `own_login`. The refusal says why.
pub(crate) fn admits(agent: SessionAgent, own_login: bool) -> Result<()> {
    let mut args = Vec::new();
    let mut env = HashMap::new();
    let scratch = scratch("check");
    let takes = agent.coding().is_some_and(|coding| {
        nexus_local_agents::incognito::incognito(
            coding,
            nexus_local_agents::incognito::IncognitoRun {
                args: &mut args,
                env: &mut env,
                scratch: &scratch,
                own_login,
            },
        )
    });
    if takes { Ok(()) } else { Err(refusal(agent)) }
}

fn refusal(agent: SessionAgent) -> String {
    match agent.coding() {
        Some(nexus_agents::Agent::Opencode) => {
            "OpenCode keeps its sessions with your own sign-in. Use a local model for an incognito session.".into()
        }
        _ => format!(
            "{} can't run incognito. Use Claude Code, Codex or OpenCode.",
            crate::driver::label(agent)
        ),
    }
}

/// Changes the launch of incognito session `id` so that it keeps nothing: no usage report, no shared memory, and the
/// agent's own no-history flags.
pub(crate) fn launch(id: &str, agent: SessionAgent, own_login: bool, launch: &mut Launch) -> Result<()> {
    launch.subscription_usage = None;
    let env = &mut launch.spawn.env;
    env.insert(
        nexus_agent_memory::tools::SHARING_ENV.into(),
        nexus_agent_memory::Sharing::Off.as_str().into(),
    );
    let scratch = scratch(id);
    std::fs::create_dir_all(&scratch).map_err(|error| format!("Could not start the incognito session: {error}"))?;
    let coding = agent.coding().ok_or_else(|| refusal(agent))?;
    let run = nexus_local_agents::incognito::IncognitoRun {
        args: &mut launch.spawn.args,
        env,
        scratch: &scratch,
        own_login,
    };
    if nexus_local_agents::incognito::incognito(coding, run) {
        Ok(())
    } else {
        Err(refusal(agent))
    }
}

/// A new session marked incognito before it exists. Dropped before [`Begun::keep`], it deletes whatever the failed
/// start left of the session.
pub(crate) struct Begun {
    workbench: Option<Workbench>,
    id: String,
}

impl Begun {
    pub(crate) fn new(workbench: &Workbench, id: &str) -> Result<Begun> {
        workbench.begin_incognito(id)?;
        Ok(Begun {
            workbench: Some(workbench.clone()),
            id: id.to_owned(),
        })
    }

    /// The session started: it stays incognito until it closes.
    pub(crate) fn keep(mut self) {
        self.workbench = None;
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        if let Some(workbench) = self.workbench.take() {
            workbench.end_incognito(&self.id);
        }
    }
}

impl Workbench {
    /// Marks new session `id` incognito, before it is bound to sync or shown.
    pub(crate) fn begin_incognito(&self, id: &str) -> Result<()> {
        self.store().mark_incognito(id)?;
        sessions().insert(id.to_owned());
        Ok(())
    }

    /// Deletes incognito session `id` and all it left.
    pub(crate) fn end_incognito(&self, id: &str) {
        if let Err(error) = self.store().delete_incognito(id) {
            eprintln!("nexus-workbench: {id}: could not delete the incognito session: {error}");
        }
        forget(id);
    }

    /// Deletes the incognito sessions that a crash or a quit left. Runs once, as the workbench opens.
    pub(crate) fn sweep_incognito(&self) -> Result<()> {
        let left = self.store().incognito_sessions()?;
        for id in left {
            self.store().delete_incognito(&id)?;
            forget(&id);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "incognito_tests.rs"]
mod tests;
