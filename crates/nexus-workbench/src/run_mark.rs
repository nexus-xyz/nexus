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

/// How long a sweep goes on after the grace. A process that keeps starting others, or one that no signal ends, must not
/// hold what waits for the sweep, such as the report of a crash.
#[cfg(unix)]
const LAST_LOOKS: Duration = Duration::from_secs(1);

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

/// This process's part of every mark it hands out, the same for its whole life: `i<pid>-<start time>`, which names
/// this process and no other ([`nexus_process_tree::start_time`]). On Linux `-<pid namespace>` follows, because a pid
/// says nothing outside its namespace: a Nexus on the computer sees the agents of one in a container, but not their
/// owner. Where the start time cannot be read (Windows), a
/// random `u<pid>-<id>` that [`owner`] never reads, so no sweep ever takes it for a dead owner.
pub fn instance() -> &'static str {
    static INSTANCE: OnceLock<String> = OnceLock::new();
    INSTANCE.get_or_init(|| {
        let pid = std::process::id();
        match nexus_process_tree::start_time(pid) {
            Some(start) => match nexus_process_tree::pid_namespace() {
                Some(namespace) => format!("i{pid}-{start}-{namespace}"),
                None => format!("i{pid}-{start}"),
            },
            None => format!("u{pid}-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]),
        }
    })
}

/// The process that handed out `mark`, as its pid and start time. None for a mark it cannot read: another format, an
/// owner whose start time was unknown, or one in another pid namespace. An older version's mark names no namespace.
pub fn owner(mark: &str) -> Option<(u32, u64)> {
    let (instance, _run) = mark.split_once('.')?;
    let (pid, rest) = instance.strip_prefix('i')?.split_once('-')?;
    let start = match rest.split_once('-') {
        Some((start, namespace)) => {
            (nexus_process_tree::pid_namespace()? == namespace.parse::<u64>().ok()?).then_some(start)?
        }
        None => rest,
    };
    Some((pid.parse().ok()?, start.parse().ok()?))
}

/// Whether the process that handed out `mark` has ended: no process runs with its pid and start time. A mark whose
/// owner cannot be read is never taken for ended.
pub fn owner_ended(mark: &str) -> bool {
    owner(mark).is_some_and(|(pid, start)| nexus_process_tree::start_time(pid) != Some(start))
}

/// Ends, on a thread of its own, every process of a run whose owner has ended: what an app, a service or a host that
/// crashed, or was killed, left running. Runs of a living owner are never touched, so a dev build, a release build and
/// a CLI host can run side by side. Call it once as a host starts. Desktop does not call it when it runs the sessions
/// itself, so processes that left their group can outlive a Desktop crash until a host next starts.
pub fn end_orphaned_runs_in_background() {
    #[cfg(unix)]
    let sweep = std::thread::spawn(|| {
        let ended = end_orphaned_runs(LEFTOVER_GRACE);
        if ended > 0 {
            eprintln!("nexus-workbench: ended {ended} process(es) that runs of an ended owner left behind");
        }
    });
    #[cfg(unix)]
    {
        *SWEEP.lock().unwrap_or_else(|p| p.into_inner()) = Some(sweep);
    }
}

#[cfg(unix)]
static SWEEP: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(None);

/// Waits until [`end_orphaned_runs_in_background`] has ended what it found: after that, no agent of an ended owner reads
/// or writes any more. Blocks for up to its grace and [`LAST_LOOKS`].
pub(crate) fn wait_for_sweep() {
    #[cfg(unix)]
    if let Some(sweep) = SWEEP.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = sweep.join();
    }
}

/// [`end_orphaned_runs_in_background`] on this thread, with its grace: how many processes it found.
#[cfg(unix)]
pub fn end_orphaned_runs(grace: Duration) -> usize {
    end_orphaned_runs_of(grace, |_| true)
}

/// [`end_orphaned_runs`] for the marks `wanted` accepts. A test sweeps only its own: the sweep reaches the whole
/// machine, and other tests' fixtures with it.
#[cfg(unix)]
fn end_orphaned_runs_of(grace: Duration, wanted: impl Fn(&str) -> bool) -> usize {
    end_where(RUN_VAR, |mark| wanted(mark) && owner_ended(mark), Some(grace))
}

/// Ends, on a thread of its own, every process that still carries `mark`: SIGTERM, then SIGKILL after
/// [`LEFTOVER_GRACE`]. Call it after the harness was reaped. Nothing on Windows, where a Job Object holds the tree.
pub fn end_run(mark: RunMark) {
    #[cfg(unix)]
    std::thread::spawn(move || end_run_blocking(mark));
    #[cfg(not(unix))]
    let _ = mark;
}

#[cfg(unix)]
pub(crate) fn end_run_blocking(mark: RunMark) {
    let ended = end_marked(RUN_VAR, mark.as_str(), Some(LEFTOVER_GRACE));
    if ended > 0 {
        eprintln!("nexus-workbench: ended {ended} process(es) that run {mark} left behind");
    }
}

/// Whether a process of the run is still there.
#[cfg(unix)]
pub(crate) fn is_left(mark: &RunMark) -> bool {
    !nexus_process_tree::with_env(RUN_VAR, |found| found == mark.as_str()).is_empty()
}

/// Ends every process whose environment sets `var` to `value`, wherever its process group or session is, and returns
/// how many it found. It looks again until none is left: one of them can start another after a look. With a grace,
/// each gets SIGTERM first, and SIGKILL only if it still runs when the grace is over; without one, SIGKILL at once.
/// Before each signal the mark is read again, so a pid the system gave to another process meanwhile is never
/// signalled. Blocks for up to the grace and [`LAST_LOOKS`], and for one more look.
#[cfg(unix)]
pub fn end_marked(var: &str, value: &str, grace: Option<Duration>) -> usize {
    end_where(var, |found| found == value, grace)
}

/// [`end_marked`] for every value of `var` that `wanted` accepts.
#[cfg(unix)]
fn end_where(var: &str, wanted: impl Fn(&str) -> bool, grace: Option<Duration>) -> usize {
    use nix::sys::signal::Signal;
    let marked = |pid: &u32| nexus_process_tree::env_value(*pid, var).is_some_and(|value| wanted(&value));
    let signal = |pid: u32, signal: Signal| {
        if let Ok(pid) = i32::try_from(pid) {
            let _ = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), signal);
        }
    };
    sweep(|| nexus_process_tree::with_env(var, &wanted), marked, signal, grace)
}

/// The rounds of [`end_where`]: `look` finds the processes, `marked` reads the mark of one again, `signal` sends.
#[cfg(unix)]
fn sweep(
    look: impl Fn() -> Vec<u32>,
    marked: impl Fn(&u32) -> bool,
    signal: impl Fn(u32, nix::sys::signal::Signal),
    grace: Option<Duration>,
) -> usize {
    use nix::sys::signal::Signal;
    let grace_ends = std::time::Instant::now() + grace.unwrap_or_default();
    let mut ended = std::collections::HashSet::new();
    loop {
        let found = look();
        if found.is_empty() {
            break;
        }
        let each = |with: Signal| found.iter().copied().filter(&marked).for_each(|pid| signal(pid, with));
        if grace.is_some() {
            each(Signal::SIGTERM);
            while found.iter().any(&marked) && std::time::Instant::now() < grace_ends {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        each(Signal::SIGKILL);
        ended.extend(found);
        if std::time::Instant::now() >= grace_ends + LAST_LOOKS {
            break;
        }
        // A killed process can still show for a moment.
        std::thread::sleep(Duration::from_millis(10));
    }
    ended.len()
}

#[cfg(test)]
#[path = "run_mark_tests.rs"]
mod tests;
