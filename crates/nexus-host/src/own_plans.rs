//! The plan logins on this computer and what is left of each, for a local engine whose app reads none for it
//! ([`crate::local::set_plans`]). A session then moves near a limit, and the agents' usage report has numbers, as with
//! Nexus for desktop. The agents tell it themselves. They get no prompt, so no model runs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use futures::StreamExt;
use nexus_workbench::accounts;
use nexus_workbench::event::SessionAgent;
use nexus_workbench::harness::harness;
use nexus_workbench::plans::PlanUsage;
use nexus_workbench::process::Shell;
use nexus_workbench::usage::{self, PlanReads};

/// The folder of the extra accounts of this process's engine.
static ACCOUNTS: OnceLock<PathBuf> = OnceLock::new();

/// Reads the plans for the engine in this process, which keeps its extra accounts in `root`. A reader that the app's
/// binary set first stays, for the usage report too.
pub(crate) fn serve(root: PathBuf) {
    if ACCOUNTS.set(root).is_err() || crate::local::plans().is_some() {
        return;
    }
    crate::local::set_plans(std::sync::Arc::new(|| {
        let reads = usage::prepare(agents(), find, adopt_here, plan_env, root_here(), false);
        collect(reads).unwrap_or_default()
    }));
    usage::install_service_usage_reader(|| {
        collect(usage::prepare_desktop_report(agents(), find, plan_env, root_here()))
    });
}

fn root_here() -> Option<&'static Path> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    OnceLock::get(&ACCOUNTS).map(PathBuf::as_path)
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
