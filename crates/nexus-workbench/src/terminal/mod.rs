//! Session-scoped PTYs shared with the person and the active agent. Commands have real process exit statuses.
//! Each command gets its own PTY; terminal input addresses that process, never an unrelated provider-owned shell.
mod api;
mod attribution;
pub(crate) mod leftover;
mod observe;
pub(crate) mod output_wait;
#[cfg(all(test, unix))]
pub(crate) mod pager_tests;
#[cfg(feature = "core-test-support")]
mod played;
pub(crate) mod process;
mod rest;
#[cfg(test)]
pub(crate) mod run_fixture;
pub mod session;
#[cfg(test)]
mod tests;
pub(crate) mod tools;
#[cfg(all(test, unix))]
mod update_hold_tests;
mod waits;
pub(crate) mod watch;
mod watch_limit;
#[cfg(all(test, windows))]
mod windows_quote_tests;

pub use watch_limit::WatchNoticeLimit;

pub use nexus_session_types::session_lines::BYPASS_NOTICE;

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::event::PermissionMode;
use crate::lease::{Claim, Work};
use crate::running_work::TerminalCommand;

pub use crate::event::{SilentNotice, WatchEnd, WatchNotice};
pub use leftover::{LeftoverCommand, LeftoverNotice, leftover_notice};
pub(crate) use tools::{DeferredReview, EXECUTION_TOOLS, NAMES, defer_review, definitions};
pub use watch::silence::silent_notice;
pub const FEATURE: &str = "shared-terminal";
/// The longest command the shared terminal takes, in bytes. A command runs as the shell's one `-c` argument, so it
/// stays under the most the system takes for one argument: 128 KiB on Linux (`MAX_ARG_STRLEN`), less on Windows,
/// whose whole command line is 32767 characters.
#[cfg(unix)]
pub(crate) const MAX_COMMAND: usize = 128 * 1024 - 1;
#[cfg(windows)]
pub(crate) const MAX_COMMAND: usize = 32_000;

/// The app's call to a host for the person's terminal actions (`threadId`, `op`, `args`), with the authority of the
/// window that checked them ([`crate::Workbench::terminal`]'s `human`): to its own background service, or to a
/// person's own server over SSH. A host answers it only on a connection that passed the hello's token, and only while
/// its sessions have the shared terminal. Agents' tools never reach it.
pub const SERVICE_CALL: &str = "host_terminal";
/// How many of a command's last bytes a host keeps.
pub const OUTPUT_LIMIT: usize = 512 * 1024;
/// The size of a command's terminal before an app says one: columns and rows.
const SIZE: (u16, u16) = (100, 30);
/// How many command records the registry keeps in memory: past it, the oldest ended ones go first. A live command is
/// never dropped and never refused for it, and the store keeps every receipt.
const MAX_ENTRIES: usize = 256;
/// How many command records one session keeps in memory: past it, its oldest ended ones go first.
const MAX_PER_THREAD: usize = 64;
/// How many commands one session may have running or waiting for approval at once. Only a runaway loop meets it. The
/// machine's own PTY limit is the real bound across sessions.
const MAX_LIVE_PER_THREAD: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: String,
    pub name: String,
    pub interactive: bool,
    pub command: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    user_handoff: bool,
    pub reason: Option<String>,
    pub cwd: String,
    pub status: String,
    pub owner: String,
    pub lease: u64,
    pub private: bool,
    pub result_shared: bool,
    pub closed: bool,
    pub exit_code: Option<u32>,
    pub agent_cursor: u64,
    #[serde(default)]
    pub input_count: u64,
    #[serde(default)]
    pub restored: bool,
    #[serde(default = "workbench_route")]
    pub route: String,
    #[serde(default)]
    pub provider_call_id: Option<String>,
    #[serde(default)]
    pub parent_agent_id: Option<String>,
    #[serde(default)]
    pub bypass_code: Option<String>,
    #[serde(default)]
    pub bypass_reason: Option<String>,
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    #[serde(default)]
    pub decision_source: Option<String>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub ended_at: Option<i64>,
    #[serde(default)]
    pub stop_requested: bool,
    /// An agent wrote the command, and the person did not edit it. It runs without a pager, also when
    /// the person approves it.
    #[serde(default)]
    pub agent_written: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    agent_opened: bool,
    /// Hidden history row; its execution receipt remains valid.
    pub deleted: bool,
    /// The command has an admitted exit watch. Kept so a restart can tell the session that the command ended with
    /// Nexus ([`watch::restart`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watched: bool,
    /// Nexus closed while this watched command ran, so no notice came. The next start tells the session and clears it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nexus_closed: bool,
    /// The agent waits on it, while it runs ([`waits`]). An older record has none: true.
    #[serde(default = "crate::event::yes", skip_serializing_if = "Clone::clone")]
    pub waits: bool,
}

/// A command still holds, or may soon hold, a process: none of the ended statuses.
fn live(status: &str) -> bool {
    !matches!(
        status,
        "completed" | "failed" | "interrupted" | "declined" | "cancelled" | "unknown" | "denied"
    )
}

fn workbench_route() -> String {
    "workbench".into()
}

impl Info {
    /// A command that runs now and is not a shell waiting on the person: what a session leaves running.
    fn runs(&self) -> bool {
        !self.interactive && matches!(self.status.as_str(), "starting" | "running")
    }

    pub(crate) fn for_storage(&self) -> Self {
        let mut info = self.for_agent();
        // Reviewed summaries and private launch details are not persisted.
        if info.private {
            info.reason = None;
        }
        info
    }
    fn for_agent(&self) -> Self {
        let mut info = self.clone();
        if info.private {
            info.command = "[Private command]".into();
            info.name = "Private terminal".into();
        }
        info
    }
}

#[derive(Default)]
struct Output {
    bytes: VecDeque<u8>,
    cursor: u64,
}

impl Output {
    fn push(&mut self, bytes: &[u8]) {
        self.cursor += bytes.len() as u64;
        self.bytes.extend(bytes);
        let excess = self.bytes.len().saturating_sub(OUTPUT_LIMIT);
        self.bytes.drain(..excess);
    }

    fn read(&self, after: u64, max: usize) -> (Vec<u8>, u64, bool) {
        let first = self.cursor - self.bytes.len() as u64;
        let start = after.clamp(first, self.cursor);
        let offset = (start - first) as usize;
        let bytes: Vec<_> = self.bytes.iter().skip(offset).take(max).copied().collect();
        let next = start + bytes.len() as u64;
        (bytes, next, after < first)
    }
}

struct State {
    info: Info,
    output: Output,
    reviewed: Output,
    /// Columns and rows.
    size: (u16, u16),
    input: Option<mpsc::SyncSender<Vec<u8>>>,
    control: Option<mpsc::Sender<process::Control>>,
    /// When the running process last printed, or started. In memory only: it means nothing after a restart.
    last_output: Option<Instant>,
    watch: watch::Watch,
    /// The agent's `terminal_run` said the command outlives its turn (`keep_running`), such as a server the person
    /// asked for: no turn-end reminder names it ([`leftover`]). In memory only: a restart leaves no process.
    keep_running: bool,
    /// The running process's id: it leads its terminal's session, so its children are known by it. In memory only.
    pid: Option<u32>,
    /// A program has the terminal of a shell, not the shell itself: its last reading. In memory only.
    foreground: bool,
    /// The process actually started under the desktop sandbox.
    sandboxed: bool,
    /// A turn-end reminder already named it, so no later one does: an agent that keeps it running on purpose is asked
    /// once.
    reminded: bool,
    /// The person said whether the agent waits on it: no later rule changes that ([`waits`]). In memory only.
    moved: bool,
}

impl State {
    /// How long a running command has printed nothing, so an agent can tell a prompt from a slow build. None once it
    /// ended.
    fn idle_ms(&self) -> Option<u64> {
        if !matches!(self.info.status.as_str(), "starting" | "running") {
            return None;
        }
        self.last_output.map(|at| at.elapsed().as_millis() as u64)
    }

    /// Whether a shell has a program in it. In the sandbox it cannot tell, and says no: the sandbox's own processes
    /// look like one.
    fn works(&self) -> bool {
        let shell = self.info.interactive && matches!(self.info.status.as_str(), "starting" | "running");
        let Some(pid) = self.pid.filter(|_| shell && !self.sandboxed) else {
            return false;
        };
        self.foreground || crate::shell_pty::runs_program(pid)
    }
}

/// What a command is, for the person: its name, which defaults to the command's text, by its first line.
fn title_of(info: &Info) -> String {
    match info.name.trim() {
        "" => info.command.as_str(),
        name => name,
    }
    .lines()
    .next()
    .unwrap_or_default()
    .to_string()
}

/// Told the session's id when one of its commands starts or ends: the workbench shows the session again
/// ([`Terminals::on_change`]).
pub(crate) type Changed = Arc<dyn Fn(&str) + Send + Sync>;

pub(crate) struct Execution {
    scope: String,
    /// The sign-in it runs under: it stops when no sign-in of its person holds its scope any more.
    identity: Option<String>,
    thread: String,
    key: String,
    state: Mutex<State>,
    journal: Option<Arc<Mutex<crate::store::Store>>>,
    changed: Option<Changed>,
    exited: Option<watch::Exited>,
    /// Moves on with each output and each change, for an app that follows it ([`session::Follow`]).
    moved: tokio::sync::watch::Sender<u64>,
    /// It has no process: a test plays it.
    #[cfg(feature = "core-test-support")]
    played: bool,
}

impl Execution {
    fn moves(&self) {
        self.moved.send_modify(|count| *count += 1);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn info(&self) -> Info {
        self.state().info.clone()
    }

    /// Its command started or ended: its session shows it.
    fn changed(&self) {
        if let Some(changed) = &self.changed {
            changed(&self.thread);
        }
    }

    fn view(&self, human: bool) -> Info {
        let info = self.info();
        if human { info } else { info.for_agent() }
    }

    fn persist(&self, state: &State, kind: &str) -> Result<(), String> {
        self.moves();
        if let Some(store) = &self.journal {
            store
                .lock()
                .map_err(|_| "terminal_history_unavailable")?
                .terminal_save(&state.info, kind)?;
        }
        Ok(())
    }

    fn persist_result(&self, state: &State, kind: &str) {
        if let Err(error) = self.persist(state, kind) {
            // The launch receipt remains uncertain; never make it eligible for automatic replay.
            eprintln!("terminal history update failed: {error}");
        }
    }

    fn stop(&self) {
        let mut state = self.state();
        state.info.stop_requested = true;
        state.info.lease += 1;
        if let Some(control) = state.control.take() {
            // Remain running until the process confirms its exit.
            let _ = control.send(process::Control::Stop);
        } else if state.info.status == "awaitingUser" {
            state.info.status = "cancelled".into();
        }
        #[cfg(feature = "core-test-support")]
        if self.played && state.info.status == "running" {
            self.ends(&mut state, "interrupted", None);
        }
        state.input = None;
        self.persist_result(&state, "stopRequested");
    }
}

#[derive(Default)]
struct Registry {
    scope: String,
    identity: Option<String>,
    /// The same person's sign-ins to other organizations that the host keeps while their runs go on, by scope and
    /// identity ([`crate::sign_ins`]): their commands go on too.
    background: Vec<(String, String)>,
    routing_failures: HashMap<(String, String), String>,
    pending_parents: VecDeque<attribution::PendingParent>,
    entries: Vec<Arc<Execution>>,
    /// Each new execution gets it ([`Terminals::on_change`]).
    changed: Option<Changed>,
    /// Each new execution gets it ([`Terminals::on_exit`]).
    exited: Option<watch::Exited>,
    watch_budget: watch::Budget,
    /// Watched commands Nexus closed on, found when it started again, until the workbench tells their sessions.
    restarted: Vec<watch::restart::Restarted>,
    /// Restart notices a session's agent gets with its next message, by session.
    owed_notices: HashMap<String, Vec<String>>,
    /// The sessions whose log was read for the notices an earlier run owed them.
    owed_read: std::collections::HashSet<String>,
    /// Why no exit notice reached a watched command's session, by command id, for its parent's stall report.
    no_notice: HashMap<String, watch::NoNotice>,
    /// Each new execution gets it ([`Execution::played`]).
    #[cfg(feature = "core-test-support")]
    played: bool,
}

impl Registry {
    /// The identity commands of `scope` run under now: the current sign-in's, or a background one's. None: no sign-in
    /// here holds `scope`.
    fn identity_of(&self, scope: &str) -> Option<Option<String>> {
        if self.scope == scope {
            return Some(self.identity.clone());
        }
        let kept = self.background.iter().rev().find(|(of, _)| of == scope);
        kept.map(|(_, identity)| Some(identity.clone()))
    }

    /// Whether commands started in `scope` under `identity` go on.
    fn holds(&self, scope: &str, identity: &Option<String>) -> bool {
        (self.scope == scope && self.identity == *identity)
            || identity.as_ref().is_some_and(|identity| {
                self.background
                    .iter()
                    .any(|kept| kept.0 == scope && kept.1 == *identity)
            })
    }
}

#[derive(Default)]
pub(crate) struct Terminals(Mutex<Registry>, Option<Arc<Mutex<crate::store::Store>>>);

impl Drop for Terminals {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Terminals {
    pub(crate) fn with_store(store: Arc<Mutex<crate::store::Store>>) -> Result<Self, String> {
        let restarted = store
            .lock()
            .map_err(|_| "terminal_history_unavailable")?
            .terminal_recover()?;
        let registry = Registry {
            restarted,
            ..Registry::default()
        };
        Ok(Self(Mutex::new(registry), Some(store)))
    }

    fn history(&self, scope: &str, thread: &str) -> Result<Vec<Info>, String> {
        let registry = self.0.lock().map_err(|_| "terminal_unavailable")?;
        let identity = registry.identity_of(scope).flatten();
        let mut entries = if let Some(store) = &self.1 {
            store
                .lock()
                .map_err(|_| "terminal_history_unavailable")?
                .terminal_history(scope, identity.as_deref().unwrap_or(""), thread)?
        } else {
            Vec::new()
        };
        for info in &mut entries {
            info.restored = true;
        }
        for entry in registry
            .entries
            .iter()
            .filter(|e| e.scope == scope && e.thread == thread)
        {
            let info = entry.info();
            if let Some(old) = entries.iter_mut().find(|e| e.id == info.id) {
                *old = info;
            } else {
                entries.push(info);
            }
        }
        Ok(entries)
    }

    /// `changed` hears of every command that starts or ends from now on.
    pub(crate) fn on_change(&self, changed: Changed) {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).changed = Some(changed);
    }

    /// `deliver` gets every watched command whose notice is due from now on, one at a time, oldest first.
    pub(crate) fn on_exit(&self, deliver: watch::Deliver) {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).exited = Some(watch::ExitQueue::new(deliver));
    }

    /// Session `thread`'s commands that run now, oldest first, as [`crate::event::BackgroundWork`]: what it left running
    /// once its turn ends. An interactive shell waits on the person, so it is not listed. A private command shows by its
    /// agent-facing name only.
    pub(crate) fn running(&self, scope: &str, thread: &str) -> Vec<crate::event::BackgroundWork> {
        let running = self.running_in(scope, thread).into_iter();
        running.map(|command| command.work).collect()
    }

    fn running_in(&self, scope: &str, thread: &str) -> Vec<TerminalCommand> {
        let registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let mut running: Vec<Info> = registry
            .entries
            .iter()
            .filter(|entry| entry.scope == scope && entry.thread == thread)
            .map(|entry| entry.info().for_agent())
            .filter(Info::runs)
            .collect();
        running.sort_by_key(|info| info.started_at.unwrap_or(info.created_at));
        running
            .into_iter()
            .map(|info| TerminalCommand {
                thread: thread.to_string(),
                work: crate::event::BackgroundWork {
                    kind: crate::event::BackgroundKind::Shell,
                    title: title_of(&info),
                    started_at: info.started_at,
                    waits: info.waits,
                },
                id: info.id,
            })
            .collect()
    }

    /// Every command the agent left running on purpose (`keep_running`) that runs now, in every scope, with its
    /// process id: a dev server someone may preview.
    pub(crate) fn serving(&self) -> Vec<crate::running_work::Serving> {
        let registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        registry
            .entries
            .iter()
            .filter_map(|entry| {
                let state = entry.state();
                let pid = state.pid.filter(|_| state.keep_running && state.info.runs())?;
                let info = state.info.for_agent();
                Some(crate::running_work::Serving {
                    thread: entry.thread.clone(),
                    title: title_of(&info),
                    pid,
                    started_at: info.started_at,
                })
            })
            .collect()
    }

    /// The command that leads the Linux session `leader` and runs now, in every scope: its session, and whether the
    /// person wrote it ([`crate::browser_routing::sign_in`]). A command the person ran as an agent wrote it is the
    /// agent's. Not under the sandbox, whose process is not the command's own.
    pub(crate) fn led_by(&self, leader: u32) -> Option<crate::browser_routing::sign_in::Leads> {
        let registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        registry.entries.iter().find_map(|entry| {
            let state = entry.state();
            let runs = matches!(state.info.status.as_str(), "starting" | "running");
            (runs && !state.sandboxed && state.pid == Some(leader)).then(|| crate::browser_routing::sign_in::Leads {
                thread: entry.thread.clone(),
                person: state.info.owner == "user" && !state.info.agent_written,
            })
        })
    }

    /// Every command that runs now, in every scope: [`Terminals::running`] across scopes.
    pub(crate) fn running_everywhere(&self) -> Vec<TerminalCommand> {
        let mut pairs: Vec<(String, String)> = {
            let registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
            registry
                .entries
                .iter()
                .filter(|entry| entry.info().runs())
                .map(|entry| (entry.scope.clone(), entry.thread.clone()))
                .collect()
        };
        pairs.sort();
        pairs.dedup();
        pairs
            .into_iter()
            .flat_map(|(scope, thread)| self.running_in(&scope, &thread))
            .collect()
    }

    /// What a new host does not take over, in every scope, beside [`Terminals::running_everywhere`]: a command that waits
    /// for the person's answer, and a shell with a program in it.
    pub(crate) fn end_with_the_host(&self) -> Vec<Claim> {
        let entries = self.0.lock().unwrap_or_else(|p| p.into_inner()).entries.clone();
        let claim = |entry: &Arc<Execution>| {
            let state = entry.state();
            let info = state.info.for_agent();
            let work = match info.status.as_str() {
                "awaitingUser" => Work::Review,
                _ if state.works() => Work::Shell,
                _ => return None,
            };
            let title = match info.interactive {
                true => String::new(),
                false => title_of(&info),
            };
            Some(Claim::titled(&entry.thread, work, &title).in_terminal(&info.id))
        };
        entries.iter().filter_map(claim).collect()
    }

    /// `changed`: the registry's [`Terminals::on_change`], passed in since a caller may hold the registry.
    #[expect(clippy::too_many_arguments, reason = "each is one fact of the restored command")]
    fn restore(
        &self,
        scope: &str,
        identity: Option<String>,
        thread: &str,
        key: String,
        mut info: Info,
        changed: Option<Changed>,
        exited: Option<watch::Exited>,
    ) -> Arc<Execution> {
        info.restored = true;
        // Buffers, reviewed results and process handles belong to the old host.
        info.result_shared = false;
        info.agent_cursor = 0;
        Arc::new(Execution {
            scope: scope.into(),
            identity,
            thread: thread.into(),
            key,
            journal: self.1.clone(),
            changed,
            exited,
            moved: tokio::sync::watch::Sender::new(0),
            #[cfg(feature = "core-test-support")]
            played: false,
            state: Mutex::new(State {
                info,
                output: Output::default(),
                reviewed: Output::default(),
                size: SIZE,
                input: None,
                control: None,
                last_output: None,
                watch: watch::Watch::default(),
                keep_running: false,
                pid: None,
                foreground: false,
                sandboxed: false,
                reminded: false,
                moved: false,
            }),
        })
    }

    /// Nexus closes: every command stops. A watched one is marked, so the next start tells its session.
    pub(crate) fn clear(&self) {
        let mut entries = self.0.lock().unwrap_or_else(|p| p.into_inner());
        for entry in entries.entries.drain(..) {
            entry.nexus_closing();
            entry.stop();
        }
        entries.routing_failures.clear();
        entries.pending_parents.clear();
        entries.watch_budget.clear();
    }

    #[cfg(test)]
    pub(crate) fn context(&self, scope: &str, identity: Option<String>) {
        self.context_with(scope, identity, Vec::new());
    }

    /// The sign-in now (`scope` and `identity`), and the same person's `background` sign-ins to other organizations.
    /// A command goes on while one of them holds it. A switch to another organization of the same person keeps the one
    /// it left in `background`, so nothing stops; another person's sign-in, or none, stops every other command.
    pub(crate) fn context_with(&self, scope: &str, identity: Option<String>, background: Vec<(String, String)>) {
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if registry.scope == scope && registry.identity == identity && registry.background == background {
            return;
        }
        let previous = (std::mem::take(&mut registry.scope), registry.identity.take());
        registry.scope = scope.into();
        registry.identity = identity;
        registry.background = background;
        let entries = std::mem::take(&mut registry.entries);
        let (kept, stopped): (Vec<_>, Vec<_>) = entries
            .into_iter()
            .partition(|entry| registry.holds(&entry.scope, &entry.identity));
        for entry in stopped {
            entry.stop();
        }
        registry.entries = kept;
        // What belongs to the sessions of the sign-in before goes with it, unless it is kept in the background.
        if !registry.holds(&previous.0, &previous.1) {
            registry.routing_failures.clear();
            registry.pending_parents.clear();
            registry.watch_budget.clear();
        }
    }

    pub(crate) fn revoke_agent_input(&self, thread: &str) {
        let registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        for entry in registry.entries.iter().filter(|entry| entry.thread == thread) {
            let mut state = entry.state();
            state.info.lease += 1;
            state.info.owner = "user".into();
            entry.persist_result(&state, "permissionChanged");
        }
    }

    /// The session is being deleted: its commands stop, and their exits send no notice.
    pub(crate) fn close_thread(&self, thread: &str) {
        let mut registry = self.0.lock().unwrap_or_else(|p| p.into_inner());
        for entry in &registry.entries {
            if entry.thread == thread {
                entry.state().watch.cancel();
                entry.stop();
            }
        }
        registry.watch_budget.remove(thread);
        registry.pending_parents.retain(|pending| pending.thread != thread);
    }

    fn find(&self, scope: &str, thread: &str, id: &str) -> Result<Arc<Execution>, String> {
        {
            let registry = self.0.lock().map_err(|_| "terminal_unavailable")?;
            if registry.identity_of(scope).is_none() {
                return Err("terminal_not_found".into());
            }
            if let Some(entry) = registry
                .entries
                .iter()
                .find(|e| e.scope == scope && e.thread == thread && e.info().id == id)
            {
                return Ok(entry.clone());
            }
        }
        let info = self
            .history(scope, thread)?
            .into_iter()
            .find(|i| i.id == id)
            .ok_or("terminal_not_found: This terminal does not belong to this session.")?;
        let (identity, changed, exited) = {
            let registry = self.0.lock().map_err(|_| "terminal_unavailable")?;
            let identity = registry.identity_of(scope).ok_or("terminal_not_found")?;
            (identity, registry.changed.clone(), registry.exited.clone())
        };
        Ok(self.restore(scope, identity, thread, String::new(), info, changed, exited))
    }

    fn stage(&self, scope: &str, thread: &str, cwd: PathBuf, args: &Value) -> Result<Arc<Execution>, String> {
        let command = command_text(args)?;
        let key = text(args, "request_id", 128)?;
        let mut registry = self.0.lock().map_err(|_| "terminal_unavailable")?;
        let identity = registry.identity_of(scope).ok_or("terminal_not_found")?;
        let store = self
            .1
            .as_ref()
            .ok_or("terminal_history_unavailable: Staging a terminal requires a command history store.")?;
        let interactive = args["interactive"].as_bool().unwrap_or(false);
        let digest = uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_OID,
            format!("{interactive}\0{}\0{}\0{command}", args["require_user"], cwd.display()).as_bytes(),
        );
        // Private receipts bind execution context, not secret command text. Retries still return the original entry.
        let private_digest = format!(
            "private:{}",
            uuid::Uuid::new_v5(
                &uuid::Uuid::NAMESPACE_OID,
                format!("{interactive}\0{}\0{}", args["require_user"], cwd.display()).as_bytes(),
            )
        );
        let receipt = store
            .lock()
            .map_err(|_| "terminal_history_unavailable")?
            .terminal_receipt(scope, identity.as_deref().unwrap_or(""), thread, &key)?;
        if let Some((previous, info)) = receipt {
            let expected = if previous.starts_with("private:") {
                private_digest.clone()
            } else {
                digest.to_string()
            };
            if previous != expected {
                return Err("terminal_request_conflict: This request ID already names another command.".into());
            }
            if let Some(entry) = registry.entries.iter().find(|e| e.info().id == info.id) {
                return Ok(entry.clone());
            }
            return Ok(self.restore(
                scope,
                identity,
                thread,
                key,
                info,
                registry.changed.clone(),
                registry.exited.clone(),
            ));
        }
        let entries = &mut registry.entries;
        // Bound memory: drop the oldest ended records, never a live command. Only a runaway session is refused.
        let same = |e: &Arc<Execution>| e.scope == scope && e.thread == thread;
        let ended = |e: &Arc<Execution>| !live(&e.info().status);
        loop {
            let full_thread = entries.iter().filter(|e| same(e)).count() >= MAX_PER_THREAD;
            let full = entries.len() >= MAX_ENTRIES;
            let at = full_thread
                .then(|| entries.iter().position(|e| same(e) && ended(e)))
                .flatten()
                .or_else(|| full.then(|| entries.iter().position(ended)).flatten());
            let Some(at) = at else { break };
            entries.remove(at);
        }
        let running = entries.iter().filter(|e| same(e) && !ended(e)).count();
        if running >= MAX_LIVE_PER_THREAD {
            return Err(format!(
                "terminal_limit: This session has {running} commands running or waiting for approval. Stop the ones \
                 you no longer need with terminal_stop, then start this one."
            ));
        }
        let pending_parent = registry.pending_parent(thread, &key, &command);
        let entry = Arc::new(Execution {
            scope: scope.into(),
            identity: identity.clone(),
            thread: thread.into(),
            key,
            journal: Some(store.clone()),
            changed: registry.changed.clone(),
            exited: registry.exited.clone(),
            moved: tokio::sync::watch::Sender::new(0),
            #[cfg(feature = "core-test-support")]
            played: registry.played,
            state: Mutex::new(State {
                info: Info {
                    id: new_id(args),
                    name: args
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|n| !n.trim().is_empty())
                        .unwrap_or(if interactive { "Shell" } else { &command })
                        .chars()
                        .take(48)
                        .collect(),
                    interactive,
                    command,
                    user_handoff: !interactive && args["require_user"].as_bool() == Some(true),
                    cwd: cwd.to_string_lossy().into_owned(),
                    reason: args
                        .get("reason")
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(2000).collect()),
                    status: "awaitingUser".into(),
                    owner: "user".into(),
                    lease: 0,
                    private: args["private"].as_bool().unwrap_or(false),
                    result_shared: false,
                    closed: false,
                    exit_code: None,
                    agent_cursor: 0,
                    input_count: 0,
                    restored: false,
                    route: workbench_route(),
                    provider_call_id: None,
                    parent_agent_id: pending_parent.map(|index| registry.pending_parents[index].parent.clone()),
                    bypass_code: None,
                    bypass_reason: None,
                    permission_mode: None,
                    decision_source: None,
                    created_at: crate::now_ms(),
                    started_at: None,
                    ended_at: None,
                    stop_requested: false,
                    agent_written: false,
                    agent_opened: false,
                    deleted: false,
                    watched: false,
                    nexus_closed: false,
                    waits: true,
                },
                output: Output::default(),
                reviewed: Output::default(),
                size: size_of(args),
                input: None,
                control: None,
                last_output: None,
                watch: watch::Watch::default(),
                keep_running: false,
                pid: None,
                foreground: false,
                sandboxed: false,
                reminded: false,
                moved: false,
            }),
        });
        store
            .lock()
            .map_err(|_| "terminal_history_unavailable")?
            .terminal_insert(
                scope,
                identity.as_deref().unwrap_or(""),
                thread,
                &entry.key,
                &if entry.info().private {
                    private_digest
                } else {
                    digest.to_string()
                },
                &entry.info(),
            )?;
        if let Some(index) = pending_parent {
            registry.pending_parents.remove(index);
        }
        registry.entries.push(entry.clone());
        Ok(entry)
    }
}

fn new_id(_args: &Value) -> String {
    #[cfg(feature = "core-test-support")]
    if let Some(id) = _args["playedId"].as_str() {
        return id.to_owned();
    }
    uuid::Uuid::new_v4().to_string()
}

/// The size the person's app asks for.
fn size_of(args: &Value) -> (u16, u16) {
    let asked = |name: &str, or: u16, most: u16| {
        let size = args[name].as_u64().and_then(|size| u16::try_from(size).ok());
        size.unwrap_or(or).clamp(2, most)
    };
    (asked("cols", SIZE.0, 500), asked("rows", SIZE.1, 300))
}

fn text(args: &Value, field: &str, max: usize) -> Result<String, String> {
    args.get(field)
        .and_then(Value::as_str)
        .filter(|s| {
            (if field == "data" {
                !s.is_empty()
            } else {
                !s.trim().is_empty() && !s.contains('\0')
            }) && s.len() <= max
        })
        .map(String::from)
        .ok_or_else(|| format!("terminal_invalid_arguments: {field} must contain 1 to {max} bytes."))
}

/// A command, or a refusal that says how to run a longer one.
fn command_text(args: &Value) -> Result<String, String> {
    text(args, "command", MAX_COMMAND)
        .map_err(|error| format!("{error} Write a longer script to a file, then run the file."))
}

/// The agent controls the command: Auto or Full access, not private, and the person has not taken it over.
fn agent_control(state: &State, mode: PermissionMode) -> Result<(), String> {
    if !mode.allows_unasked() || state.info.private || state.info.owner != "agent" {
        return Err(
            "terminal_user_control: The person must run this action or return terminal control in Auto or Full access mode."
                .into(),
        );
    }
    Ok(())
}

/// [`agent_control`], and the lease the agent last read: input and Ctrl+C go to the process the agent saw.
fn agent_write(state: &State, mode: PermissionMode, args: &Value) -> Result<(), String> {
    agent_control(state, mode)?;
    if args.get("lease").and_then(Value::as_u64) != Some(state.info.lease) {
        return Err("terminal_stale_lease: Read the terminal again before sending input.".into());
    }
    Ok(())
}
