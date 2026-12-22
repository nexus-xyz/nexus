use std::process::{Child, Command};

#[cfg(windows)]
pub(crate) type JobHooks = (fn(&mut Command), fn(u32) -> std::io::Result<Box<dyn Send>>);

#[cfg(windows)]
pub(crate) static JOB_HOOKS: std::sync::OnceLock<JobHooks> = std::sync::OnceLock::new();

pub(crate) struct Start {
    #[cfg(windows)]
    attach: Option<fn(u32) -> std::io::Result<Box<dyn Send>>>,
}

pub(crate) fn isolate(command: &mut Command) -> Start {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    let attach = JOB_HOOKS.get().map(|(suspend, attach)| {
        suspend(command);
        *attach
    });
    #[cfg(not(any(unix, windows)))]
    let _ = command;
    Start {
        #[cfg(windows)]
        attach,
    }
}

impl Start {
    pub(crate) fn track(self, pid: u32) -> std::io::Result<Group> {
        Ok(Group {
            pid: Some(pid),
            #[cfg(windows)]
            job: self.attach.map(|attach| attach(pid)).transpose()?,
        })
    }
}

pub(crate) struct Group {
    pid: Option<u32>,
    #[cfg(windows)]
    job: Option<Box<dyn Send>>,
}

impl Group {
    pub(crate) fn end(&mut self) {
        if let Some(pid) = self.pid.take() {
            kill_group(pid);
        }
        #[cfg(windows)]
        drop(self.job.take());
    }

    pub(crate) fn reaped(&mut self) {
        self.pid = None;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

pub(crate) fn spawn(command: &mut Command) -> std::io::Result<(Child, Group)> {
    let start = isolate(command);
    let child = command.spawn()?;
    match start.track(child.id()) {
        Ok(group) => Ok((child, group)),
        Err(error) => {
            kill(child);
            Err(error)
        }
    }
}

pub(crate) fn kill_group(id: u32) {
    #[cfg(unix)]
    if let Ok(id) = i32::try_from(id) {
        use nix::sys::signal::{Signal, killpg};
        use nix::unistd::Pid;
        let _ = killpg(Pid::from_raw(id), Signal::SIGKILL);
    }
    #[cfg(not(unix))]
    let _ = id;
}

pub(crate) fn kill(mut child: Child) {
    kill_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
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
