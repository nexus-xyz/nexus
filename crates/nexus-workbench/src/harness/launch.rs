use std::path::Path;

use futures::future::BoxFuture;

use crate::driver::{Protocol, Start};
use crate::mcp_servers::SessionMcp;
use crate::process::Spawn;

/// Where the run confirms who pays for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayerCheck {
    Shared,
    BeforeSpawn,
}

/// The driver and steps for one run. An agent can share state between them.
pub struct Launching {
    pub protocol: Box<dyn Protocol>,
    pub steps: Option<Box<dyn LaunchSteps>>,
}

impl Launching {
    pub(super) fn without_steps(protocol: Box<dyn Protocol>) -> Self {
        Self { protocol, steps: None }
    }
}

pub struct SpawnFacts<'a> {
    pub session_mcp: &'a SessionMcp,
    /// None when the agent's launch did not ask about project settings.
    pub project_settings_limited: Option<bool>,
    /// The host's base folder for instructions. None when the host has no configured folder.
    pub instructions_base: Option<&'a Path>,
    /// Startup memory for a session file. None when memory is unavailable or delivered another way.
    pub startup_memory: Option<&'a str>,
    /// Project instructions to pass to the agent. None when launch preparation supplied no text.
    pub project_instructions: Option<&'a str>,
    /// The root of the session's project. It can differ from the process's working directory.
    pub project_root: &'a Path,
}

/// Owns resources for one run, through its final process cleanup.
pub trait LaunchSteps: Send {
    fn refuse_start(&self, _start: &Start) -> Result<(), String> {
        Ok(())
    }

    /// Select the program after the host prepares the launch, before tools are armed.
    fn prepare_program(&self, _spawn: &mut Spawn) -> Result<(), String> {
        Ok(())
    }

    /// Amend the launch after tools and startup memory are chosen.
    fn prepare_spawn(
        &mut self,
        _spawn: &mut Spawn,
        _protocol: &mut dyn Protocol,
        _facts: &SpawnFacts<'_>,
    ) -> Result<(), String> {
        Ok(())
    }

    fn stderr_filter(&self, _mcp: &SessionMcp) -> Option<StderrFilter> {
        None
    }

    /// A final check with the sandbox in place. A stop cancels the future.
    fn before_spawn<'a>(
        &'a mut self,
        _spawn: &'a Spawn,
        _prepared: &'a Spawn,
    ) -> Option<BoxFuture<'a, Result<(), String>>> {
        None
    }

    fn kills_when_closed_early(&self) -> bool {
        false
    }
}

pub type StderrFilter = Box<dyn FnMut(&[u8], bool) -> Vec<u8> + Send>;

/// Start cleanup at the reap, and let a run with steps wait for the sweep before dropping them.
pub(crate) fn end_launch_leftovers(
    pid: Option<u32>,
    run: crate::run_mark::RunMark,
    wait: bool,
) -> Option<tokio::task::JoinHandle<()>> {
    crate::process::end_leftovers(pid);
    #[cfg(unix)]
    if wait {
        return Some(nexus_task::spawn_blocking(move || {
            crate::run_mark::end_run_blocking(run)
        }));
    }
    let _ = wait;
    crate::run_mark::end_run(run);
    None
}
