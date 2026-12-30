use std::io;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

#[cfg(windows)]
type AttachJob = fn(u32) -> io::Result<Box<dyn crate::probe::WindowsJob>>;

/// Holds a command's process suspended until it is in its job.
#[cfg(windows)]
type SuspendJob = fn(&mut Command);

#[cfg(windows)]
pub(crate) static JOB_HOOKS: std::sync::OnceLock<(SuspendJob, AttachJob)> = std::sync::OnceLock::new();

pub(crate) struct Start {
    grouped: bool,
    #[cfg(windows)]
    attach: Option<AttachJob>,
}

pub(crate) fn prepare(command: &mut Command, grouped: bool) -> Start {
    #[cfg(unix)]
    if grouped {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    let attach = JOB_HOOKS.get().filter(|_| grouped).map(|(suspend, attach)| {
        suspend(command);
        *attach
    });
    #[cfg(not(any(unix, windows)))]
    let _ = command;
    Start {
        grouped,
        #[cfg(windows)]
        attach,
    }
}

impl Start {
    pub(crate) fn track(self, pid: Option<u32>) -> io::Result<Group> {
        let pid = pid.filter(|_| self.grouped);
        Ok(Group {
            pid,
            #[cfg(windows)]
            job: self.attach.zip(pid).map(|(attach, pid)| attach(pid)).transpose()?,
        })
    }
}

pub(crate) struct Group {
    pid: Option<u32>,
    #[cfg(windows)]
    job: Option<Box<dyn crate::probe::WindowsJob>>,
}

impl Group {
    #[cfg(windows)]
    fn allow_survivors(&self) {
        if let Some(job) = &self.job
            && let Err(error) = job.allow_survivors()
        {
            log::warn!("Nexus could not keep the agent check's child processes running. {error}");
        }
    }

    pub(crate) fn active(&self) -> bool {
        self.pid.is_some()
    }

    pub(crate) fn reaped(&mut self) {
        self.pid = None;
        #[cfg(windows)]
        self.allow_survivors();
    }

    pub(crate) fn end(&mut self) {
        let Some(pid) = self.pid.take() else { return };
        #[cfg(unix)]
        if let Ok(id) = i32::try_from(pid) {
            use nix::sys::signal::{Signal, killpg};
            use nix::unistd::Pid;
            let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
        }
        #[cfg(windows)]
        {
            if let Some(job) = self.job.take() {
                let _ = job.end();
                return;
            }
            // The CLI has no Desktop job provider. Keep the fallback for its unwrapped probes.
            use std::process::Stdio;
            let _ = Command::new("taskkill.exe")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(not(any(unix, windows)))]
        let _ = pid;
    }
}

pub(crate) fn spawn(command: &mut Command, grouped: bool) -> io::Result<(Child, Group)> {
    let start = prepare(command, grouped);
    let mut child = command.spawn()?;
    match start.track(Some(child.id())) {
        Ok(group) => Ok((child, group)),
        Err(error) => {
            child.kill_and_reap();
            Err(error)
        }
    }
}

pub(crate) trait Leader: Send + 'static {
    fn poll(&mut self) -> io::Result<Option<ExitStatus>>;
    fn kill_and_reap(&mut self);
}

impl Leader for Child {
    fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.try_wait()
    }

    fn kill_and_reap(&mut self) {
        let _ = self.kill();
        let _ = self.wait();
    }
}

impl Leader for tokio::process::Child {
    fn poll(&mut self) -> io::Result<Option<ExitStatus>> {
        self.try_wait()
    }

    fn kill_and_reap(&mut self) {
        let _ = self.start_kill();
        while matches!(self.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

pub(crate) fn finish<C: Leader>(mut child: C, mut group: Group, end: crate::probe::End) {
    match end {
        crate::probe::End::Immediate => {
            group.end();
            child.kill_and_reap();
        }
        crate::probe::End::RenewLogin => retire_after(child, group, crate::probe::RENEWAL_GRACE),
    }
}

/// Wait during renewal. Signal the group only after polling an unreaped, still-running leader.
pub(crate) fn retire_after<C: Leader>(mut child: C, mut group: Group, grace: Duration) {
    #[cfg(windows)]
    group.allow_survivors();
    std::thread::spawn(move || {
        let deadline = Instant::now() + grace;
        loop {
            match child.poll() {
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
                Ok(None) => {
                    group.end();
                    child.kill_and_reap();
                    return;
                }
                Ok(Some(_)) | Err(_) => {
                    group.reaped();
                    return;
                }
            }
        }
    });
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::{Duration, Instant};

    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;

    use crate::{Agent, Login, read_check, run_status};

    #[test]
    fn timed_out_status_kills_a_grandchild_after_the_leader_exits() {
        let dir = tempfile::tempdir().expect("test directory");
        let launcher = dir.path().join("opencode");
        let pid_file = dir.path().join("pid");
        crate::output::write_fake_script(&launcher, "#!/bin/sh\n/bin/sleep 20 &\nprintf '%s' \"$!\" > \"$1\"\n");
        let mut command = super::Command::new(launcher);
        command.arg(&pid_file);
        let started = Instant::now();
        let deadline = Agent::Opencode.entry().sign_in.status_timeout;
        let output = run_status(Agent::Opencode, command, Instant::now() + deadline);
        let elapsed = started.elapsed();
        let pid: i32 = std::fs::read_to_string(pid_file)
            .expect("grandchild PID file")
            .parse()
            .expect("PID");
        let exited = || {
            let stat = super::Command::new("ps")
                .args(["-o", "stat=", "-p", &pid.to_string()])
                .output()
                .expect("ps");
            !stat.status.success() || String::from_utf8_lossy(&stat.stdout).trim_start().starts_with('Z')
        };
        let cleanup_deadline = Instant::now() + Duration::from_secs(1);
        while !exited() && Instant::now() < cleanup_deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        if !exited() {
            let _ = kill(Pid::from_raw(pid), Signal::SIGKILL);
            panic!("status check left its grandchild running");
        }
        assert_eq!(read_check(Agent::Opencode, output.as_ref()), (Login::Unknown, None));
        assert!(
            (deadline..deadline + Duration::from_secs(2)).contains(&elapsed),
            "{elapsed:?}"
        );
    }
}
