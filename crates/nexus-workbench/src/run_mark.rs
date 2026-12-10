//! The mark of one agent run, and the end of whatever still carries it.
//!
//! The harness leads its own process group, and a stop signals that group ([`crate::process`]). A process that left
//! the group escapes it: Codex starts each MCP server in a group of its own, OpenCode in a session of its own, and a
//! shell can `setsid`. Each one still inherits the harness's environment, so the run puts a mark there
//! ([`RUN_VAR`]), and [`end_run`] ends every process that carries it once the harness was reaped.
//!
//! Only session harnesses get a mark. Terminal commands (`keep_running` included) and the side pane's terminals are
//! started by the app, not by the harness, so they never carry one and no harness stop reaches them. A process the
//! harness's own tools daemonize does carry it, and ends with the run; `terminal_run` with `keep_running` is the way
//! to keep a process. A process that drops the variable (`env -u NEXUS_RUN`) escapes.

use std::sync::OnceLock;
use std::time::Duration;

/// The variable every process of one run carries: `<instance>.<run>`.
pub const RUN_VAR: &str = "NEXUS_RUN";

/// How long the processes a run left behind get to end after SIGTERM, before SIGKILL.
pub const LEFTOVER_GRACE: Duration = Duration::from_secs(2);

/// One run's mark: this process's instance, then an id new for each spawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunMark(String);

impl RunMark {
    pub fn new() -> RunMark {
        RunMark(format!("{}.{}", instance(), uuid::Uuid::new_v4().simple()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for RunMark {
    fn default() -> Self {
        RunMark::new()
    }
}

impl std::fmt::Display for RunMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// This process's part of every mark it hands out, the same for its whole life.
pub fn instance() -> &'static str {
    static INSTANCE: OnceLock<String> = OnceLock::new();
    INSTANCE.get_or_init(|| {
        format!(
            "{}-{}",
            std::process::id(),
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        )
    })
}

/// Ends, on a thread of its own, every process that still carries `mark`: SIGTERM, then SIGKILL after
/// [`LEFTOVER_GRACE`]. Call it after the harness was reaped. Nothing on Windows, where a Job Object holds the tree.
pub fn end_run(mark: RunMark) {
    #[cfg(unix)]
    std::thread::spawn(move || {
        let ended = end_marked(RUN_VAR, mark.as_str(), Some(LEFTOVER_GRACE));
        if ended > 0 {
            eprintln!("nexus-workbench: ended {ended} process(es) that run {mark} left behind");
        }
    });
    #[cfg(not(unix))]
    let _ = mark;
}

/// Ends every process whose environment sets `var` to `value`, wherever its process group or session is, and returns
/// how many it found. With a grace, each gets SIGTERM first, and SIGKILL only if it still runs when the grace is over;
/// without one, SIGKILL at once. Before each signal the mark is read again, so a pid the system gave to another
/// process meanwhile is never signalled. Blocks for up to the grace.
#[cfg(unix)]
pub fn end_marked(var: &str, value: &str, grace: Option<Duration>) -> usize {
    use nix::sys::signal::Signal;
    let found = nexus_process_tree::with_env(var, |found| found == value);
    let marked = |pid: &u32| nexus_process_tree::has_env(*pid, var, value);
    let signal = |pid: u32, signal: Signal| {
        if let Ok(pid) = i32::try_from(pid) {
            let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), signal);
        }
    };
    if let Some(grace) = grace {
        found
            .iter()
            .copied()
            .filter(marked)
            .for_each(|pid| signal(pid, Signal::SIGTERM));
        let deadline = std::time::Instant::now() + grace;
        while found.iter().any(marked) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    found
        .iter()
        .copied()
        .filter(marked)
        .for_each(|pid| signal(pid, Signal::SIGKILL));
    found.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_names_this_instance_and_differs_for_each_run() {
        let (one, two) = (RunMark::new(), RunMark::new());
        assert_ne!(one, two);
        assert!(one.as_str().starts_with(&format!("{}.", instance())));
        assert!(instance().starts_with(&format!("{}-", std::process::id())));
        assert_eq!(one.to_string(), one.as_str());
    }

    /// A process that left its parent's group and session still ends by its mark: one that ignores SIGTERM after the
    /// grace, another at the SIGTERM. A process with another run's mark stays.
    #[cfg(target_os = "linux")]
    #[test]
    fn ends_marked_processes_in_any_group_and_spares_other_runs() {
        let (mine, other) = (RunMark::new(), RunMark::new());
        let start = |mark: &RunMark, script: &str| {
            let mut command = crate::process::command("setsid");
            command.args(["sh", "-c", script]).env(RUN_VAR, mark.as_str());
            command.spawn().unwrap_or_else(|e| panic!("setsid: {e}"))
        };
        let mut stubborn = start(&mine, "trap '' TERM; sleep 30");
        let mut polite = start(&mine, "exec sleep 30");
        let mut spared = start(&other, "exec sleep 30");
        // Each child has read its environment once its shell runs.
        std::thread::sleep(Duration::from_millis(200));
        let found = end_marked(RUN_VAR, mine.as_str(), Some(Duration::from_millis(300)));
        let reaped = |child: &mut std::process::Child| {
            (0..100).any(|_| {
                let done = matches!(child.try_wait(), Ok(Some(_)));
                if !done {
                    std::thread::sleep(Duration::from_millis(20));
                }
                done
            })
        };
        let (stubborn_ended, polite_ended) = (reaped(&mut stubborn), reaped(&mut polite));
        let spared_runs = matches!(spared.try_wait(), Ok(None));
        let _ = spared.kill();
        let _ = spared.wait();
        assert!(found >= 2, "found {found}");
        assert!(stubborn_ended, "a process that ignores SIGTERM outlived the grace");
        assert!(polite_ended);
        assert!(spared_runs, "another run's process was ended");
    }
}
