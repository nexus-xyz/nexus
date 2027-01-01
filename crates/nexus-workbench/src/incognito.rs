//! Incognito sessions (`StartIntent::incognito`): nothing of them is kept after they close.
//!
//! An incognito session does not sync, reads and writes no shared memory, exports no usage and gets no title from a
//! model. Its agent keeps no history of its own ([`nexus_local_agents::incognito`]), so it cannot go on once its agent
//! ends. Deleting it overwrites its rows ([`crate::store::Store::delete_incognito`]), and the next start deletes one
//! that a crash left. Its rows are in the session store while it is open: the engine has one store for all sessions.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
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
    let run = nexus_local_agents::incognito::IncognitoRun {
        args: &mut args,
        env: &mut env,
        scratch: &scratch,
        own_login,
    };
    incognito(agent, run)
}

/// [`nexus_local_agents::incognito::incognito`] for a session's agent. Nexus's own agent is no coding agent: it can't.
fn incognito(agent: SessionAgent, run: nexus_local_agents::incognito::IncognitoRun<'_>) -> Result<()> {
    let Some(coding) = agent.coding() else {
        let label = crate::driver::label(agent);
        return Err(format!("{label} {}", nexus_local_agents::incognito::CANNOT));
    };
    nexus_local_agents::incognito::incognito(coding, run)
}

/// Refuses a copy of session `id` (a fork, side chat or handoff) when it is incognito.
pub(crate) fn copyable(id: &str) -> Result<()> {
    if is(id) { Err(NO_COPY.into()) } else { Ok(()) }
}

/// Whether session `record` goes on from its agent's own conversation. An incognito agent kept none, so it can't.
pub(crate) fn resumed(record: &crate::store::ThreadRecord) -> Result<bool> {
    let goes_on = record.native_started || record.fork_from.is_some();
    if goes_on && is(&record.summary.id) {
        Err(ENDED.into())
    } else {
        Ok(record.native_started)
    }
}

/// The shared memory of session `id`: none when it is incognito.
pub(crate) fn sharing(id: &str, chosen: nexus_agent_memory::Sharing) -> nexus_agent_memory::Sharing {
    if is(id) {
        nexus_agent_memory::Sharing::Off
    } else {
        chosen
    }
}

/// The text that names session `id` and its branch: none of an incognito session's messages.
pub(crate) fn named_from<'a>(id: &str, text: &'a str) -> &'a str {
    if is(id) { "" } else { text }
}

/// The title of incognito session `id`; None for another.
pub(crate) fn title(id: &str) -> Option<String> {
    is(id).then(|| TITLE.to_owned())
}

/// Deletes session `id` from `store`. An incognito one is overwritten, and its folder goes too.
pub(crate) fn delete(store: &crate::store::Store, id: &str) -> Result<()> {
    if !is(id) {
        return store.delete_thread(id);
    }
    store.delete_incognito(id)?;
    forget(id);
    Ok(())
}

/// Changes the launch of session `id`, when it is incognito, so that it keeps nothing: no usage report, no shared
/// memory, and the agent's own no-history flags.
pub(crate) fn launch(id: &str, summary: &crate::event::ThreadSummary, launch: &mut Launch) -> Result<()> {
    if !is(id) {
        return Ok(());
    }
    let own_login = summary.via == crate::event::Via::Subscription && summary.provider.is_none();
    agent_launch(id, summary.agent, own_login, launch)
}

fn agent_launch(id: &str, agent: SessionAgent, own_login: bool, launch: &mut Launch) -> Result<()> {
    launch.subscription_usage = None;
    let env = &mut launch.spawn.env;
    env.insert(
        nexus_agent_memory::tools::SHARING_ENV.into(),
        nexus_agent_memory::Sharing::Off.as_str().into(),
    );
    let scratch = scratch(id);
    std::fs::create_dir_all(&scratch).map_err(|error| format!("Could not start the incognito session: {error}"))?;
    let run = nexus_local_agents::incognito::IncognitoRun {
        args: &mut launch.spawn.args,
        env,
        scratch: &scratch,
        own_login,
    };
    incognito(agent, run)
}

/// A new session marked incognito before it exists. Dropped before [`Begun::keep`], it deletes whatever the failed
/// start left of the session.
pub(crate) struct Begun {
    workbench: Option<Workbench>,
    id: String,
}

impl Begun {
    /// Marks new session `id` incognito, before it is bound to sync or shown.
    pub(crate) fn new(workbench: &Workbench, id: &str) -> Result<Begun> {
        workbench.store().mark_incognito(id)?;
        sessions().insert(id.to_owned());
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
        let Some(workbench) = self.workbench.take() else {
            return;
        };
        if let Err(error) = workbench.store().delete_incognito(&self.id) {
            eprintln!(
                "nexus-workbench: {}: could not delete the incognito session: {error}",
                self.id
            );
        }
        forget(&self.id);
    }
}

/// Deletes the incognito sessions that a crash or a quit left in `store`, with their files attached under
/// `attachments`, then answers its open sessions. Runs once, as the workbench opens to own the store: a workbench
/// beside the owner must not, since the owner may run them. A session whose files stay stays too, still incognito, so
/// the next start or the person's Delete tries again.
pub(crate) fn recover(store: &crate::store::Store, attachments: Option<&Path>) -> Result<Vec<(String, i64)>> {
    for id in store.incognito_sessions()? {
        if let Some(root) = attachments
            && let Err(error) = crate::attachments::remove(root, &id)
        {
            eprintln!("nexus-workbench: {id}: the incognito session stays until its attached files go: {error}");
            sessions().insert(id);
            continue;
        }
        store.delete_incognito(&id)?;
        forget(&id);
    }
    store.open_sessions()
}

#[cfg(test)]
#[path = "incognito_tests.rs"]
mod tests;
