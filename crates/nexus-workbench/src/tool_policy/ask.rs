//! Nexus's own permission ask, for a call that [`super::dispatch_gate`] holds: an `approval` event that Nexus opens in
//! the session, not the agent. It waits in the run's open approvals, so every app answers it as any other
//! (`Workbench::answer_approval`: the desktop, the phone through session sync, a remote host). It offers Allow, Allow
//! for this session and Deny. The run's end closes it, and so does the end of the call that waits.
//!
//! "Allow for this session" holds for the tool in this session until the app quits, across agent restarts.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::{Gate, Server, dispatch_gate};
use crate::event::{Decision, PermissionMode, PermissionSuggestion, WbEvent};
use crate::linked::{OrchCode, OrchError};
use crate::{Asked, Live, Result, Workbench, now_ms};

/// What the built-in server's relayed gate check says in `tools`, so the app's socket hands it to [`Workbench::gate_tool`].
pub const PERMISSION_TOOLS: &str = "permission";

/// The method of the built-in server's relayed gate check. Its `params` are the tool call's.
pub const PERMISSION_METHOD: &str = "nexus/permission";

/// How long a call waits for the person. Below the tool timeout Nexus gives the agents.
pub const ASK_WAIT: Duration = Duration::from_secs(10 * 60);

type Orch<T> = std::result::Result<T, OrchError>;

/// The suggestion that offers "Allow for this session" on every app: Codex's and Nexus's `acceptForSession`.
const FOR_SESSION: &str = "acceptForSession";

/// One open ask, in the run's open approvals ([`Asked`]): the tool it is about, and where the person's answer goes.
pub(crate) struct NexusAsk {
    server: Server,
    tool: String,
    answer: oneshot::Sender<Decision>,
}

/// The tools of Nexus's own servers that the person allowed for a session, by session id.
#[derive(Default)]
pub(crate) struct Grants(Mutex<HashMap<String, HashSet<(Server, String)>>>);

impl Grants {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashSet<(Server, String)>>> {
        self.0.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    fn allowed(&self, session: &str, server: Server, tool: &str) -> bool {
        self.lock()
            .get(session)
            .is_some_and(|tools| tools.contains(&(server, tool.to_owned())))
    }

    pub(crate) fn allow(&self, session: &str, server: Server, tool: &str) {
        self.lock()
            .entry(session.to_owned())
            .or_default()
            .insert((server, tool.to_owned()));
    }
}

/// Closes an ask that nobody answered when the call that waits for it ends.
struct Open<'a> {
    workbench: &'a Workbench,
    session: &'a str,
    request: String,
}

impl Drop for Open<'_> {
    fn drop(&mut self) {
        if let Some(Err(error)) = close(self.workbench, self.session, &self.request, Decision::Expired) {
            eprintln!("nexus-workbench: close permission ask: {error}");
        }
    }
}

/// Runs Nexus's gate for a call of `tool` of `server` by the session `session`, in the mode in force now: Ok when the
/// call may run. An ask waits for the person's answer, at most [`ASK_WAIT`].
pub(crate) async fn gate(workbench: &Workbench, session: &str, server: Server, tool: &str, input: &Value) -> Orch<()> {
    let record = workbench.record(session)?;
    let mode = workbench.effective_mode(&record)?;
    match dispatch_gate(mode, server, tool) {
        Gate::Run => Ok(()),
        Gate::Refuse(why) => Err(OrchError::new(OrchCode::PlanMode, format!("{tool}: {why}"))),
        Gate::Ask if workbench.inner.tool_grants.allowed(session, server, tool) => Ok(()),
        Gate::Ask => {
            let (request, answer) = open(workbench, session, server, tool, input)?;
            let _open = Open {
                workbench,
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

/// Opens the ask in the session's running agent: its request id, and its answer.
fn open(
    workbench: &Workbench,
    session: &str,
    server: Server,
    tool: &str,
    input: &Value,
) -> Orch<(String, oneshot::Receiver<Decision>)> {
    const NOT_RUNNING: &str = "The session's agent is not running.";
    let live = workbench
        .live(session)
        .ok_or(OrchError::new(OrchCode::Failed, NOT_RUNNING))?;
    if workbench.record(session)?.summary.side_chat {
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
                nexus: Some(NexusAsk {
                    server,
                    tool: tool.to_owned(),
                    answer,
                }),
            },
        );
    }
    let opened = workbench.append_from(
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
        live.state().pending.remove(&request);
        return Err(OrchError::new(OrchCode::Failed, error));
    }
    workbench.refresh_status(session, &live)?;
    Ok((request, answers))
}

/// Gives the person's `decision` on `request` to the call that waits for it, not the agent: an app's
/// (`Workbench::answer_as_permission`) or one of Nexus's own tools ([`close`]). None: the agent asked.
pub(crate) fn answer_call(
    workbench: &Workbench,
    session: &str,
    request: &str,
    decision: Decision,
) -> Option<Result<()>> {
    workbench
        .answer_as_permission(session, request, decision)
        .or_else(|| close(workbench, session, request, decision))
}

/// Gives Nexus's ask `request` the person's `decision`. None: it is no ask of Nexus's. "Allow for this session" also
/// holds for the tool's later calls in this session.
pub(crate) fn close(workbench: &Workbench, session: &str, request: &str, decision: Decision) -> Option<Result<()>> {
    let live = workbench.live(session)?;
    let ask = {
        let mut state = live.state();
        state.pending.get(request)?.nexus.as_ref()?;
        state.pending.remove(request)?.nexus?
    };
    if decision == Decision::AllowSession {
        workbench.inner.tool_grants.allow(session, ask.server, &ask.tool);
    }
    // The call goes on even if the log could not take the line.
    let _ = ask.answer.send(decision);
    let closed = workbench.append_from(
        session,
        &live,
        WbEvent::ApprovalResolved {
            request_id: request.to_owned(),
            decision,
            message: None,
        },
    );
    Some(closed.and_then(|_| workbench.refresh_status(session, &live)))
}

/// Settles Nexus's asks open in the run of `live` by its gate in `mode`, the session's new mode
/// ([`super::dispatch_gate`]): a tool that runs now is allowed once, one that is refused now is denied, and one that
/// still asks waits.
pub(crate) fn settle(workbench: &Workbench, session: &str, live: &Live, mode: PermissionMode) -> Result<()> {
    let settled: Vec<(String, Decision)> = live
        .state()
        .pending
        .iter()
        .filter_map(|(id, asked)| {
            let ask = asked.nexus.as_ref()?;
            match dispatch_gate(mode, ask.server, &ask.tool) {
                Gate::Run => Some((id.clone(), Decision::Allow)),
                Gate::Refuse(_) => Some((id.clone(), Decision::Deny)),
                Gate::Ask => None,
            }
        })
        .collect();
    for (request, decision) in settled {
        if let Some(closed) = close(workbench, session, &request, decision) {
            closed?;
        }
    }
    Ok(())
}
