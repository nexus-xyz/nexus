//! The commands that a session's agent and the person share, as the core protocol's terminals (docs/protocol,
//! "Terminals"). The caller is always the person: an agent has its own tools.

use nexus_protocol::terminals::{
    AgentInput, ListAgentInputsAnswer, Terminal, TerminalChange, TerminalDriver, TerminalKind, TerminalState,
};
use nexus_protocol::wire::Bytes;
use serde_json::{Map, Value, json};
use tokio::sync::watch;

use super::*;
use crate::Workbench;
use crate::shell_pty::session::{Next, Refusal};
use crate::turn_results::wire_time;

#[cfg(all(test, unix))]
#[path = "session_tests.rs"]
mod tests;

type Result<T> = std::result::Result<T, Refusal>;

/// The most ended commands in one page of a list. Some agents run every command with their own tools, and each leaves a
/// record.
const LISTED: usize = 200;
/// About the most bytes that a page's ended commands, or an agent's typed text, take on the wire: half of a frame.
const PAGE_BYTES: usize = 512 * 1024;
/// A program that reads no keys has a full queue. A write waits this many times for this long.
const WRITE_TRIES: u32 = 100;
const WRITE_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

fn state(status: &str) -> TerminalState {
    match status {
        "awaitingUser" => TerminalState::AwaitingUser,
        "starting" => TerminalState::Starting,
        // The agent's own tools run it.
        "running" | "providerPending" => TerminalState::Running,
        "completed" => TerminalState::Completed,
        "failed" => TerminalState::Failed,
        "interrupted" => TerminalState::Interrupted,
        "declined" => TerminalState::Declined,
        "cancelled" => TerminalState::Cancelled,
        "denied" => TerminalState::Denied,
        _ => TerminalState::Lost,
    }
}

fn runs(info: &Info) -> bool {
    matches!(info.status.as_str(), "starting" | "running")
}

fn is_record(info: &Info) -> bool {
    info.restored || info.route != "workbench"
}

/// None when a signal ended it, or something else than its process did.
fn exit_code(info: &Info) -> Option<i32> {
    let code = info
        .exit_code
        .filter(|_| matches!(info.status.as_str(), "completed" | "failed"))?;
    Some(code.cast_signed())
}

fn terminal(info: &Info, size: (u16, u16), head: u64) -> Terminal {
    Terminal {
        id: info.id.clone(),
        kind: TerminalKind::Command,
        title: title_of(info),
        state: state(&info.status),
        cols: size.0,
        rows: size.1,
        driver: match info.owner.as_str() {
            "user" => TerminalDriver::Person,
            _ => TerminalDriver::Agent,
        },
        private: info.private,
        head: Bytes(head),
        created_at: wire_time(info.created_at),
        exit_code: exit_code(info),
        command: (!info.interactive).then(|| info.command.clone()),
        reason: info.reason.clone().filter(|_| info.bypass_reason.is_none()),
        folder: Some(info.cwd.clone()).filter(|folder| !folder.is_empty()),
        background: !info.interactive && !info.waits,
        stopping: info.stop_requested && runs(info),
        shared: info.private && info.result_shared,
        record: is_record(info),
        bypass: info.bypass_reason.clone(),
        bypass_code: info.bypass_code.clone(),
        agent_inputs: u32::try_from(info.input_count).unwrap_or(u32::MAX),
        idle: None,
        started_at: info.started_at.map(wire_time),
        ended_at: info.ended_at.map(wire_time),
    }
}

/// What [`Workbench::terminal`] answered: a code, and often a text for the person after it.
fn refused(error: String) -> Refusal {
    let (code, text) = error.split_once(':').unwrap_or((&error, ""));
    let text = match text.trim() {
        "" => "The terminal is not in a state for this.",
        text => text,
    };
    match code {
        "terminal_not_found" => Refusal::Gone,
        "terminal_limit" => Refusal::Full,
        "terminal_invalid_arguments" => Refusal::Argument(text.to_owned()),
        "terminal_invalid_state"
        | "terminal_already_started"
        | "terminal_command_changed"
        | "terminal_execution_expired"
        | "terminal_external_process"
        | "terminal_not_running" => Refusal::State(text.to_owned()),
        _ => Refusal::Failed(error),
    }
}

fn wire_bytes(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).map_or(PAGE_BYTES, |text| text.len())
}

fn id_of(info: &Value) -> Result<String> {
    let id = info["id"].as_str().map(str::to_owned);
    id.ok_or_else(|| Refusal::Failed("The terminal has no id.".to_owned()))
}

fn request() -> Value {
    json!(uuid::Uuid::new_v4().to_string())
}

/// One app that follows a command.
pub struct Follow {
    entry: Arc<Execution>,
    moved: watch::Receiver<u64>,
}

impl Follow {
    /// The cursor after the command's last byte.
    pub fn head(&self) -> u64 {
        self.entry.state().output.cursor
    }

    /// At most `most` bytes after cursor `after`, or the end once there are none.
    pub fn next(&mut self, after: u64, most: usize) -> Next {
        self.moved.borrow_and_update();
        let state = self.entry.state();
        if state.info.closed {
            return Next::Exit(None);
        }
        let (bytes, next, truncated) = state.output.read(after, most.max(1));
        if !bytes.is_empty() {
            return Next::Output {
                at: next - bytes.len() as u64,
                bytes,
                truncated,
            };
        }
        match live(&state.info.status) {
            true => Next::Nothing,
            false => Next::Exit(exit_code(&state.info)),
        }
    }

    /// Until the command did something since [`Follow::next`].
    pub async fn moved(&mut self) {
        let _ = self.moved.changed().await;
    }
}

impl Execution {
    pub(super) fn resize(&self, cols: u16, rows: u16) {
        let mut state = self.state();
        state.size = (cols.clamp(2, 500), rows.clamp(1, 300));
        if let Some(control) = &state.control {
            let _ = control.send(process::Control::Resize(state.size.0, state.size.1));
        }
        self.moves();
    }
}

impl Workbench {
    /// Whether this host's agents share their commands with the person.
    pub fn shares_commands(&self) -> bool {
        self.config().terminal
    }

    /// The command, which can be off the list.
    fn shared_command(&self, session: &str, id: &str) -> Result<Arc<Execution>> {
        let scope = self.config().scope;
        let terminals = &self.inner.terminals;
        terminals.context(&scope, self.inner.host.session_choice_identity());
        let entry = terminals.find(&scope, session, id).map_err(refused)?;
        match entry.state().info.closed {
            true => Err(Refusal::Gone),
            false => Ok(entry.clone()),
        }
    }

    fn listed_command(&self, session: &str, id: &str) -> Result<Arc<Execution>> {
        let entry = self.shared_command(session, id)?;
        match entry.state().info.deleted {
            true => Err(Refusal::Gone),
            false => Ok(entry.clone()),
        }
    }

    /// The command as it is now.
    pub fn session_command(&self, session: &str, id: &str) -> Result<Terminal> {
        let entry = self.listed_command(session, id)?;
        let state = entry.state();
        Ok(terminal(&state.info, state.size, state.output.cursor))
    }

    /// A page of the session's shared commands, the oldest first, and the cursor of the next page. The first page has
    /// every command that is open, and each page at most `limit` that ended. `Gone`: `cursor` is no page's end. It
    /// reads the store: call it off the async threads.
    pub fn session_commands(
        &self,
        session: &str,
        cursor: Option<&str>,
        limit: Option<u32>,
    ) -> Result<(Vec<Terminal>, Option<String>)> {
        let scope = self.config().scope;
        let terminals = &self.inner.terminals;
        terminals.context(&scope, self.inner.host.session_choice_identity());
        let known = terminals.history(&scope, session).map_err(refused)?;
        let running: HashMap<String, ((u16, u16), u64)> = {
            let registry = terminals.0.lock().unwrap_or_else(|p| p.into_inner());
            let mine = registry.entries.iter().filter(|entry| entry.thread == session);
            mine.map(|entry| {
                let state = entry.state();
                (state.info.id.clone(), (state.size, state.output.cursor))
            })
            .collect()
        };
        // The cursor is the last page's oldest command that ended. It can be off the list by now.
        let older = match cursor {
            None => known.len(),
            Some(cursor) => known.iter().position(|info| info.id == cursor).ok_or(Refusal::Gone)?,
        };
        let most = limit.map_or(LISTED, |limit| (limit as usize).clamp(1, LISTED));
        let (mut ended, mut bytes, mut last, mut next) = (0, 0, None, None);
        let mut shown = Vec::new();
        for info in known[..older].iter().rev().filter(|info| !info.closed && !info.deleted) {
            let open = live(&info.status);
            if open && cursor.is_some() || !open && next.is_some() {
                continue;
            }
            let (size, head) = running.get(&info.id).copied().unwrap_or((SIZE, 0));
            let command = terminal(info, size, head);
            if !open {
                bytes += wire_bytes(&command);
                if ended == most || ended > 0 && bytes > PAGE_BYTES {
                    next.clone_from(&last);
                    continue;
                }
                ended += 1;
                last = Some(info.id.clone());
            }
            shown.push(command);
        }
        shown.reverse();
        Ok((shown, next))
    }

    /// What the agent typed in a shell, the last inputs of it. It reads the store: call it off the async threads.
    pub fn agent_inputs(&self, session: &str, id: &str) -> Result<ListAgentInputsAnswer> {
        let info = self.listed_command(session, id)?.info();
        let typed = self.store().terminal_submissions(&info.id).map_err(refused)?;
        let mut bytes = 0;
        let mut inputs: Vec<AgentInput> = typed
            .into_iter()
            .rev()
            .map(|text| AgentInput { text })
            .take_while(|input| {
                bytes += wire_bytes(input);
                bytes <= PAGE_BYTES
            })
            .collect();
        inputs.reverse();
        Ok(ListAgentInputsAnswer {
            truncated: info.input_count > inputs.len() as u64,
            inputs,
        })
    }

    pub fn follow_command(&self, session: &str, id: &str) -> Result<Follow> {
        let entry = self.listed_command(session, id)?;
        let moved = entry.moved.subscribe();
        Ok(Follow { entry, moved })
    }

    async fn on_command(&self, session: &str, op: &str, id: &str, args: Value) -> Result<Value> {
        let mut args = match args {
            Value::Object(args) => args,
            _ => Map::new(),
        };
        args.retain(|_, value| !value.is_null());
        args.insert("id".into(), id.into());
        let done = self.terminal(session, op, Value::Object(args), true).await;
        done.map_err(refused)
    }

    pub async fn change_command(&self, session: &str, id: &str, change: TerminalChange) -> Result<Terminal> {
        let entry = match change {
            TerminalChange::Restore => self.shared_command(session, id)?,
            _ => self.listed_command(session, id)?,
        };
        let info = entry.info();
        let wrong = || {
            Err(Refusal::State(format!(
                "The terminal is {}.",
                state(&info.status).as_str()
            )))
        };
        let (op, args) = match change {
            TerminalChange::Rename { title } => ("rename", json!({"name": title})),
            TerminalChange::Restore => ("restore", Value::Null),
            _ if is_record(&info) => return wrong(),
            TerminalChange::Run {
                command,
                expected,
                private,
            } if info.status == "awaitingUser" => {
                let command = command.or_else(|| expected.clone());
                (
                    "execute",
                    json!({"command": command, "expected_command": expected, "private": private}),
                )
            }
            TerminalChange::Decline => ("decline", Value::Null),
            TerminalChange::Stop if runs(&info) => ("stop", Value::Null),
            TerminalChange::Take if runs(&info) => ("take", Value::Null),
            TerminalChange::Return if runs(&info) => ("return", Value::Null),
            TerminalChange::Hide => ("private", Value::Null),
            TerminalChange::Share { result: None } => ("unhide", Value::Null),
            TerminalChange::Share { result } => ("share", json!({"result": result})),
            TerminalChange::Background { on } => ("move", json!({"waits": !on})),
            TerminalChange::AskAgain { command } if info.status == "declined" => {
                let args = json!({
                    "review_of": id,
                    "request_id": request(),
                    "command": command.unwrap_or(info.command),
                    "reason": info.reason,
                });
                let asked = self.on_command(session, "request_user", id, args).await?;
                return self.session_command(session, &id_of(&asked)?);
            }
            _ => return wrong(),
        };
        self.on_command(session, op, id, args).await?;
        self.session_command(session, id)
    }

    /// Runs `command` for the person, or opens a shell, where the agent can read it.
    pub async fn open_command(&self, session: &str, size: (u16, u16), command: Option<&str>) -> Result<Terminal> {
        let args = json!({
            "request_id": request(),
            "command": command,
            "cols": size.0,
            "rows": size.1,
        });
        let op = if command.is_some() { "run" } else { "stage_shell" };
        let opened = self.terminal(session, op, args, true).await.map_err(refused)?;
        let id = id_of(&opened)?;
        if command.is_none()
            && let Err(refusal) = self.on_command(session, "execute", &id, Value::Null).await
        {
            // No shell stays that waits for the person.
            let _ = self.on_command(session, "close", &id, Value::Null).await;
            return Err(refusal);
        }
        self.session_command(session, &id)
    }

    /// It waits while the program reads nothing: call it off the async threads.
    pub fn write_command(&self, session: &str, id: &str, keys: &[u8]) -> Result<()> {
        let entry = self.listed_command(session, id)?;
        #[cfg(feature = "core-test-support")]
        if entry.played {
            return entry.echoes(keys);
        }
        for _ in 0..WRITE_TRIES {
            {
                let state = entry.state();
                let input = state.input.as_ref().ok_or(Refusal::Ended)?;
                match input.try_send(keys.to_vec()) {
                    Ok(()) => {
                        entry.persist_result(&state, "inputSubmitted");
                        return Ok(());
                    }
                    Err(mpsc::TrySendError::Disconnected(_)) => return Err(Refusal::Ended),
                    Err(mpsc::TrySendError::Full(_)) => {}
                }
            }
            std::thread::sleep(WRITE_WAIT);
        }
        Err(Refusal::Failed("The program reads no keys now.".to_owned()))
    }

    pub fn resize_command(&self, session: &str, id: &str, cols: u16, rows: u16) -> Result<()> {
        let entry = self.listed_command(session, id)?;
        let open = {
            let state = entry.state();
            live(&state.info.status) && !is_record(&state.info)
        };
        if !open {
            return Err(Refusal::Ended);
        }
        entry.resize(cols, rows);
        Ok(())
    }

    /// Ends a command that runs or waits. One that ended leaves the list, and a restore brings it back.
    pub async fn close_command(&self, session: &str, id: &str) -> Result<()> {
        let status = self.listed_command(session, id)?.info().status;
        let op = if live(&status) { "close" } else { "delete" };
        self.on_command(session, op, id, Value::Null).await.map(drop)
    }
}
