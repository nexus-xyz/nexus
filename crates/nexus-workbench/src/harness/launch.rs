use std::path::Path;

use futures::future::BoxFuture;

use crate::claude_trust::Place;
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
    /// Refuse before host launch. Read the project settings decision only when needed.
    fn refuse_start<'a>(&self, _start: &Start, _project: &dyn Fn() -> Place<'a>) -> Result<(), String> {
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

/// Who waits for the end of what an agent left running outside its process group.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sweep {
    /// Nobody.
    Behind,
    /// The run, for one sweep.
    Once,
    /// The run, until no process of it is left.
    UntilNoneIsLeft,
}

/// How long after a sweep [`Sweep::UntilNoneIsLeft`] looks again.
#[cfg(unix)]
const COMES_BACK: std::time::Duration = std::time::Duration::from_millis(250);

/// Start cleanup at the reap, and let a run with steps wait for the sweep before dropping them.
pub(crate) fn end_launch_leftovers(
    pid: Option<u32>,
    run: crate::run_mark::RunMark,
    sweep: Sweep,
) -> Option<tokio::task::JoinHandle<()>> {
    crate::process::end_leftovers(pid);
    #[cfg(unix)]
    if sweep != Sweep::Behind {
        // Each look is a blocking task that ends soon. The end of a runtime waits for one, so it must never be the loop.
        return Some(nexus_task::spawn(async move {
            loop {
                let run = run.clone();
                let look = nexus_task::spawn_blocking(move || {
                    crate::run_mark::end_run_blocking(run.clone());
                    sweep == Sweep::UntilNoneIsLeft && {
                        // One that starts again by itself is away for a moment.
                        std::thread::sleep(COMES_BACK);
                        crate::run_mark::is_left(&run)
                    }
                });
                if !look.await.unwrap_or(false) {
                    break;
                }
                tokio::time::sleep(crate::run_mark::LEFTOVER_GRACE).await;
            }
        }));
    }
    let _ = sweep;
    crate::run_mark::end_run(run);
    None
}
