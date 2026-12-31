//! Nexus's own permission ask, for a call that [`super::dispatch_gate`] holds: an `approval` event that Nexus opens in
//! the session, not the agent. It waits in the run's open approvals, so every app answers it as any other
//! (`Workbench::answer_approval`: the desktop, the phone through session sync, a remote host). It offers Allow, Allow
//! for this session and Deny. The run's end closes it, and so does the end of the call that waits.
//!
//! "Allow for this session" holds for the tool in this session until the app quits, across agent restarts.
//!
//! The browser's asks for a site and for a purchase are asks of this kind too ([`Asking`],
//! [`crate::browser_routing::gate`]).

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::oneshot;

use super::{Gate, Server, dispatch_gate};
use crate::browser_routing::{gate as browser_gate, site::Site};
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
pub(crate) const FOR_SESSION: &str = "acceptForSession";

/// "Allow for this session", as an ask's suggestion.
pub(crate) fn for_session() -> PermissionSuggestion {
    PermissionSuggestion {
        kind: FOR_SESSION.into(),
        label: "Allow for this session".into(),
        raw: json!(FOR_SESSION),
    }
}

/// What an ask is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asking {
    /// A call of the tool.
    Tool,
    /// The browser's use of a site. "Allow for this session" and "Always allow in this project" keep it.
    Site(Site),
    /// One purchase in the browser. It is never kept.
    Purchase,
    /// A page that a command the agent ran opens in the person's own tab, such as a sign-in
    /// ([`crate::browser_routing::sign_in`]). It is never kept.
    SignIn,
}

/// One open ask, in the run's open approvals ([`Asked`]): the tool it is about, what it asks, and where the person's
/// answer goes.
pub(crate) struct NexusAsk {
    server: Server,
    tool: String,
    asking: Asking,
    answer: oneshot::Sender<Decision>,
}

/// What Nexus asks the person: the approval card's tool, input, words and choices.
pub(crate) struct Card<'a> {
    pub server: Server,
    pub tool: &'a str,
    pub input: &'a Value,
    pub description: String,
    pub suggestions: Vec<PermissionSuggestion>,
    pub asking: Asking,
}

/// How an ask ended for the call that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answered {
    Allowed,
    Denied,
    /// The run ended first.
    Ended,
    /// Nobody answered in [`ASK_WAIT`].
    Late,
}

/// What Nexus's asks keep for each session until the app quits: the tools of Nexus's own servers that the person
/// allowed for a session, by session id, and the hosts its browser was seen on ([`browser_gate::Hosts`]).
#[derive(Default)]
pub(crate) struct Grants {
    tools: Mutex<HashMap<String, HashSet<(Server, String)>>>,
    pub(crate) browser_hosts: browser_gate::Hosts,
}

impl Grants {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, HashSet<(Server, String)>>> {
        self.tools.lock().unwrap_or_else(|poison| poison.into_inner())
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
        if let Some(Err(error)) = close(self.workbench, self.session, &self.request, Decision::Expired, None) {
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
            let card = Card {
                server,
                tool,
                input,
                description: format!("Nexus asks before the agent uses {tool}."),
                suggestions: vec![for_session()],
                asking: Asking::Tool,
            };
            match ask_person(workbench, session, card).await? {
                Answered::Allowed => Ok(()),
                Answered::Denied => Err(OrchError::new(
                    OrchCode::Declined,
                    format!("The person did not allow {tool}. Do not try it again unless they ask."),
                )),
                Answered::Ended => Err(OrchError::new(
                    OrchCode::Failed,
                    "The run ended before the person answered.",
                )),
                Answered::Late => Err(OrchError::new(
                    OrchCode::Declined,
                    format!("The person did not answer about {tool} in time. Ask them in a message first."),
                )),
            }
        }
    }
}

/// Opens `card` in the session's open approvals and waits for the person's answer, at most [`ASK_WAIT`]. The ask closes
/// when this call ends, answered or not.
pub(crate) async fn ask_person(workbench: &Workbench, session: &str, card: Card<'_>) -> Orch<Answered> {
    let (request, answer) = open(workbench, session, card)?;
    let _open = Open {
        workbench,
        session,
        request,
    };
    Ok(match tokio::time::timeout(ASK_WAIT, answer).await {
        Ok(Ok(Decision::Allow | Decision::AllowSession)) => Answered::Allowed,
        Ok(Ok(Decision::Deny | Decision::Expired)) => Answered::Denied,
        Ok(Err(_)) => Answered::Ended,
        Err(_) => Answered::Late,
    })
}

/// Opens the ask in the session's running agent: its request id, and its answer.
fn open(workbench: &Workbench, session: &str, card: Card<'_>) -> Orch<(String, oneshot::Receiver<Decision>)> {
    const NOT_RUNNING: &str = "The session's agent is not running.";
    let live = workbench
        .live(session)
        .ok_or(OrchError::new(OrchCode::Failed, NOT_RUNNING))?;
    if workbench.record(session)?.summary.side_chat {
        return Err(OrchError::new(OrchCode::Failed, crate::side_chat::ASK_REFUSED));
    }
    let request = format!("nexus_{}", uuid::Uuid::now_v7().simple());
    let name = format!("mcp__{}__{}", card.server.as_str(), card.tool);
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
                input: card.input.clone(),
                owner: None,
                tool_use_id: None,
                at: now_ms(),
                ui: None,
                nexus: Some(NexusAsk {
                    server: card.server,
                    tool: card.tool.to_owned(),
                    asking: card.asking,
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
            input: card.input.clone(),
            description: Some(card.description),
            suggestions: card.suggestions,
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
/// (`Workbench::answer_as_permission`) or one of Nexus's own asks ([`close`]). None: the agent asked. `remember` is the
/// suggestion the person picked.
pub(crate) fn answer_call(
    workbench: &Workbench,
    session: &str,
    request: &str,
    decision: Decision,
    remember: Option<&Value>,
) -> Option<Result<()>> {
    workbench
        .answer_as_permission(session, request, decision)
        .or_else(|| close(workbench, session, request, decision, remember))
}

/// Gives Nexus's ask `request` the person's `decision`. None: it is no ask of Nexus's. "Allow for this session" also
/// holds for the tool's later calls in this session. For the browser's site, `remember` is the suggestion the person
/// picked: "Always allow in this project" keeps the site for the project.
pub(crate) fn close(
    workbench: &Workbench,
    session: &str,
    request: &str,
    decision: Decision,
    remember: Option<&Value>,
) -> Option<Result<()>> {
    let live = workbench.live(session)?;
    let ask = {
        let mut state = live.state();
        state.pending.get(request)?.nexus.as_ref()?;
        state.pending.remove(request)?.nexus?
    };
    if decision == Decision::AllowSession {
        match &ask.asking {
            Asking::Tool => workbench.inner.tool_grants.allow(session, ask.server, &ask.tool),
            Asking::Site(site) => {
                let kept = if browser_gate::for_project(remember) {
                    browser_gate::allow_for_project(workbench, session, site)
                } else {
                    browser_gate::allow_for_session(workbench, session, site)
                };
                if let Err(error) = kept {
                    eprintln!("nexus-workbench: keep the browser's site: {error}");
                }
            }
            Asking::Purchase | Asking::SignIn => {}
        }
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
/// ([`super::dispatch_gate`], [`browser_gate::site_gate`]): a call that runs now is allowed once, one that is refused
/// now is denied, and one that still asks waits. A purchase always waits for the person, and so does a sign-in page,
/// unless the new mode is Plan.
pub(crate) fn settle(workbench: &Workbench, session: &str, live: &Live, mode: PermissionMode) -> Result<()> {
    let settled: Vec<(String, Decision)> = live
        .state()
        .pending
        .iter()
        .filter_map(|(id, asked)| {
            let ask = asked.nexus.as_ref()?;
            let gate = match &ask.asking {
                Asking::Tool => dispatch_gate(mode, ask.server, &ask.tool),
                Asking::Site(_) => browser_gate::site_gate(mode, &ask.tool),
                Asking::Purchase => Gate::Ask,
                Asking::SignIn => super::gate(mode, super::Level::PersonOnly),
            };
            match gate {
                Gate::Run => Some((id.clone(), Decision::Allow)),
                Gate::Refuse(_) => Some((id.clone(), Decision::Deny)),
                Gate::Ask => None,
            }
        })
        .collect();
    for (request, decision) in settled {
        if let Some(closed) = close(workbench, session, &request, decision, None) {
            closed?;
        }
    }
    Ok(())
}
