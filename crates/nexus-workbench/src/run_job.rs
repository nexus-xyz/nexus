//! Windows: each session's agent runs in a Job Object of its own ([`nexus_process_tree::Job`]), held here by the
//! agent's pid. A stop ends the job, so it reaches every process the agent started, also one that left its console.
//! When this process ends, a crash included, Windows closes the jobs and ends what is in them.
//!
//! A sandbox launcher starts suspended and resumes after assignment. Other sessions attach after they start.
//! Desktop probes hold their own jobs for the lifetime of the check.

#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
fn jobs() -> &'static Mutex<HashMap<u32, nexus_process_tree::Job>> {
    static JOBS: OnceLock<Mutex<HashMap<u32, nexus_process_tree::Job>>> = OnceLock::new();
    JOBS.get_or_init(Mutex::default)
}

/// Assign the sandbox launcher before its first instruction can run.
#[cfg(windows)]
pub(crate) fn hold_suspended(pid: u32) -> std::io::Result<()> {
    let mut jobs = jobs()
        .lock()
        .map_err(|_| std::io::Error::other("Nexus could not track the sandbox process."))?;
    let job = nexus_process_tree::Job::attach_suspended(pid)?;
    jobs.insert(pid, job);
    Ok(())
}

/// Ends every process in the job of the agent `pid`, and keeps the job. False when the agent has no job.
pub fn end(pid: u32) -> bool {
    #[cfg(windows)]
    return jobs()
        .lock()
        .ok()
        .and_then(|jobs| jobs.get(&pid).map(|job| job.end().is_ok()))
        .unwrap_or(false);
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Lets go of the job of the agent `pid`, which was reaped: closing it ends what the agent left running. False when
/// the agent had no job.
pub fn release(pid: u32) -> bool {
    #[cfg(windows)]
    return jobs().lock().ok().and_then(|mut jobs| jobs.remove(&pid)).is_some();
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

#[cfg(test)]
#[path = "run_job_tests.rs"]
mod tests;
