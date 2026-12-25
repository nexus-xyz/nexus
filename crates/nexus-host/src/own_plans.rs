//! The plan logins on this computer and what is left of each, for a local engine whose app reads none for it
//! ([`crate::local::set_plans`]). A session then moves near a limit, and the agents' usage report has numbers, as with
//! Nexus for desktop. The agents tell it themselves. They get no prompt, so no model runs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use futures::StreamExt;
use nexus_workbench::Workbench;
use nexus_workbench::accounts;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::harness::harness;
use nexus_workbench::plans::PlanUsage;
use nexus_workbench::process::Shell;
use nexus_workbench::usage::{self, PlanReads};
use tokio::sync::watch;

use crate::gateway::now_ms;

/// How often the engine looks for a limit that started again.
const RESET_CHECK: Duration = Duration::from_secs(30);

/// The reader of this process's engine, when its app set none.
static OWN: OnceLock<OwnPlans> = OnceLock::new();

struct OwnPlans {
    /// The folder of the extra accounts.
    root: PathBuf,
    /// The last readings. Each new set goes to the workbench ([`follow`]).
    known: watch::Sender<Known>,
    reading: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Clone, Default)]
struct Known {
    plans: Vec<PlanUsage>,
    /// Epoch milliseconds.
    read_at: i64,
}

impl Known {
    /// A limit started again since the reading, so its number is no longer true.
    fn outdated(&self, now: i64) -> bool {
        let mut limits = self.plans.iter().flat_map(|plan| &plan.limits);
        limits.any(|limit| limit.resets_at.is_some_and(|at| self.read_at < at && at <= now))
    }
}

/// Reads the plans for the engine in this process, which keeps its extra accounts in `root`. A reader that the app's
/// binary set first stays, for the usage report too.
pub(crate) fn serve(root: PathBuf) {
    if crate::local::plans().is_some() {
        return;
    }
    let reader = OwnPlans {
        root,
        known: watch::Sender::default(),
        reading: Mutex::default(),
    };
    if OWN.set(reader).is_err() {
        return;
    }
    crate::local::set_plans(std::sync::Arc::new(|| {
        read_behind();
        own().map(|own| own.known.borrow().plans.clone()).unwrap_or_default()
    }));
    usage::install_service_usage_reader(|| {
        collect(usage::prepare_desktop_report(agents(), find, plan_env, root_here()))
    });
}

/// Gives `workbench` each reading, from the first one now. A start never waits for one: the agents take a second or
/// more to answer. It uses what the workbench knows, from the last reading and from the sessions' own reports.
pub(crate) fn follow(workbench: Workbench) -> Option<tokio::task::JoinHandle<()>> {
    let own = own()?;
    let mut known = own.known.subscribe();
    read_behind();
    Some(nexus_task::spawn(async move {
        loop {
            tokio::select! {
                changed = known.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    let plans = known.borrow_and_update().plans.clone();
                    workbench.checked_plans(&plans);
                }
                () = tokio::time::sleep(RESET_CHECK) => {
                    if known.borrow().outdated(now_ms()) {
                        read_behind();
                    }
                }
            }
        }
    }))
}

/// Starts a reading, unless one runs, and does not wait for it. False: the app's binary reads the plans.
pub(crate) fn read_behind() -> bool {
    let Some(own) = own() else { return false };
    let mut reading = own.reading.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if reading.as_ref().is_none_or(JoinHandle::is_finished) {
        // Not on the runtime, whose end waits for its blocking work.
        *reading = Some(std::thread::spawn(move || {
            let read_at = now_ms();
            let reads = usage::prepare(agents(), find, adopt_here, plan_env, Some(&own.root), false);
            if let Ok(plans) = collect(reads)
                && !plans.is_empty()
            {
                own.known.send_replace(Known { plans, read_at });
            }
        }));
    }
    true
}

fn own() -> Option<&'static OwnPlans> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    OnceLock::get(&OWN)
}

fn root_here() -> Option<&'static Path> {
    own().map(|own| own.root.as_path())
}

fn agents() -> impl Iterator<Item = SessionAgent> {
    SessionAgent::ALL
        .into_iter()
        .filter(|agent| harness(*agent).reads_plan_usage())
}

fn find(agent: SessionAgent) -> Option<PathBuf> {
    crate::gateway::find(agent, &Shell::Login)
}

fn plan_env(agent: SessionAgent) -> HashMap<String, String> {
    crate::gateway::plan_env(agent, &Shell::Login)
}

fn adopt_here(root: &Path, agent: SessionAgent) {
    adopt(root, agent, &crate::gateway::agent_env(&Shell::Login));
}

/// Every reading of `reads`, in the order of its logins. Blocks until the last agent answered.
pub(crate) fn collect(reads: PlanReads) -> Result<Vec<PlanUsage>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let (_, reads) = reads.into_parts();
    let mut plans: Vec<(usize, PlanUsage)> = runtime.block_on(reads.collect());
    plans.sort_by_key(|(index, _)| *index);
    Ok(plans.into_iter().map(|(_, plan)| plan).collect())
}

/// Links the agent's logins that the person made outside Nexus (`~/.claude-work` beside `~/.claude`). One that they
/// removed stays removed.
pub(crate) fn adopt(root: &Path, agent: SessionAgent, env: &HashMap<String, String>) {
    let Some(home) = env.get("HOME").or_else(|| env.get("USERPROFILE")).map(PathBuf::from) else {
        return;
    };
    let Some(own) = accounts::profile_dir(agent, &home, &|name| env.get(name).cloned()) else {
        return;
    };
    for profile in accounts::discover(agent, &home, &own, &[]) {
        if let Err(error) = accounts::adopt(root, agent, &profile) {
            eprintln!("nexus-host: could not list {}: {error}", profile.display());
        }
    }
}
