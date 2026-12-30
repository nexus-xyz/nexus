//! Lets the host protect a probe before the caller configures its pipes and process lifetime.

use std::collections::HashSet;
use std::io;
use std::process::Command;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::Agent;

/// Sign-in renewals may need time to save a token after the caller stops waiting.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum End {
    Immediate,
    RenewLogin,
}

impl End {
    pub(crate) fn login_status(agent: Agent) -> Self {
        if agent == Agent::Opencode {
            Self::Immediate
        } else {
            Self::RenewLogin
        }
    }
}

/// The vendor can invalidate the old token before the CLI saves its replacement.
pub const RENEWAL_GRACE: Duration = Duration::from_secs(30);

/// A Desktop-provided Windows job held for the life of a probe.
#[cfg(windows)]
pub trait WindowsJob: Send {
    fn allow_survivors(&self) -> io::Result<()>;
    fn end(&self) -> io::Result<()>;
}

/// Installs suspended Windows startup for both sandboxed and unwrapped Desktop probes.
#[cfg(windows)]
pub fn install_windows_job(suspend: fn(&mut Command), attach: fn(u32) -> io::Result<Box<dyn WindowsJob>>) {
    let _ = crate::status_group::JOB_HOOKS.set((suspend, attach));
}

/// A running probe. Owns the leader and keeps its process group valid until it is reaped.
pub struct Child {
    live: Option<(tokio::process::Child, crate::status_group::Group)>,
    end: End,
}

impl Child {
    fn live(&mut self) -> &mut (tokio::process::Child, crate::status_group::Group) {
        self.live.as_mut().expect("probe still owned")
    }

    pub fn id(&self) -> Option<u32> {
        self.live.as_ref().and_then(|(leader, _)| leader.id())
    }

    pub fn take_stdin(&mut self) -> Option<tokio::process::ChildStdin> {
        self.live().0.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<tokio::process::ChildStdout> {
        self.live().0.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<tokio::process::ChildStderr> {
        self.live().0.stderr.take()
    }

    pub async fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        let (process, group) = self.live();
        let result = process.wait().await;
        group.reaped();
        result
    }

    pub async fn kill(&mut self) -> io::Result<()> {
        let (process, group) = self.live();
        group.end();
        process.kill().await
    }

    /// Stop waiting, close stdin and give the probe time to save its login.
    pub fn retire(self) {
        self.retire_after(RENEWAL_GRACE);
    }

    #[doc(hidden)]
    pub fn retire_after(mut self, grace: Duration) {
        if let Some((mut process, group)) = self.live.take() {
            drop(process.stdin.take());
            crate::status_group::retire_after(process, group, grace);
        }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        let Some((mut process, mut group)) = self.live.take() else {
            return;
        };
        if !group.active() {
            return;
        }
        drop(process.stdin.take());
        match self.end {
            End::Immediate => {
                group.end();
                let _ = process.start_kill();
            }
            End::RenewLogin => crate::status_group::retire_after(process, group, RENEWAL_GRACE),
        }
    }
}

/// Start a prepared probe in a process group of its own.
pub fn spawn(command: &mut tokio::process::Command, deadline: Instant, end: End) -> io::Result<Child> {
    remaining(deadline)?;
    let start = crate::status_group::prepare(command.as_std_mut(), true);
    // A renewing probe can finish even when its caller or its runtime exits.
    let mut process = command.kill_on_drop(end == End::Immediate).spawn()?;
    match start.track(process.id()) {
        Ok(group) => Ok(Child {
            live: Some((process, group)),
            end,
        }),
        Err(error) => {
            let _ = process.start_kill();
            Err(error)
        }
    }
}

/// [`output`] with both pipes, which tells `said` each line as it comes.
pub(crate) async fn output_telling(
    command: &mut tokio::process::Command,
    deadline: Instant,
    said: crate::install::Said<'_>,
) -> io::Result<std::process::Output> {
    collect(command, true, deadline, Some(said)).await
}

/// Collect both pipes before reaping the leader, so its group ID stays reserved during the read.
pub(crate) async fn output(
    command: &mut tokio::process::Command,
    capture_stderr: bool,
    deadline: Instant,
) -> io::Result<std::process::Output> {
    collect(command, capture_stderr, deadline, None).await
}

async fn collect(
    command: &mut tokio::process::Command,
    capture_stderr: bool,
    deadline: Instant,
    said: Option<crate::install::Said<'_>>,
) -> io::Result<std::process::Output> {
    use std::process::Stdio;
    use tokio::io::{AsyncRead, AsyncReadExt};

    async fn read(pipe: Option<impl AsyncRead + Unpin>, said: Option<crate::install::Said<'_>>) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let Some(mut pipe) = pipe else {
            return Ok(bytes);
        };
        let Some(said) = said else {
            pipe.read_to_end(&mut bytes).await?;
            return Ok(bytes);
        };
        let mut told = 0;
        while pipe.read_buf(&mut bytes).await? > 0 {
            // A progress bar ends its lines with a carriage return.
            while let Some(end) = bytes[told..].iter().position(|byte| matches!(byte, b'\n' | b'\r')) {
                let line = String::from_utf8_lossy(&bytes[told..told + end]);
                if !line.trim().is_empty() {
                    said(line.trim());
                }
                told += end + 1;
            }
        }
        Ok(bytes)
    }

    if capture_stderr {
        command.stderr(Stdio::piped());
    }
    let mut child = spawn(command.stdout(Stdio::piped()), deadline, End::Immediate)?;
    drop(child.take_stdin());
    let collect = async {
        let (stdout, stderr) = tokio::try_join!(read(child.take_stdout(), said), read(child.take_stderr(), said))?;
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
pub type Wrap = fn(Agent, &Command, bool, Instant, End) -> io::Result<Option<Command>>;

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
    if left.is_zero() { Err(timeout_error()) } else { Ok(left) }
}

/// Returns the protected command or the original command when the host has no wrapper.
pub fn command(agent: Agent, command: Command, inherit_env: bool, deadline: Instant) -> io::Result<Command> {
    command_with_end(agent, command, inherit_env, deadline, End::Immediate)
}

pub(crate) fn command_with_end(
    agent: Agent,
    command: Command,
    inherit_env: bool,
    deadline: Instant,
    end: End,
) -> io::Result<Command> {
    let Some(wrap) = WRAP.get() else { return Ok(command) };
    remaining(deadline)?;
    let (answer, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new().spawn(move || {
        let _ = answer.send(wrap_command(wrap, agent, command, inherit_env, deadline, end));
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
    end: End,
) -> io::Result<Command> {
    let Some(wrap) = WRAP.get() else { return Ok(command) };
    prepare_async(deadline, move || {
        wrap_command(wrap, agent, command, inherit_env, deadline, end)
    })
    .await
}

/// Bounds sandbox preparation without blocking the caller's async runtime.
pub async fn prepare_async<T: Send + 'static>(
    deadline: Instant,
    prepare: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    remaining(deadline)?;
    let (answer, receiver) = tokio::sync::oneshot::channel();
    std::thread::Builder::new().spawn(move || {
        let _ = answer.send(remaining(deadline).and_then(|_| prepare()));
    })?;
    let prepared = tokio::time::timeout_at(deadline.into(), receiver)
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
    end: End,
) -> io::Result<Command> {
    remaining(deadline)?;
    match wrap(agent, &command, inherit_env, deadline, end) {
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

    #[test]
    fn the_deadline_stops_waiting_for_preparation_through_runtime_shutdown() {
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let worker_started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker = worker_started.clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let started = Instant::now();
        let deadline = started + Duration::from_millis(300);
        let result = runtime.block_on(prepare_async(deadline, move || {
            worker.store(true, std::sync::atomic::Ordering::Release);
            let _ = blocked.recv_timeout(Duration::from_secs(3));
            Ok(())
        }));
        drop(runtime);
        let elapsed = started.elapsed();
        drop(release);
        assert!(
            worker_started.load(std::sync::atomic::Ordering::Acquire),
            "the worker started before the deadline"
        );
        assert!(
            elapsed < Duration::from_secs(2),
            "runtime waited for the worker: {elapsed:?}"
        );
        assert_eq!(
            result.expect_err("preparation exceeded the deadline").kind(),
            io::ErrorKind::TimedOut
        );
    }
}
