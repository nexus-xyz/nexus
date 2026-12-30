//! The processes whose environment carries a variable, on each platform.

use std::time::{Duration, Instant};

/// How long one look, at one process or at all, waits for processes that are just starting their program.
const STARTING: Duration = Duration::from_millis(500);

/// The processes of this user whose environment sets `var` to a value `wanted` accepts. Never this process. Processes
/// of other users, and processes that ended while being read, are left out. Empty on a platform without a reader.
pub fn with_env(var: &str, wanted: impl Fn(&str) -> bool) -> Vec<u32> {
    let own = std::process::id();
    let deadline = Instant::now() + STARTING;
    pids()
        .into_iter()
        .filter(|pid| *pid != own)
        .filter(|pid| {
            environ(*pid, deadline).is_some_and(|environ| value_of(&environ, var).is_some_and(|value| wanted(&value)))
        })
        .collect()
}

/// Whether `pid` still runs with `var=value` in its environment: checked again right before a signal, so a pid the
/// system gave to another process since [`with_env`] is never signalled.
pub fn has_env(pid: u32, var: &str, value: &str) -> bool {
    env_value(pid, var).as_deref() == Some(value)
}

/// The value of `var` in the environment `pid` started with. None when it is not set, or the process is gone or
/// belongs to another user.
pub fn env_value(pid: u32, var: &str) -> Option<String> {
    environ(pid, Instant::now() + STARTING).and_then(|environ| value_of(&environ, var))
}

/// The value of `var` in a block of `NAME=value` entries, each ended by a NUL.
pub(crate) fn value_of(environ: &[u8], var: &str) -> Option<String> {
    environ
        .split(|byte| *byte == 0)
        .find_map(|entry| entry.strip_prefix(var.as_bytes())?.strip_prefix(b"="))
        .map(|value| String::from_utf8_lossy(value).into_owned())
}

#[cfg(target_os = "linux")]
fn pids() -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

/// A process that starts a program reads as one with no environment until the kernel has put it in place. The parent
/// can go on, and end, before that. So an empty read waits for such a process, or a look right after misses it.
/// A moment earlier still, the process shows its parent's environment. The processes of a run get the mark from their
/// parent, so that read finds them too.
#[cfg(target_os = "linux")]
fn environ(pid: u32, deadline: Instant) -> Option<Vec<u8>> {
    loop {
        let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
        if !environ.is_empty() || !starting(pid) || Instant::now() >= deadline {
            return Some(environ);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Whether `pid`, whose environment just read as empty, is not known to have none.
#[cfg(target_os = "linux")]
fn starting(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| parse_starting(&stat) == Some(true))
}

/// Reads a `/proc/<pid>/stat` line: the state is field 3, the kernel's flags field 9, the address of its code field
/// 26, and the environment is between the addresses in fields 50 and 51. A zombie, a process that ends and a kernel
/// thread start nothing. A process with an empty environment has the same address twice, but so has one that is
/// starting, for a moment. The kernel sets the address of the code after the environment, so only that tells them
/// apart. The size of its memory does not: it reads as 0 for a moment of a start.
#[cfg(any(test, target_os = "linux"))]
fn parse_starting(stat: &str) -> Option<bool> {
    /// `PF_EXITING` and `PF_KTHREAD` of the kernel's `include/linux/sched.h`.
    const ENDS_OR_KERNEL: u64 = 0x4 | 0x0020_0000;
    let fields: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    let number = |field: usize| fields.get(field - 3)?.parse::<u64>().ok();
    let (flags, code, start, end) = (number(9)?, number(26)?, number(50)?, number(51)?);
    let ended = matches!(*fields.first()?, "Z" | "X") || flags & ENDS_OR_KERNEL != 0;
    Some(!ended && (code == 0 || start != end))
}

#[cfg(target_os = "macos")]
fn pids() -> Vec<u32> {
    crate::macos::pids()
}

#[cfg(target_os = "macos")]
fn environ(pid: u32, _deadline: Instant) -> Option<Vec<u8>> {
    crate::macos::environ(pid)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn pids() -> Vec<u32> {
    Vec::new()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn environ(_pid: u32, _deadline: Instant) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_found_by_its_whole_name_only() {
        let environ = b"NEXUS_RUNNER=x\0NEXUS_RUN=a.1\0HOME=/h\0";
        assert_eq!(value_of(environ, "NEXUS_RUN").as_deref(), Some("a.1"));
        assert_eq!(value_of(environ, "NEXUS_RUNNER").as_deref(), Some("x"));
        assert_eq!(value_of(environ, "NEXUS"), None);
        assert_eq!(value_of(b"", "NEXUS_RUN"), None);
        assert_eq!(value_of(b"NEXUS_RUN=\0", "NEXUS_RUN").as_deref(), Some(""));
    }

    #[test]
    fn tells_a_process_that_starts_from_one_with_no_environment() {
        let stat = |state: &str, flags: u64, code: u64, start: u64, end: u64| {
            let mut fields = vec!["0".to_owned(); 50];
            (fields[0], fields[6], fields[23]) = (state.to_owned(), flags.to_string(), code.to_string());
            (fields[47], fields[48]) = (start.to_string(), end.to_string());
            format!("42 (a (b) c) {}", fields.join(" "))
        };
        assert_eq!(parse_starting(&stat("R", 0x0040_0000, 0, 0, 0)), Some(true));
        assert_eq!(parse_starting(&stat("R", 0x0040_0000, 0, 700, 700)), Some(true));
        assert_eq!(parse_starting(&stat("R", 0x0040_0000, 100, 700, 900)), Some(true));
        assert_eq!(parse_starting(&stat("S", 0x0040_0000, 100, 700, 700)), Some(false));
        assert_eq!(parse_starting(&stat("Z", 0x0040_000c, 0, 0, 0)), Some(false));
        assert_eq!(parse_starting(&stat("R", 0x0040_0004, 0, 0, 0)), Some(false));
        assert_eq!(parse_starting(&stat("I", 0x0020_8040, 0, 0, 0)), Some(false));
        // Read from a process as it started: the size of its memory, field 23, is 0.
        let starts = "928219 (sleep) R 925270 617752 617743 0 -1 4194304 3 0 0 0 0 0 0 0 20 0 1 0 1066376 0 0 \
                      18446744073709551615 0 0 0 0 0 0 0 0 0 0 0 0 17 1 0 0 0 0 0 0 0 0 140734176975745 0 0 0 0";
        assert_eq!(parse_starting(starts), Some(true));
        assert_eq!(parse_starting("42 (sh) R 1"), None);
    }

    /// The parent goes on, and can end, while the child still starts its program. As in a run, the parent carries the
    /// mark too, so this test runs itself again with the mark. Without the wait, some of these looks find nothing.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_child_shows_its_mark_from_the_moment_its_parent_goes_on() {
        const VAR: &str = "NEXUS_PROCESS_TREE_STARTS";
        const NAME: &str = "a_child_shows_its_mark_from_the_moment_its_parent_goes_on";
        // Test stand-ins, never shipped: they need no console rule.
        #[allow(clippy::disallowed_methods)]
        let command = |program: &std::path::Path| std::process::Command::new(program);
        if std::env::var_os(VAR).is_none() {
            let own = std::env::current_exe().unwrap_or_else(|e| panic!("this test: {e}"));
            let run = command(&own).args([NAME, "--nocapture"]).env(VAR, "run").output();
            let run = run.unwrap_or_else(|e| panic!("this test: {e}"));
            let said = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
            assert!(run.status.success() && said.contains("looked at 400"), "{said}");
            return;
        }
        let mut missed = Vec::new();
        for _ in 0..400 {
            let child = command("sleep".as_ref()).arg("30").spawn();
            let mut child = child.unwrap_or_else(|e| panic!("sleep: {e}"));
            if !has_env(child.id(), VAR, "run") {
                let read = |file: &str| std::fs::read(format!("/proc/{}/{file}", child.id()));
                let environ = read("environ").map(|environ| environ.len());
                let stat = read("stat").map(|stat| String::from_utf8_lossy(&stat).into_owned());
                missed.push(format!("a moment later: environ {environ:?}, stat {stat:?}"));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        println!("looked at 400");
        assert!(missed.is_empty(), "missed {}: {missed:#?}", missed.len());
    }

    /// A process with an empty environment, and one that cannot be read, are strangers, and a look does not wait.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_with_no_environment_is_never_found() {
        // A test stand-in, never shipped: it needs no console rule.
        #[allow(clippy::disallowed_methods)]
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .env_clear()
            .spawn()
            .unwrap_or_else(|e| panic!("sleep: {e}"));
        let until = Instant::now() + Duration::from_secs(20);
        while starting(child.id()) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        let still_starting = starting(child.id());
        let environ = environ(child.id(), until);
        let found = with_env("NEXUS_PROCESS_TREE_TEST", |_| true).contains(&child.id());
        let _ = child.kill();
        let _ = child.wait();
        assert!(!still_starting, "it counts as one that is starting");
        assert_eq!(environ, Some(Vec::new()));
        assert!(!found);
        assert_eq!(env_value(child.id(), "NEXUS_PROCESS_TREE_TEST"), None);
    }

    /// A child started with a mark is found by it, and this process never is.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn finds_a_child_by_its_mark_and_never_itself() {
        let mark = format!("test-{}-{:?}", std::process::id(), std::time::SystemTime::now());
        // A test stand-in, never shipped: it needs no console rule.
        #[allow(clippy::disallowed_methods)]
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .env("NEXUS_PROCESS_TREE_TEST", &mark)
            .spawn()
            .unwrap_or_else(|e| panic!("sleep: {e}"));
        // Until it starts its program, it shows this process's environment, which has no mark.
        let until = Instant::now() + Duration::from_secs(20);
        while env_value(child.id(), "NEXUS_PROCESS_TREE_TEST").is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        let found = with_env("NEXUS_PROCESS_TREE_TEST", |value| value == mark);
        let marked = has_env(child.id(), "NEXUS_PROCESS_TREE_TEST", &mark);
        let other = has_env(child.id(), "NEXUS_PROCESS_TREE_TEST", "another");
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(found, vec![child.id()]);
        assert!(marked);
        assert!(!other);
    }
}
