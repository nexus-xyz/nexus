//! Which programs the system ended because the machine ran out of memory.
//!
//! The kernel counts them ([`crate::cloud::oom_kills`]) and writes a line for each in its log:
//! `Out of memory: Killed process 4242 (cc1plus) total-vm:...`. Only the program's name is read from it. The kernel keeps
//! 15 characters of it and no arguments. Any program can choose its own name, so it is made plain here before anybody
//! reads it.
//!
//! On a cloud machine the sessions hear of it at once ([`watch`]), and the heartbeat has the names beside the count.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use nexus_workbench::Workbench;
use nexus_workbench::process::async_command;

use crate::cloud::{Sources, oom_kills};

/// How often [`watch`] reads the kernel's count: one small file.
const LOOK: Duration = Duration::from_secs(2);
/// How long after a rise [`watch`] reads the log: a parallel build can lose several programs one after the other.
const SETTLE: Duration = Duration::from_secs(3);
/// The shortest time between two notes to the sessions. What the system ends meanwhile is in the next one.
const APART: Duration = Duration::from_secs(60);
/// The most names a heartbeat has.
const REPORTED: usize = 5;
/// The most characters of a name: the kernel keeps 15.
const NAME: usize = 16;
/// How long the log's reader may take.
const READS: Duration = Duration::from_secs(10);

/// Where the kernel's log is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelLog {
    /// This machine's own, as `dmesg` prints it.
    System,
    /// A file with the same lines, for tests.
    File(PathBuf),
}

impl KernelLog {
    /// The log's text. Empty when it cannot be read: the count still says that it happened.
    async fn read(&self) -> String {
        match self {
            KernelLog::File(path) => std::fs::read_to_string(path).unwrap_or_default(),
            // Most systems show the log to root only, and a cloud machine's person may use `sudo` with no password.
            KernelLog::System => match dmesg(&["dmesg"]).await {
                Some(text) => text,
                None => dmesg(&["sudo", "-n", "dmesg"]).await.unwrap_or_default(),
            },
        }
    }
}

/// What `command` prints. None: it is not there, was refused, or took too long.
async fn dmesg(command: &[&str]) -> Option<String> {
    let (program, args) = command.split_first()?;
    let mut command = async_command(program);
    command.args(args).stdin(std::process::Stdio::null()).kill_on_drop(true);
    let output = tokio::time::timeout(READS, command.output()).await.ok()?.ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The names in the kernel's log, oldest first.
fn programs_in(log: &str) -> Vec<String> {
    log.lines().filter_map(program_in).collect()
}

fn program_in(line: &str) -> Option<String> {
    // Its own group's limit (`Memory cgroup out of memory`) or the whole machine's.
    let (before, killed) = line.split_once("Killed process ")?;
    if !before.to_ascii_lowercase().contains("out of memory") {
        return None;
    }
    let (_, named) = killed.split_once(" (")?;
    // A name can have a bracket too. What follows it is the kernel's own.
    let (name, _) = named.split_once(") total-vm").or_else(|| named.rsplit_once(')'))?;
    let plain = |c: char| {
        if c.is_ascii_alphanumeric() || "._+-:@/ ".contains(c) {
            c
        } else {
            '_'
        }
    };
    let name: String = name.trim().chars().take(NAME).map(plain).collect();
    (!name.is_empty()).then_some(name)
}

/// The names of the last `ended` programs that the system ended, oldest first.
async fn last_programs(log: &KernelLog, ended: u64) -> Vec<String> {
    if ended == 0 {
        return Vec::new();
    }
    let mut programs = programs_in(&log.read().await);
    let ended = usize::try_from(ended).unwrap_or(usize::MAX);
    programs.split_off(programs.len().saturating_sub(ended))
}

/// The names for the heartbeat, beside the count `oom_kills` since the machine booted: the last few, oldest first.
pub(crate) async fn reported(log: &KernelLog, oom_kills: u64) -> Vec<String> {
    last_programs(log, oom_kills.min(REPORTED as u64)).await
}

/// Tells the sessions of a cloud machine about each program that the system ends from now on, until the host stops. A
/// person's own server also runs what is not Nexus's, so its sessions hear nothing.
pub(crate) async fn watch(workbench: Workbench, sources: Sources) {
    let count = || oom_kills(&sources.memory_events, &sources.vmstat);
    let mut told = count();
    let mut last: Option<Instant> = None;
    loop {
        tokio::time::sleep(LOOK).await;
        let now = count();
        // The machine booted again under the host: it counts from zero.
        told = told.min(now);
        if now == told || last.is_some_and(|last| last.elapsed() < APART) {
            continue;
        }
        tokio::time::sleep(SETTLE).await;
        let now = count().max(now);
        if crate::cloud::CloudFile::load(&sources.cloud).is_some() {
            let ended = now - told;
            let programs = last_programs(&sources.kernel_log, ended).await;
            eprintln!("nexus-host: the machine ran out of memory: the system ended {ended} programs: {programs:?}");
            nexus_workbench::out_of_memory::tell(&workbench, &programs, ended);
        }
        told = now;
        last = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
[ 10.1] cc1plus invoked oom-killer: gfp_mask=0x140cca(GFP_HIGHUSER_MOVABLE), order=0, oom_score_adj=200
[ 10.2] oom-kill:constraint=CONSTRAINT_NONE,nodemask=(null),task=cc1plus,pid=4242,uid=1000
[ 10.3] Out of memory: Killed process 4242 (cc1plus) total-vm:812kB, anon-rss:700kB, file-rss:0kB, UID:1000 oom_score_adj:200
[ 10.4] oom_reaper: reaped process 4242 (cc1plus), now anon-rss:0kB
[ 55.0] Memory cgroup out of memory: Killed process 4300 (Web (Content)) total-vm:9kB, anon-rss:7kB
[ 60.0] audit: Killed process 1 (not-this)
[ 71.0] Out of memory: Killed process 4400 (`rm`\u{1b}[31m) total-vm:9kB, anon-rss:7kB
";

    #[test]
    fn only_the_names_are_read_and_they_are_plain() {
        assert_eq!(programs_in(LOG), ["cc1plus", "Web _Content_", "_rm___31m"]);
        assert_eq!(
            program_in("Out of memory: Killed process 7 (node)"),
            Some("node".into())
        );
        assert_eq!(program_in("Out of memory: Killed process 7 () total-vm:1kB"), None);
        let long = format!("Out of memory: Killed process 7 ({}) total-vm:1kB", "x".repeat(200));
        assert_eq!(program_in(&long).map(|name| name.len()), Some(NAME));
    }

    #[tokio::test]
    async fn the_last_ones_are_reported() {
        let dir = tempfile::tempdir().expect("folder");
        let path = dir.path().join("kernel.log");
        let log = KernelLog::File(path.clone());
        assert!(reported(&log, 2).await.is_empty(), "no log: the count goes alone");
        std::fs::write(&path, LOG).expect("log");
        assert!(reported(&log, 0).await.is_empty());
        assert_eq!(reported(&log, 1).await, ["_rm___31m"]);
        assert_eq!(reported(&log, 9).await.len(), 3);
        std::fs::write(&path, LOG.repeat(4)).expect("log");
        assert_eq!(reported(&log, 12).await.len(), REPORTED);
    }
}
