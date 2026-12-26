//! A session's terminals (the `terminals` feature). A terminal runs any command, so every operation here is internal
//! and only the session's owner may call it.
//!
//! Output is a stream of bytes. A cursor is a place in it: the number of bytes before that place. An app keeps the
//! cursor after its last byte, and watches again from there. The server keeps the last `limits.terminalKeptBytes`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::envelope::{Push, SubId};
use crate::open_enum;
use crate::session::{Lagged, SubscriptionEnded};
use crate::wire::{Bytes, Time};

/// One terminal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Terminal {
    pub id: String,
    pub kind: TerminalKind,
    pub title: String,
    pub state: TerminalState,
    pub cols: u16,
    pub rows: u16,
    /// Whose keys it takes now.
    pub driver: TerminalDriver,
    /// The person hides it from the agent.
    #[serde(default)]
    pub private: bool,
    /// The cursor after its last byte.
    pub head: Bytes,
    pub created_at: Time,
    /// Once it ended. Absent when a signal ended it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The whole command it runs. Absent for a shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Why the agent asks for the command, in its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The folder it started in: its full path on the session's computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// A shared command that the agent does not wait for, such as a dev server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    /// The person asked it to stop, and it still runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopping: bool,
    /// It is private, and the agent got the `result` of the last `share`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// Only a record: the agent's own tools ran the command, or the engine restarted since. It has no output, and takes
    /// only `rename`, `restore` and `closeTerminal`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub record: bool,
    /// Why the agent ran it with its own tools and not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bypass: Option<String>,
    /// The same as a code, such as `agent_own_shell`. Only from a server with the `commandHistory` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bypass_code: Option<String>,
    /// How many times the agent typed in it. `listAgentInputs` has the text. Only from a server with the
    /// `commandHistory` feature.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub agent_inputs: u32,
    /// Whether the person's own shell waits at its prompt, with no program running in it. Only for a shell that runs, from
    /// a server with the `terminalList` feature.
    ///
    /// Missing when the server cannot tell, as on Windows. Then never close the shell as an idle one: it can run
    /// something, so ask the person first. On macOS, `true` can miss a job in the background, and everywhere it can miss
    /// a loop of the shell's own commands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle: Option<bool>,
    /// When its process started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Time>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

open_enum! {
    pub enum TerminalKind {
        /// The person's own shell, or a command the person runs in one.
        Shell = "shell",
        /// A command, or a shell, that the agent and the person share.
        Command = "command",
    }
}

open_enum! {
    /// Where a terminal is. `awaitingUser`, `starting` and `running` are not final.
    pub enum TerminalState {
        /// A command that waits for the person to run or decline it.
        AwaitingUser = "awaitingUser",
        Starting = "starting",
        Running = "running",
        Completed = "completed",
        Failed = "failed",
        Interrupted = "interrupted",
        Declined = "declined",
        Cancelled = "cancelled",
        /// The session's mode refused the command.
        Denied = "denied",
        /// The engine restarted, and cannot say how the command ended.
        Lost = "lost",
    }
}

open_enum! {
    pub enum TerminalDriver {
        Person = "person",
        Agent = "agent",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListTerminalsArgs {
    pub session: String,
    /// The `next` of the page before. Only for a server with the `commandHistory` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// The most shared commands that ended, at most 200. Only for a server with the `commandHistory` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// The first page has every open terminal, and the shared commands that ended last. Each later page has the commands
/// that ended and are older. A page starts with its oldest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListTerminalsAnswer {
    pub terminals: Vec<Terminal>,
    /// The cursor of the next page. Absent on the last page, and from a server without the `commandHistory` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// `terminalsChanged`: the first push carries `reset` and the first page of `listTerminals`. Later pushes carry the
/// terminals to add or replace, and `removed` ids. Output alone moves `head` and sends nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalsChanged {
    pub session: String,
    #[serde(default)]
    pub reset: bool,
    /// More pushes of the same change follow at once.
    #[serde(default)]
    pub more: bool,
    #[serde(default)]
    pub terminals: Vec<Terminal>,
    /// Closed, or a command that ended and is no longer among the last ones of the first page.
    #[serde(default)]
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListAgentInputsArgs {
    pub session: String,
    pub terminal: String,
}

/// The last inputs, the oldest first. What the person types is never in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListAgentInputsAnswer {
    pub inputs: Vec<AgentInput>,
    /// The agent typed more before these.
    #[serde(default)]
    pub truncated: bool,
}

/// One time that the agent typed. It says what the agent sent, not that a command ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentInput {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenTerminalArgs {
    pub session: String,
    pub cols: u16,
    pub rows: u16,
    /// Runs this one command in the person's login shell, and ends with it. Absent: a shell. Only for a server with the
    /// `sharedCommands` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The agent can read it: it is of kind `command`. Only for a server with the `sharedCommands` feature.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    pub idempotency_key: String,
}

/// The answer that gives the terminal after the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalAnswer {
    pub terminal: Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchTerminalArgs {
    pub session: String,
    pub terminal: String,
    /// The cursor after the last byte the app has, or 0 for none. Past the last byte: `invalid_request`.
    #[serde(default)]
    pub after: Bytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchTerminalAnswer {
    pub sub: SubId,
    /// The cursor after the terminal's last byte when the watch began.
    pub head: Bytes,
}

/// `terminalOutput`: the next bytes, at most `limits.terminalOutputBytes`. Each push starts where the one before ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TerminalOutput {
    pub terminal: String,
    /// The cursor of the first byte in `data`.
    pub at: Bytes,
    /// The bytes, in base64. A push can end inside a character.
    pub data: String,
    /// The server no longer keeps some bytes between the app's cursor and `at`. Clear the screen first.
    #[serde(default)]
    pub truncated: bool,
}

/// `terminalExit`: the terminal ended, after its last output. The subscription ends too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TerminalExit {
    pub terminal: String,
    /// `null` when a signal ended it, when it was closed, or when it never ran.
    #[serde(default)]
    pub exit_code: Option<i32>,
}

impl TerminalOutput {
    /// The cursor after the push's last byte.
    pub fn end(&self) -> Bytes {
        let digits = self.data.trim_end_matches('=').len() as u64;
        Bytes(self.at.0 + digits * 3 / 4)
    }
}

/// A push on a `watchTerminal` subscription.
#[derive(Debug, Clone, PartialEq)]
pub enum TerminalPush {
    Output(TerminalOutput),
    Exit(TerminalExit),
    Lagged(Lagged),
    Ended(SubscriptionEnded),
}

impl TerminalPush {
    /// Reads a push. `None`: a push this version does not know, which an app ignores.
    pub fn read(push: Push) -> Result<Option<Self>, serde_json::Error> {
        let payload = push.payload;
        Ok(Some(match push.event.as_str() {
            "terminalOutput" => TerminalPush::Output(serde_json::from_value(payload)?),
            "terminalExit" => TerminalPush::Exit(serde_json::from_value(payload)?),
            "lagged" => TerminalPush::Lagged(serde_json::from_value(payload)?),
            "subscriptionEnded" => TerminalPush::Ended(serde_json::from_value(payload)?),
            _ => return Ok(None),
        }))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WriteTerminalArgs {
    pub session: String,
    pub terminal: String,
    /// The keys, in base64. At most `limits.terminalWriteBytes` before encoding.
    pub data: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResizeTerminalArgs {
    pub session: String,
    pub terminal: String,
    pub cols: u16,
    pub rows: u16,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloseTerminalArgs {
    pub session: String,
    pub terminal: String,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeTerminalArgs {
    pub session: String,
    pub terminal: String,
    pub change: TerminalChange,
    pub idempotency_key: String,
}

/// What to do to a shared command. A change its state does not allow gets `terminal_wrong_state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TerminalChange {
    /// Runs a command that waits for the person. `command` replaces its text.
    Run {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        /// The text the person read. With another text by now, it does not run: `terminal_wrong_state`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected: Option<String>,
        /// Hides it from the agent from the start.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        private: bool,
    },
    /// Hangs up a running command.
    Stop,
    /// The person takes the keys.
    Take,
    /// The agent gets the keys back.
    Return,
    /// Shares a private terminal with the agent again. With no `result`, the agent reads what it prints from now on,
    /// and never what it printed while it was private.
    Share {
        /// The agent gets this text and nothing else, and the terminal stays private.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
    },
    /// Hides it from the agent. The person takes the keys.
    Hide,
    /// Refuses a command that waits for the person.
    Decline,
    /// Works for a shell too.
    Rename { title: String },
    /// Moves a running command to the background, where the agent does not wait for it, or back.
    Background { on: bool },
    /// Asks the person again about a command they declined. The answer gives a new terminal, which waits for them.
    /// `command` replaces the text.
    AskAgain {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
    /// Brings back a command that `closeTerminal` took off the list after it ended.
    Restore,
}
