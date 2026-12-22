use std::io;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

pub(crate) fn isolate(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

pub(crate) struct Group(Option<u32>);

impl Group {
    pub(crate) fn new(pid: Option<u32>) -> Self {
        Self(pid)
    }

    pub(crate) fn active(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn reaped(&mut self) {
        self.0 = None;
    }

    pub(crate) fn end(&mut self) {
        let Some(pid) = self.0.take() else { return };
        #[cfg(unix)]
        if let Ok(id) = i32::try_from(pid) {
            use nix::sys::signal::{Signal, killpg};
            use nix::unistd::Pid;
            let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
        }
        #[cfg(windows)]
        {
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
    if grouped {
        isolate(command);
    }
    let child = command.spawn()?;
    let group = Group::new(grouped.then(|| child.id()));
    Ok((child, group))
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
