//! The shells of one session, as the core protocol's terminals (docs/protocol, "Workspace"). A shell of another
//! session, or of a project, is not here.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_protocol::terminals::{Terminal, TerminalDriver, TerminalKind, TerminalState};
use nexus_protocol::wire::Bytes;
use tokio::sync::watch;

use super::pty::{Pty, State};
use super::{Limits, OpenArgs, Shells};
use crate::turn_results::wire_time;

/// The longest title of a shell.
const TITLE: usize = 200;
/// A shell that an app follows is in use, also when it prints nothing ([`Limits::orphan`]).
const IN_USE: Duration = Duration::from_secs(60);

/// Why a shell did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The session has no such shell.
    Gone,
    /// The session has too many open.
    Full,
    /// It ended.
    Ended,
    /// Its state does not allow this. The person reads why.
    State(String),
    /// The command or the title is no good.
    Argument(String),
    Failed(String),
}

impl From<String> for Refusal {
    fn from(reason: String) -> Self {
        Refusal::Failed(reason)
    }
}

type Result<T> = std::result::Result<T, Refusal>;

fn state(state: &State) -> TerminalState {
    match state.exit_code {
        _ if !state.exited => TerminalState::Running,
        _ if state.signal => TerminalState::Interrupted,
        Some(0) => TerminalState::Completed,
        _ => TerminalState::Failed,
    }
}

/// None when a signal ended it.
fn exit_code(state: &State) -> Option<i32> {
    let code = state.exit_code.filter(|_| state.exited && !state.signal)?;
    // Windows has codes past the largest `i32`, and shows them as negative ones.
    Some(code.cast_signed())
}

/// On Linux it reads every process of the computer: call it off the async threads.
fn terminal(id: &str, pty: &Pty) -> Terminal {
    // Before the state, which it locks too.
    let busy = pty.busy();
    let now = pty.state();
    Terminal {
        id: id.to_owned(),
        kind: TerminalKind::Shell,
        title: now.title.clone(),
        state: state(&now),
        cols: now.size.0,
        rows: now.size.1,
        driver: TerminalDriver::Person,
        private: false,
        head: Bytes(now.output.end()),
        created_at: wire_time(pty.created_at),
        exit_code: exit_code(&now),
        command: pty.command.clone(),
        reason: None,
        folder: Some(pty.folder.to_string_lossy().into_owned()),
        background: false,
        stopping: false,
        shared: false,
        record: false,
        bypass: None,
        bypass_code: None,
        agent_inputs: 0,
        // Never a guess: an app offers to close an idle one. On Windows a shell with no child process can still run a
        // loop or a copy of its own.
        idle: (cfg!(unix) && !now.exited).then_some(!busy),
        started_at: Some(wire_time(pty.created_at)),
        ended_at: now.ended_at.map(wire_time),
    }
}

/// What a shell did after a cursor.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// `at` is the cursor of the first byte. `truncated`: some before it are no longer kept.
    Output {
        at: u64,
        bytes: Vec<u8>,
        truncated: bool,
    },
    /// It ended, or the person closed it.
    Exit(Option<i32>),
    Nothing,
}

/// One app that follows a shell.
pub struct Follow {
    pty: Arc<Pty>,
    changed: watch::Receiver<u64>,
}

impl Follow {
    /// The cursor after the shell's last byte.
    pub fn head(&self) -> u64 {
        self.pty.state().output.end()
    }

    /// At most `most` bytes after cursor `after`, or the end once there are none.
    pub fn next(&mut self, after: u64, most: usize) -> Next {
        self.changed.borrow_and_update();
        let mut state = self.pty.state();
        state.used = Instant::now();
        if state.closed {
            return Next::Exit(None);
        }
        let slice = state.output.read(after, most.max(1));
        if !slice.bytes.is_empty() {
            return Next::Output {
                at: slice.next - slice.bytes.len() as u64,
                bytes: slice.bytes,
                truncated: slice.truncated,
            };
        }
        match state.exited {
            true => Next::Exit(exit_code(&state)),
            false => Next::Nothing,
        }
    }

    /// Until the shell did something since [`Follow::next`], or for a while.
    pub async fn moved(&mut self) {
        let _ = tokio::time::timeout(IN_USE, self.changed.changed()).await;
    }
}

impl Shells {
    pub fn limits(&self) -> Limits {
        self.limits
    }

    fn in_session(&self, session: &str, id: &str) -> Result<Arc<Pty>> {
        let pty = self.get(id).map_err(|_| Refusal::Gone)?;
        match pty.session.as_deref() == Some(session) {
            true => Ok(pty),
            false => Err(Refusal::Gone),
        }
    }

    fn running(&self, session: &str, id: &str) -> Result<Arc<Pty>> {
        let pty = self.in_session(session, id)?;
        match pty.state().exited {
            true => Err(Refusal::Ended),
            false => Ok(pty.clone()),
        }
    }

    fn all_in(&self, session: &str) -> Vec<(String, Arc<Pty>)> {
        let Ok(open) = self.open.lock() else {
            return Vec::new();
        };
        let mine = open.iter().filter(|(_, pty)| pty.session.as_deref() == Some(session));
        let mut mine: Vec<_> = mine.map(|(id, pty)| (id.clone(), pty.clone())).collect();
        mine.sort_by(|(id, pty), (other_id, other)| (pty.created_at, id).cmp(&(other.created_at, other_id)));
        mine
    }

    /// The session's shells, the oldest first.
    pub fn terminals(&self, session: &str) -> Vec<Terminal> {
        let mine = self.all_in(session).into_iter();
        mine.map(|(id, pty)| terminal(&id, &pty)).collect()
    }

    /// Opens a shell of `session` in `folder`, or runs `command` in one, when fewer than `most` of its shells run and
    /// the host has room.
    pub fn open_terminal(
        &self,
        session: &str,
        folder: PathBuf,
        (cols, rows): (u16, u16),
        command: Option<String>,
        most: usize,
    ) -> Result<Terminal> {
        self.reap();
        let running = self
            .all_in(session)
            .iter()
            .filter(|(_, pty)| !pty.state().exited)
            .count();
        if running >= most || self.len() >= self.limits.shells {
            return Err(Refusal::Full);
        }
        let args = OpenArgs {
            thread_id: Some(session.to_owned()),
            cols,
            rows,
            command,
            ..OpenArgs::default()
        };
        let (id, pty) = self.opened(folder, &args)?;
        Ok(terminal(&id, &pty))
    }

    pub fn follow(&self, session: &str, id: &str) -> Result<Follow> {
        let pty = self.in_session(session, id)?;
        let changed = pty.changed.subscribe();
        Ok(Follow { pty, changed })
    }

    /// It may wait while the shell reads nothing: call it off the async threads.
    pub fn write_terminal(&self, session: &str, id: &str, keys: &[u8]) -> Result<()> {
        Ok(self.running(session, id)?.write(keys)?)
    }

    pub fn resize_terminal(&self, session: &str, id: &str, cols: u16, rows: u16) -> Result<()> {
        Ok(self.running(session, id)?.resize(cols, rows)?)
    }

    pub fn rename_terminal(&self, session: &str, id: &str, title: &str) -> Result<Terminal> {
        let pty = self.in_session(session, id)?;
        pty.state().title = title.trim().chars().take(TITLE).collect();
        Ok(terminal(id, &pty))
    }

    /// Whether the session has this shell.
    pub fn has_terminal(&self, session: &str, id: &str) -> bool {
        self.in_session(session, id).is_ok()
    }

    /// The shell as it is now.
    pub fn terminal(&self, session: &str, id: &str) -> Result<Terminal> {
        let pty = self.in_session(session, id)?;
        Ok(terminal(id, &pty))
    }

    /// Waits a moment: call it off the async threads.
    pub fn close_terminal(&self, session: &str, id: &str) -> Result<()> {
        self.in_session(session, id)?;
        self.close(id).map_err(|_| Refusal::Gone)
    }

    /// Closes the shells of a session that was deleted. Waits a moment: call it off the async threads.
    pub fn close_all_in(&self, session: &str) {
        self.forget_waiting_in(session);
        for (id, _) in self.all_in(session) {
            let _ = self.close(&id);
        }
    }
}
