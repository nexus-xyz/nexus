//! Who asked to open a link: the command that ran the browser shim, found from the shim's process id ([`resolve`]).
//!
//! Each command of the shared terminal and each of the person's shells leads a Linux session of its own (`setsid`),
//! and every process it starts stays in that session unless it starts one of its own. So the shim's session, or the
//! session of one of its parents, names the command. Only that is proof of who ran it: a process can set
//! `NEXUS_SESSION_ID` to anything, so that variable alone names a session at the agent's level, never the person's.

/// Who ran the command that asked to open a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// A command the person wrote, in session `thread`'s terminal, or the person's own shell of that session.
    Person { thread: String },
    /// A command an agent wrote, or one that only says it belongs to session `thread`.
    Agent { thread: String },
    /// No session that this host knows.
    Unknown,
}

/// One process, as `/proc/<pid>/stat` gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    /// The id of the session it is in: its leader's process id.
    pub session: u32,
}

/// What leads a Linux session: a command of session `thread`'s terminal, or a shell of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leads {
    pub thread: String,
    /// The person wrote the command, or the shell is the person's.
    pub person: bool,
}

/// How many parents [`chain_of`] reads at most.
pub const MAX_DEPTH: usize = 64;

/// The variable that names a session in its agent's and its commands' environment.
pub const SESSION_VAR: &str = "NEXUS_SESSION_ID";

/// The caller of a process whose parents are `chain`, the process first. `leads` names what leads a Linux session, and
/// `said` is the session that the process's environment names.
pub fn resolve(chain: &[Process], leads: impl Fn(u32) -> Option<Leads>, said: Option<&str>) -> Caller {
    for process in chain {
        if let Some(Leads { thread, person }) = leads(process.session) {
            return match person {
                true => Caller::Person { thread },
                false => Caller::Agent { thread },
            };
        }
    }
    match said.map(str::trim).filter(|thread| !thread.is_empty()) {
        Some(thread) => Caller::Agent {
            thread: thread.to_owned(),
        },
        None => Caller::Unknown,
    }
}

/// A `/proc/<pid>/stat` line as a [`Process`]. The command's name, in parentheses, may hold spaces and parentheses, so
/// the fields are counted after its last closing parenthesis.
pub fn parse_stat(pid: u32, stat: &str) -> Option<Process> {
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    Some(Process {
        pid,
        parent: fields.get(1)?.parse().ok()?,
        session: fields.get(3)?.parse().ok()?,
    })
}

/// The value of [`SESSION_VAR`] in a `/proc/<pid>/environ` text.
pub fn said_in(environ: &[u8]) -> Option<String> {
    let prefix = format!("{SESSION_VAR}=");
    environ
        .split(|byte| *byte == 0)
        .find_map(|entry| entry.strip_prefix(prefix.as_bytes()))
        .and_then(|value| std::str::from_utf8(value).ok())
        .map(str::to_owned)
}

/// Process `pid` and its parents, at most [`MAX_DEPTH`], up to the first that cannot be read or the system's first.
/// Empty where there is no `/proc`.
pub fn chain_of(pid: u32) -> Vec<Process> {
    let mut chain = Vec::new();
    let mut next = pid;
    while next > 1 && chain.len() < MAX_DEPTH {
        let Some(process) = std::fs::read_to_string(format!("/proc/{next}/stat"))
            .ok()
            .and_then(|stat| parse_stat(next, &stat))
        else {
            break;
        };
        if chain.iter().any(|seen: &Process| seen.pid == process.parent) {
            break;
        }
        next = process.parent;
        chain.push(process);
    }
    chain
}

/// The session that process `pid`'s environment names ([`SESSION_VAR`]).
pub fn said_by(pid: u32) -> Option<String> {
    said_in(&std::fs::read(format!("/proc/{pid}/environ")).ok()?)
}

/// The name of process `pid`'s program, as the kernel keeps it (`/proc/<pid>/comm`). Never its arguments: they may
/// hold a secret.
pub fn program_of(pid: u32) -> Option<String> {
    let name = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.chars().filter(|ch| !ch.is_control()).take(64).collect())
}

#[cfg(test)]
#[path = "caller_tests.rs"]
mod tests;
