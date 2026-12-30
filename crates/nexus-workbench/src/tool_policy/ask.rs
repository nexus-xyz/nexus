//! Nexus's own permission ask, for a call that [`super::dispatch_gate`] holds: an `approval` event that Nexus opens in
//! the session, not the agent. It waits in the run's open approvals, so every app answers it as any other
//! (`Workbench::answer_approval`: the desktop, the phone through session sync, a remote host). It offers Allow, Allow
//! for this session and Deny. The run's end closes it, and so does the end of the call that waits.
//!
//! "Allow for this session" holds for the tool in this session until the app quits, across agent restarts.

use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::{Gate, Server, dispatch_gate};
use crate::event::{Decision, PermissionMode, PermissionSuggestion, WbEvent};
use crate::linked::{OrchCode, OrchError};
use crate::{Asked, Result, Workbench, now_ms};

/// What the built-in server's relayed gate check says in `tools`, so the app's socket hands it to [`Workbench::gate_tool`].
pub const PERMISSION_TOOLS: &str = "permission";

/// The method of the built-in server's relayed gate check. Its `params` are the tool call's.
pub const PERMISSION_METHOD: &str = "nexus/permission";

/// How long a call waits for the person. Below the tool timeout Nexus gives the agents.
pub const ASK_WAIT: Duration = Duration::from_secs(10 * 60);

type Orch<T> = std::result::Result<T, OrchError>;

/// The suggestion that offers "Allow for this session" on every app: Codex's and Nexus's `acceptForSession`.
const FOR_SESSION: &str = "acceptForSession";

/// One open ask: the tool it is about, and where the person's answer goes.
pub(crate) struct NexusAsk {
    server: Server,
    tool: String,
    answer: oneshot::Sender<Decision>,
}

/// Closes an ask that nobody answered when the call that waits for it ends.
struct Open<'a> {
    workbench: &'a Workbench,
    session: &'a str,
    request: String,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        if let Some(Err(error)) = self
            .workbench
            .close_nexus_ask(self.session, &self.request, Decision::Expired)
        {
            eprintln!("nexus-workbench: close permission ask: {error}");
        }
    }
}

impl Workbench {
    /// Runs Nexus's gate for a call of `tool` of `server` by the session `session`, in the mode in force now: Ok when
    /// the call may run. An ask waits for the person's answer, at most [`ASK_WAIT`].
    pub async fn gate_tool(&self, session: &str, server: Server, tool: &str, input: &Value) -> Orch<()> {
        let record = self.record(session)?;
        let mode = self.effective_mode(&record)?;
        match dispatch_gate(mode, server, tool) {
            Gate::Run => Ok(()),
            Gate::Refuse(why) => Err(OrchError::new(OrchCode::PlanMode, format!("{tool}: {why}"))),
            Gate::Ask if self.allowed_for_session(session, server, tool) => Ok(()),
            Gate::Ask => {
                let (request, answer) = self.open_nexus_ask(session, server, tool, input)?;
                let _open = Open {
                    workbench: self,
                    session,
                    request,
                };
                match tokio::time::timeout(ASK_WAIT, answer).await {
                    Ok(Ok(Decision::Allow | Decision::AllowSession)) => Ok(()),
                    Ok(Ok(Decision::Deny | Decision::Expired)) => Err(OrchError::new(
                        OrchCode::Declined,
                        format!("The person did not allow {tool}. Do not try it again unless they ask."),
                    )),
                    Ok(Err(_)) => Err(OrchError::new(
                        OrchCode::Failed,
                        "The run ended before the person answered.",
                    )),
                    Err(_) => Err(OrchError::new(
                        OrchCode::Declined,
                        format!("The person did not answer about {tool} in time. Ask them in a message first."),
                    )),
                }
            }
        }
    }

    /// The mode a session's tools run in now: its own mode in force, never above the sessions it was started under.
    pub(crate) fn effective_mode(&self, record: &crate::store::ThreadRecord) -> Orch<PermissionMode> {
        let mode = self.mode_in_force(record);
        Ok(self
            .mode_ceiling_of(&record.summary.id)?
            .map_or(mode, |ceiling| mode.lower(ceiling)))
    }

    fn allowed_for_session(&self, session: &str, server: Server, tool: &str) -> bool {
        let grants = self
            .inner
            .tool_grants
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        grants
            .get(session)
            .is_some_and(|tools| tools.contains(&(server, tool.to_owned())))
    }

    pub(crate) fn allow_for_session(&self, session: &str, server: Server, tool: &str) {
        let mut grants = self
            .inner
            .tool_grants
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        grants
            .entry(session.to_owned())
            .or_default()
            .insert((server, tool.to_owned()));
    }

    /// Opens the ask in the session's running agent: its request id, and its answer.
    fn open_nexus_ask(
        &self,
        session: &str,
        server: Server,
        tool: &str,
        input: &Value,
    ) -> Orch<(String, oneshot::Receiver<Decision>)> {
        const NOT_RUNNING: &str = "The session's agent is not running.";
        let live = self
            .live(session)
            .ok_or(OrchError::new(OrchCode::Failed, NOT_RUNNING))?;
        if self.record(session)?.summary.side_chat {
            return Err(OrchError::new(OrchCode::Failed, crate::side_chat::ASK_REFUSED));
        }
        let request = format!("nexus_{}", uuid::Uuid::now_v7().simple());
        let name = format!("mcp__{}__{tool}", server.as_str());
        let (answer, answers) = oneshot::channel();
        {
            let mut state = live.state();
            if state.done {
                return Err(OrchError::new(OrchCode::Failed, NOT_RUNNING));
            }
            state.pending.insert(
                request.clone(),
                Asked {
                    deny_only: false,
                    tool: name.clone(),
                    input: input.clone(),
                    owner: None,
                    tool_use_id: None,
                    at: now_ms(),
                    ui: None,
                },
            );
            state.nexus_asks.insert(
                request.clone(),
                NexusAsk {
                    server,
                    tool: tool.to_owned(),
                    answer,
                },
            );
        }
        let opened = self.append_from(
            session,
            &live,
            WbEvent::Approval {
                request_id: request.clone(),
                tool_use_id: None,
                tool: name,
                input: input.clone(),
                description: Some(format!("Nexus asks before the agent uses {tool}.")),
                suggestions: vec![PermissionSuggestion {
                    kind: FOR_SESSION.into(),
                    label: "Allow for this session".into(),
                    raw: json!(FOR_SESSION),
                }],
                parent: None,
                feature: None,
            },
        );
        if let Err(error) = opened {
            let mut state = live.state();
            state.pending.remove(&request);
            state.nexus_asks.remove(&request);
            return Err(OrchError::new(OrchCode::Failed, error));
        }
        self.refresh_status(session, &live)?;
        Ok((request, answers))
    }

    /// Gives Nexus's ask `request` the person's `decision`. None: it is no ask of Nexus's. "Allow for this session"
    /// also holds for the tool's later calls in this session.
    pub(crate) fn close_nexus_ask(&self, session: &str, request: &str, decision: Decision) -> Option<Result<()>> {
        let live = self.live(session)?;
        let ask = {
            let mut state = live.state();
            let ask = state.nexus_asks.remove(request)?;
            state.pending.remove(request);
            ask
        };
        if decision == Decision::AllowSession {
            self.allow_for_session(session, ask.server, &ask.tool);
        }
        // The call goes on even if the log could not take the line.
        let _ = ask.answer.send(decision);
        let closed = self.append_from(
            session,
            &live,
            WbEvent::ApprovalResolved {
                request_id: request.to_owned(),
                decision,
                message: None,
            },
        );
        Some(closed.and_then(|_| self.refresh_status(session, &live)))
    }

    /// The asks of Nexus's that are open in the run of `live`, with the gate that each one's tool has in `mode`.
    pub(crate) fn nexus_asks_in(live: &crate::Live, mode: PermissionMode) -> Vec<(String, Gate)> {
        live.state()
            .nexus_asks
            .iter()
            .map(|(id, ask)| (id.clone(), dispatch_gate(mode, ask.server, &ask.tool)))
            .collect()
    }
}
