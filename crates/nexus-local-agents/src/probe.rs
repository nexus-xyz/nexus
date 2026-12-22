//! Lets the host protect a probe before the caller configures its pipes and process lifetime.

use std::collections::HashSet;
use std::io;
use std::process::Command;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::Agent;

/// A running probe. Dropping it before collection finishes ends its process group.
pub struct Child {
    group: crate::status_group::Group,
    process: tokio::process::Child,
}

/// Install the Desktop host's Windows Job Object support before running probes.
#[cfg(windows)]
pub fn install_windows_job(suspend: fn(&mut Command), attach: fn(u32) -> io::Result<Box<dyn Send>>) {
    let _ = crate::status_group::JOB_HOOKS.set((suspend, attach));
}

impl std::ops::Deref for Child {
    type Target = tokio::process::Child;

    fn deref(&self) -> &Self::Target {
        &self.process
    }
}

impl std::ops::DerefMut for Child {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.process
    }
}

impl Child {
    /// Wait for a probe that finished without a timeout.
    pub async fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        let status = self.process.wait().await?;
        self.group.reaped();
        Ok(status)
    }

    /// End the group before reaping its leader.
    pub fn start_kill(&mut self) -> io::Result<()> {
        self.group.end();
        self.process.start_kill()
    }

    pub async fn kill(&mut self) -> io::Result<()> {
        self.start_kill()?;
        self.wait().await.map(|_| ())
    }
}

/// Start a prepared probe in a process group of its own.
pub fn spawn(command: &mut tokio::process::Command, deadline: Instant) -> io::Result<Child> {
    remaining(deadline)?;
    let start = crate::status_group::isolate(command.as_std_mut());
    let process = command.kill_on_drop(true).spawn()?;
    let pid = process
        .id()
        .ok_or_else(|| io::Error::other("The agent check stopped before it started."))?;
    Ok(Child {
        group: start.track(pid)?,
        process,
    })
}

/// Collect both pipes before reaping the leader, so its group ID stays reserved during the read.
pub(crate) async fn output(
    command: &mut tokio::process::Command,
    capture_stderr: bool,
    deadline: Instant,
) -> io::Result<std::process::Output> {
    use std::process::Stdio;
    use tokio::io::{AsyncRead, AsyncReadExt};

    async fn read(pipe: Option<impl AsyncRead + Unpin>) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            pipe.read_to_end(&mut bytes).await?;
        }
        Ok(bytes)
    }

    if capture_stderr {
        command.stderr(Stdio::piped());
    }
    let mut child = spawn(command.stdout(Stdio::piped()), deadline)?;
    drop(child.stdin.take());
    let collect = async {
        let (stdout, stderr) = tokio::try_join!(read(child.stdout.take()), read(child.stderr.take()))?;
        let status = child.wait().await?;
        Ok(std::process::Output { status, stdout, stderr })
    };
    match tokio::time::timeout_at(deadline.into(), collect).await {
        Ok(result) => result,
        Err(_) => {
            let _ = child.kill().await;
            Err(timeout_error())
        }
    }
}

/// Replaces a probe command. The boolean says whether the command inherits its parent's environment.
/// The caller configures stdin, stdout, stderr and the deadline on the returned command.
/// `Ok(None)` means the host's policy permits this agent to run without wrapping.
pub type Wrap = fn(Agent, &Command, bool, Instant) -> io::Result<Option<Command>>;

static WRAP: OnceLock<Wrap> = OnceLock::new();

/// Installs the host's probe wrapper. Only the first call takes effect.
pub fn install(wrap: Wrap) {
    let _ = WRAP.set(wrap);
}

fn timeout_error() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "The agent check timed out. Try again.")
}

/// Time left to prepare or run a probe.
pub fn remaining(deadline: Instant) -> io::Result<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "The agent check timed out. Try again.",
        ))
    } else {
        Ok(left)
    }
}

/// Returns the protected command or the original command when the host has no wrapper.
pub fn command(agent: Agent, command: Command, inherit_env: bool, deadline: Instant) -> io::Result<Command> {
    let Some(wrap) = WRAP.get() else { return Ok(command) };
    remaining(deadline)?;
    let (answer, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let _ = answer.send(wrap_command(wrap, agent, command, inherit_env, deadline));
    })?;
    receiver
        .recv_timeout(remaining(deadline)?)
        .map_err(|error| match error {
            std::sync::mpsc::RecvTimeoutError::Timeout => timeout_error(),
            std::sync::mpsc::RecvTimeoutError::Disconnected => {
                io::Error::other("Nexus could not prepare the agent check. Try again.")
            }
        })?
}

pub(crate) async fn command_async(
    agent: Agent,
    command: Command,
    inherit_env: bool,
    deadline: Instant,
) -> io::Result<Command> {
    let Some(wrap) = WRAP.get() else { return Ok(command) };
    prepare_async(deadline, move || {
        wrap_command(wrap, agent, command, inherit_env, deadline)
    })
    .await
}

/// Bounds sandbox preparation without blocking the caller's async runtime.
pub async fn prepare_async<T: Send + 'static>(
    deadline: Instant,
    prepare: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    remaining(deadline)?;
    let task = nexus_task::spawn_blocking(move || {
        remaining(deadline)?;
        prepare()
    });
    let prepared = tokio::time::timeout_at(deadline.into(), task)
        .await
        .map_err(|_| timeout_error())?
        .map_err(io::Error::other)??;
    remaining(deadline)?;
    Ok(prepared)
}

fn wrap_command(
    wrap: &Wrap,
    agent: Agent,
    command: Command,
    inherit_env: bool,
    deadline: Instant,
) -> io::Result<Command> {
    remaining(deadline)?;
    match wrap(agent, &command, inherit_env, deadline) {
        Ok(Some(protected)) => return remaining(deadline).map(|_| protected),
        Ok(None) => {}
        Err(error) => {
            static REPORTED: LazyLock<Mutex<HashSet<Agent>>> = LazyLock::new(Mutex::default);
            let first = REPORTED.lock().unwrap_or_else(|held| held.into_inner()).insert(agent);
            if first {
                log::warn!(
                    "Nexus could not prepare the sandbox for {}. {error}",
                    agent.entry().identity.name
                );
            }
            return Err(error);
        }
    }
    remaining(deadline).map(|_| command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_deadline_stops_waiting_for_sandbox_preparation() {
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let started = Instant::now();
        let deadline = started + Duration::from_millis(50);
        let result = prepare_async(deadline, move || {
            let _ = blocked.recv_timeout(Duration::from_secs(2));
            Ok(())
        })
        .await;
        drop(release);
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "waited for the blocked worker"
        );
        assert_eq!(
            result.expect_err("preparation exceeded the deadline").kind(),
            io::ErrorKind::TimedOut
        );
    }
}
