//! Shared commands with no process, for the core protocol's scenarios (feature `core-test-support`): a test says what
//! they print and when they end, and they print back what is typed.

use super::*;
use crate::Workbench;
use crate::shell_pty::session::Refusal;

/// Starts the command that `state` is of.
pub(super) fn start(entry: &Execution, state: &mut State, human: bool) -> Result<(), String> {
    state.info.status = "running".into();
    state.info.started_at = Some(crate::now_ms());
    state.info.owner = if human { "user" } else { "agent" }.into();
    state.info.lease += 1;
    entry.persist(state, "running")
}

impl Execution {
    pub(super) fn echoes(&self, keys: &[u8]) -> Result<(), Refusal> {
        if self.info().status != "running" {
            return Err(Refusal::Ended);
        }
        self.prints(keys);
        Ok(())
    }

    fn prints(&self, bytes: &[u8]) {
        self.state().output.push(bytes);
        self.moves();
    }

    pub(super) fn ends(&self, state: &mut State, status: &str, code: Option<u32>) {
        state.info.status = status.into();
        state.info.exit_code = code;
        state.info.ended_at = Some(crate::now_ms());
        self.persist_result(state, "ended");
    }
}

impl Workbench {
    /// From now on no command of this workbench starts a process.
    pub fn play_commands(&self) {
        let mut registry = self.inner.terminals.0.lock().unwrap_or_else(|p| p.into_inner());
        registry.played = true;
    }

    /// From now on commands start real processes again, for a test of what the computer tells of them.
    pub fn start_commands(&self) {
        let mut registry = self.inner.terminals.0.lock().unwrap_or_else(|p| p.into_inner());
        registry.played = false;
    }

    /// Command `id` of `session`, whose agent may run commands unasked. It runs, or it waits for the person.
    pub fn play_command(&self, session: &str, id: &str, command: Option<&str>, waits: bool, output: &str) {
        let auto = |record: &mut crate::store::ThreadRecord| record.summary.permission_mode = PermissionMode::Auto;
        self.change_at(session, false, auto).expect("a session");
        let scope = self.config().scope;
        let terminals = &self.inner.terminals;
        terminals.context(&scope, self.inner.host.session_choice_identity());
        let folder = self.folder(session).expect("a folder");
        let args = json!({
            "command": command.unwrap_or("a command"),
            "request_id": id,
            "require_user": true,
            "playedId": id,
        });
        let entry = terminals.stage(&scope, session, folder, &args).expect("a command");
        if !waits {
            start(&entry, &mut entry.state(), false).expect("it runs");
        }
        entry.prints(output.as_bytes());
    }

    fn played(&self, id: &str) -> Arc<Execution> {
        let registry = self.inner.terminals.0.lock().expect("the commands");
        let found = registry.entries.iter().find(|entry| entry.info().id == id);
        found.expect("a command").clone()
    }

    /// The agent types `text` in shell `id`.
    pub fn agent_types(&self, id: &str, text: &str) {
        let entry = self.played(id);
        let mut state = entry.state();
        state.info.input_count += 1;
        let store = self.store();
        store.terminal_submission(&state.info, text).expect("a record");
    }

    pub fn command_prints(&self, id: &str, bytes: &[u8]) {
        self.played(id).prints(bytes);
    }

    pub fn command_exits(&self, id: &str, code: u32) {
        let entry = self.played(id);
        let status = if code == 0 { "completed" } else { "failed" };
        entry.ends(&mut entry.state(), status, Some(code));
    }
}
