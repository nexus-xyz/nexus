//! What agents did on this computer, read back from the session log: each tool call with the agent and the permission
//! mode it ran in, whether the person was asked, and what they answered. Every agent's calls read the same, because
//! the workbench logs them all as the same events. For an organization's own records (`nexus policy log`).
//!
//! In the modes that ask, Nexus's own terminal asks about a command, not the agent: the session log has the call and no
//! ask. What the person did there comes from the terminal's history ([`TerminalCommand`]).
//!
//! It holds no conversation: no message, no session title and no tool output. What a call acted on (its command, path
//! or address) is in [`What::Tool::target`], for the caller to leave out.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::driver::answers_ask;
use crate::event::{Decision, NoticeKind, PermissionMode, SessionAgent, StoredEvent, ThreadSummary, WbEvent};
use crate::harness::harness;

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    /// Epoch ms.
    pub at: i64,
    pub session: String,
    pub agent: SessionAgent,
    /// The session's mode at the time. None: the log does not say, for the actions before a session's first mode
    /// change, which records only the mode it changed to.
    pub mode: Option<PermissionMode>,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum What {
    /// The agent called a tool, or asked to.
    Tool {
        tool: String,
        /// Whether Nexus asked the person. False: the agent acted under its mode and its own rules, or was refused
        /// before anyone was asked. None: nothing here says. The terminal's history does not have the call, or Nexus
        /// may have asked on a card of its own.
        asked: Option<bool>,
        /// The answer to the ask. None: there was no ask, or it is still open.
        decision: Option<Decision>,
        /// Who gave the answer. None: nobody did.
        decided_by: Option<DecidedBy>,
        /// Whether the call ended in an error. None: it has no result.
        failed: Option<bool>,
        /// The command, path or address it acted on, when its input names one.
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
    },
    /// The session changed to the mode in [`Action::mode`].
    ModeChanged,
    /// The session changed to the agent in [`Action::agent`].
    AgentChanged,
    /// The organization's limit lowered the session from `from` to the mode in [`Action::mode`].
    LimitApplied { from: PermissionMode },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DecidedBy {
    Person,
    /// The session's mode: it changed after the person was asked to one in which Nexus answers, or it runs no commands.
    Mode,
}

/// A command in the shared terminal's history ([`crate::store::Reader::terminal_commands`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalCommand {
    /// The id that the agent's call gave it. A retry has the same one, and attaches to the same command.
    pub request_id: String,
    /// The command as the agent sent it.
    pub sent: String,
    /// The command as it stands. The person can edit it before they run it.
    pub command: String,
    /// An interactive shell, which has no command of its own.
    pub shell: bool,
    pub answer: TerminalAnswer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalAnswer {
    /// It started without a question: the mode allows it.
    NotAsked,
    Waiting,
    /// The person pressed Run.
    Run,
    Declined,
    /// It stopped waiting without an answer, as when Nexus closed.
    Cancelled,
    /// Plan mode runs no commands.
    Refused,
}

/// The actions in `events`, a whole session's log in order. Each tool call is one action, at the time it started.
/// `terminal` is the session's terminal history.
pub fn actions(session: &ThreadSummary, events: &[StoredEvent], terminal: &[TerminalCommand]) -> Vec<Action> {
    let (agent, mode) = start(session, events);
    let mut fold = Fold {
        session: &session.id,
        agent,
        mode,
        actions: Vec::new(),
        calls: HashMap::new(),
        asks: HashMap::new(),
        sent: Vec::new(),
    };
    for stored in events {
        fold.read(stored);
    }
    for (at, sent) in std::mem::take(&mut fold.sent) {
        sent.answer(&mut fold.actions[at], terminal);
    }
    fold.actions
}

/// A call that sent a command to the shared terminal.
struct Sent {
    request_id: Option<String>,
    /// None: it opened a shell.
    command: Option<String>,
    /// `terminal_request_user`, which asks in every mode.
    always_asks: bool,
}

impl Sent {
    fn of(tool: &str, input: &Value) -> Option<Sent> {
        let name = terminal_tool(tool)?;
        if !matches!(name, "terminal_run" | "terminal_open" | "terminal_request_user") {
            return None;
        }
        let text = |key: &str| input.get(key).and_then(Value::as_str).map(String::from);
        Some(Sent {
            request_id: text("request_id"),
            command: text("command").filter(|_| name != "terminal_open"),
            always_asks: name == "terminal_request_user",
        })
    }

    /// Writes what the terminal's history says about the call. It counts for more than an ask in the session log: the
    /// terminal asks last.
    fn answer(self, action: &mut Action, terminal: &[TerminalCommand]) {
        let mode = action.mode;
        let What::Tool {
            asked,
            decision,
            decided_by,
            failed,
            target,
            ..
        } = &mut action.what
        else {
            return;
        };
        // An id that already named another command is refused, so the command must match too.
        let found = terminal.iter().rev().find(|known| {
            self.request_id.as_ref() == Some(&known.request_id)
                && if known.shell {
                    self.command.is_none()
                } else {
                    self.command.as_ref() == Some(&known.sent)
                }
        });
        let Some(found) = found else {
            // A call that failed never reached the person. Any other may have, in a mode that asks.
            let may_ask = self.always_asks || !mode.is_some_and(PermissionMode::allows_unasked);
            if may_ask && *failed != Some(true) {
                (*asked, *decision, *decided_by) = (None, None, None);
            }
            return;
        };
        if !found.shell {
            *target = Some(found.command.clone());
        }
        (*asked, *decision, *decided_by) = match found.answer {
            TerminalAnswer::NotAsked => return,
            TerminalAnswer::Waiting => (Some(true), None, None),
            TerminalAnswer::Run => (Some(true), Some(Decision::Allow), Some(DecidedBy::Person)),
            TerminalAnswer::Declined => (Some(true), Some(Decision::Deny), Some(DecidedBy::Person)),
            TerminalAnswer::Cancelled => (Some(true), Some(Decision::Expired), None),
            TerminalAnswer::Refused => (Some(false), Some(Decision::Deny), Some(DecidedBy::Mode)),
        };
    }
}

/// The one of `names` that `tool` is, under any agent's name for a Nexus tool. No other server can take Nexus's name
/// (`mcp_servers::identity`).
fn nexus_tool<'a>(tool: &'a str, names: &[&str]) -> Option<&'a str> {
    let joined = tool
        .strip_prefix(crate::orchestra::SERVER)
        .map(|rest| rest.trim_start_matches('_'));
    [joined, crate::orchestra::logged_app_tool(tool)]
        .into_iter()
        .flatten()
        .find(|name| names.contains(name))
}

fn terminal_tool(tool: &str) -> Option<&str> {
    nexus_tool(tool, &crate::terminal::NAMES)
}

/// Whether Nexus may ask the person about `tool` on a card of its own. It keeps neither the card nor the answer
/// (`session_choice`, `app_actions::confirm`), so the session log can't say what the person did.
fn asks_on_a_card(tool: &str) -> bool {
    nexus_tool(tool, &[crate::orchestra::tools::START, crate::orchestra::actions::DO]).is_some()
}

/// Whether Nexus answers `agent`'s ask about a terminal tool by itself in `mode`, because its terminal then asks or
/// refuses (`terminal::defer_review`).
fn terminal_asks(agent: SessionAgent, mode: PermissionMode, tool: &str) -> bool {
    agent == SessionAgent::Claude
        && !mode.allows_unasked()
        && crate::orchestra::claude_terminal_operation(tool).is_some()
}

/// The agent and the mode the session started in: the saved ones, unless the log says that they changed since.
fn start(session: &ThreadSummary, events: &[StoredEvent]) -> (SessionAgent, Option<PermissionMode>) {
    let agent = events.iter().find_map(|stored| match &stored.event {
        WbEvent::AgentSwitched { from, .. } => Some(*from),
        _ => None,
    });
    let changed = events.iter().find_map(|stored| match &stored.event {
        WbEvent::ModeChanged { .. } => Some(None),
        event => match event.notice_kind()? {
            NoticeKind::OrgLimit { from, .. } => Some(Some(from)),
            _ => None,
        },
    });
    (
        agent.unwrap_or(session.agent),
        changed.unwrap_or(Some(session.permission_mode)),
    )
}

struct Fold<'a> {
    session: &'a str,
    agent: SessionAgent,
    mode: Option<PermissionMode>,
    actions: Vec<Action>,
    /// The open tool calls, by the agent's id for the call: their place in `actions`.
    calls: HashMap<String, usize>,
    /// The open asks, by request id.
    asks: HashMap<String, usize>,
    /// The calls that sent a command to the terminal: their place in `actions`.
    sent: Vec<(usize, Sent)>,
}

impl Fold<'_> {
    fn read(&mut self, stored: &StoredEvent) {
        match &stored.event {
            WbEvent::Tool { id, name, input, .. } => {
                // An agent may ask about a call before it logs the call.
                if !self.calls.contains_key(id) {
                    let at = self.tool(stored.at, name, input);
                    self.calls.insert(id.clone(), at);
                }
            }
            WbEvent::Approval {
                request_id,
                tool_use_id,
                tool,
                input,
                ..
            } => {
                let known = tool_use_id.as_ref().and_then(|id| self.calls.get(id).copied());
                let at = known.unwrap_or_else(|| self.tool(stored.at, tool, input));
                if let Some(id) = tool_use_id {
                    self.calls.insert(id.clone(), at);
                }
                self.asks.insert(request_id.clone(), at);
                if let What::Tool { asked, .. } = &mut self.actions[at].what {
                    *asked = Some(true);
                }
            }
            WbEvent::ApprovalResolved {
                request_id,
                decision: answer,
                ..
            } => {
                let Some(at) = self.asks.remove(request_id) else { return };
                let (agent, mode) = (self.agent, self.mode);
                if let What::Tool {
                    tool,
                    decision,
                    decided_by,
                    ..
                } = &mut self.actions[at].what
                {
                    *decision = Some(*answer);
                    *decided_by = match answer {
                        Decision::Expired => None,
                        Decision::Allow
                            if mode.is_some_and(|mode| {
                                answers_ask(agent, mode, tool) || terminal_asks(agent, mode, tool)
                            }) =>
                        {
                            Some(DecidedBy::Mode)
                        }
                        _ => Some(DecidedBy::Person),
                    };
                }
            }
            WbEvent::ToolResult { id, is_error, .. } => {
                if let Some(at) = self.calls.remove(id)
                    && let What::Tool { failed, .. } = &mut self.actions[at].what
                {
                    *failed = Some(*is_error);
                }
            }
            WbEvent::ModeChanged { mode, .. } => {
                self.mode = Some(*mode);
                self.push(stored.at, What::ModeChanged);
            }
            WbEvent::AgentSwitched { to, .. } => {
                self.agent = *to;
                // The switch does not log a mode. One that the new agent does not offer is not the one it runs in.
                self.mode = self.mode.filter(|mode| harness(*to).offered_modes().contains(mode));
                self.push(stored.at, What::AgentChanged);
            }
            event => {
                if let Some(NoticeKind::OrgLimit { from, to }) = event.notice_kind() {
                    self.mode = Some(to);
                    self.push(stored.at, What::LimitApplied { from });
                }
            }
        }
    }

    fn tool(&mut self, at: i64, name: &str, input: &Value) -> usize {
        let at = self.push(
            at,
            What::Tool {
                tool: name.into(),
                asked: (!asks_on_a_card(name)).then_some(false),
                decision: None,
                decided_by: None,
                failed: None,
                target: target(input),
            },
        );
        self.sent.extend(Sent::of(name, input).map(|sent| (at, sent)));
        at
    }

    fn push(&mut self, at: i64, what: What) -> usize {
        self.actions.push(Action {
            at,
            session: self.session.into(),
            agent: self.agent,
            mode: self.mode,
            what,
        });
        self.actions.len() - 1
    }
}

/// What a call acts on, under the names the agents give it.
fn target(input: &Value) -> Option<String> {
    let text = |value: &Value| match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(words) => {
            let words: Option<Vec<&str>> = words.iter().map(Value::as_str).collect();
            words.map(|words| words.join(" "))
        }
        _ => None,
    };
    ["command", "file_path", "filePath", "path", "url"]
        .iter()
        .find_map(|key| text(input.get(key)?))
        .filter(|target| !target.is_empty())
}

#[cfg(test)]
#[path = "action_log_tests.rs"]
mod tests;
