//! A cloud machine's dev servers that someone previews: a command the agent started with `keep_running`, while a
//! connection to a port it listens on is open. A preview link reaches the server through such a connection (the app's
//! port forward or Gateway's preview), and a dev server's page keeps one open for its live reload while it shows. The
//! machine's keep-awake counts each such server as work ([`crate::lease::Work::Preview`]), under the person's
//! `previews` setting. Under those settings a server nobody previews does not hold the machine ([`super::running`]).
//!
//! The ports come from Linux's `/proc`: the sockets of the processes in the command's session (its terminal's
//! processes) that listen, and the connections open on those ports. A connection seen within [`SEEN_FOR`] counts, so a
//! page between two requests still holds the machine. Where there is no `/proc`, nothing is previewed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::lease::{Claim, Work};
use crate::running_work::Serving;

/// How long after the last connection seen a preview still counts as open.
pub const SEEN_FOR: Duration = Duration::from_secs(5 * 60);

const LISTEN: &str = "0A";
const ESTABLISHED: &str = "01";

/// One row of `/proc/net/tcp` or `/proc/net/tcp6`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Row {
    port: u16,
    listens: bool,
    open: bool,
    inode: u64,
}

/// The rows of a `/proc/net/tcp` text, its header left out.
fn rows(text: &str) -> Vec<Row> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let port = fields.get(1)?.rsplit_once(':')?.1;
            let state = *fields.get(3)?;
            Some(Row {
                port: u16::from_str_radix(port, 16).ok()?,
                listens: state == LISTEN,
                open: state == ESTABLISHED,
                inode: fields.get(9)?.parse().ok()?,
            })
        })
        .collect()
}

/// The session id in a `/proc/<pid>/stat` text: the fourth field after the command's name.
fn session_of(stat: &str) -> Option<u32> {
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(3)?.parse().ok()
}

/// The socket inodes open in process `pid`'s file descriptors under `proc`.
fn sockets(proc: &Path, pid: &str) -> Vec<u64> {
    let Ok(fds) = std::fs::read_dir(proc.join(pid).join("fd")) else {
        return Vec::new();
    };
    fds.filter_map(Result::ok)
        .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        .filter_map(|target| {
            let target = target.to_string_lossy().into_owned();
            target.strip_prefix("socket:[")?.strip_suffix(']')?.parse().ok()
        })
        .collect()
}

/// For each session leader in `leaders`, the ports its session's processes listen on that have a connection open now,
/// read from `proc` (`/proc`).
fn connected_ports(proc: &Path, leaders: &HashSet<u32>) -> HashMap<u32, Vec<u16>> {
    let mut inodes: HashMap<u64, u32> = HashMap::new();
    for entry in std::fs::read_dir(proc).into_iter().flatten().filter_map(Result::ok) {
        let pid = entry.file_name().to_string_lossy().into_owned();
        if !pid.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let leader = std::fs::read_to_string(entry.path().join("stat"))
            .ok()
            .and_then(|stat| session_of(&stat))
            .filter(|session| leaders.contains(session));
        if let Some(leader) = leader {
            inodes.extend(sockets(proc, &pid).into_iter().map(|inode| (inode, leader)));
        }
    }
    if inodes.is_empty() {
        return HashMap::new();
    }
    let rows: Vec<Row> = ["net/tcp", "net/tcp6"]
        .iter()
        .filter_map(|file| std::fs::read_to_string(proc.join(file)).ok())
        .flat_map(|text| rows(&text))
        .collect();
    let open: HashSet<u16> = rows.iter().filter(|row| row.open).map(|row| row.port).collect();
    let mut ports: HashMap<u32, Vec<u16>> = HashMap::new();
    for row in rows.iter().filter(|row| row.listens && open.contains(&row.port)) {
        if let Some(leader) = inodes.get(&row.inode) {
            let ports = ports.entry(*leader).or_default();
            if !ports.contains(&row.port) {
                ports.push(row.port);
            }
        }
    }
    ports
}

/// The machine's previewed servers, with when a connection to each was last seen.
#[derive(Debug)]
pub(crate) struct Previews {
    proc: PathBuf,
    seen: Mutex<HashMap<(u32, u16), Instant>>,
}

impl Previews {
    pub(crate) fn reading(proc: &Path) -> Previews {
        Previews {
            proc: proc.to_path_buf(),
            seen: Mutex::default(),
        }
    }

    /// The claims of the `servers` someone previews now, or did within [`SEEN_FOR`].
    pub(crate) fn claims(&self, servers: &[Serving]) -> Vec<Claim> {
        if servers.is_empty() {
            return Vec::new();
        }
        let leaders: HashSet<u32> = servers.iter().map(|server| server.pid).collect();
        let connected = connected_ports(&self.proc, &leaders);
        let now = Instant::now();
        let mut seen = self.seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for (leader, ports) in &connected {
            for port in ports {
                seen.insert((*leader, *port), now);
            }
        }
        seen.retain(|(leader, _), at| leaders.contains(leader) && now.duration_since(*at) < SEEN_FOR);
        let mut claims = Vec::new();
        for server in servers {
            let mut ports: Vec<u16> = seen
                .keys()
                .filter(|(leader, _)| *leader == server.pid)
                .map(|(_, port)| *port)
                .collect();
            ports.sort_unstable();
            if let Some(port) = ports.first() {
                let mut claim = Claim::new(&server.thread, Work::Preview);
                claim.title = format!("{} on port {port}", server.title);
                claim.since = server.started_at;
                claims.push(claim);
            }
        }
        claims
    }
}

impl Default for Previews {
    fn default() -> Previews {
        Previews::reading(Path::new("/proc"))
    }
}

// The tests build a `/proc` of their own with Unix symbolic links.
#[cfg(all(test, unix))]
#[path = "previews_tests.rs"]
mod tests;
