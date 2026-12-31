//! The core protocol, version 2 (docs/protocol/README.md), on the host's socket beside version 1.
//!
//! The first frame decides: [`speaks`] sends a hello of a later version than 1 here. The handlers are the workbench's own,
//! as for version 1, and a version 1 client sees no difference. The messages and the types are the crate
//! `nexus-protocol`'s, and its scenarios run against this module (`conformance_tests.rs`).
//!
//! The host trusts the computer's own user, as in version 1: a client that has the host's token gets full access. A
//! hello never signs the host in, and changes none of its settings: the call `signInEngine` does the first.
#![expect(
    clippy::result_large_err,
    reason = "an error is what the client is told, built once for its call and sent at once"
)]

mod actions;
#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod agent_accounts_tests;
#[cfg(test)]
mod agent_installs_tests;
mod agent_work;
#[cfg(test)]
mod agent_work_tests;
pub(crate) mod agents;
#[cfg(test)]
mod agents_tests;
#[cfg(test)]
mod bare_machine;
mod calls;
#[cfg(test)]
mod cloud_projects_tests;
mod commands;
#[cfg(test)]
mod commands_tests;
#[cfg(test)]
mod conformance_tests;
mod custom_agents;
#[cfg(all(test, target_os = "linux"))]
mod custom_agents_tests;
mod engine_settings;
#[cfg(test)]
mod engine_settings_tests;
mod engine_update;
#[cfg(test)]
mod engine_update_tests;
mod extras;
#[cfg(test)]
mod extras_tests;
#[cfg(test)]
mod full_workspace_tests;
#[cfg(test)]
mod fuzz_tests;
mod git_setup;
#[cfg(test)]
mod independence_tests;
mod mcp_servers;
#[cfg(test)]
mod mcp_servers_tests;
#[cfg(test)]
mod outside_tests;
mod own_sessions;
#[cfg(all(test, target_os = "linux"))]
mod own_sessions_tests;
mod own_worktrees;
#[cfg(test)]
mod own_worktrees_tests;
#[cfg(test)]
mod played_folder;
#[cfg(test)]
mod project_files_tests;
mod project_settings;
mod projects;
#[cfg(test)]
mod projects_tests;
mod pull_request_watch;
mod pull_requests;
#[cfg(test)]
mod requests_tests;
#[cfg(test)]
mod row_facts_tests;
mod schedules;
#[cfg(test)]
mod schedules_tests;
#[cfg(test)]
mod security_tests;
#[cfg(test)]
mod session_facts_tests;
mod shared_memory;
#[cfg(test)]
mod shared_memory_tests;
mod sign_in;
#[cfg(test)]
mod sign_in_tests;
mod terminals;
#[cfg(test)]
mod terminals_tests;
mod tools;
pub(crate) mod ui;
#[cfg(test)]
mod ui_tests;
mod watch;
#[cfg(test)]
mod watch_tests;
#[cfg(all(test, windows))]
mod windows_shells_tests;
mod workspace;
#[cfg(test)]
mod workspace_tests;

use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::stream::Peekable;
use futures::{Sink, SinkExt, Stream, StreamExt};
use nexus_protocol::envelope::{Call, CallId, ServerFrame};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::{Feature, Limits, PROTOCOL_VERSION, ServerHello, ServerInfo, ServerKind};
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::rows::{Place, PlaceKind};
use nexus_protocol::wire::Time;
use nexus_workbench::session_feed::Moved;
use nexus_workbench::terminal::OUTPUT_LIMIT;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{self, Message};

use self::watch::Out;
use crate::server::{HELLO_TIMEOUT, Peer, Server};

/// Frames that wait for a client to read. A task with one more waits for room, so a slow client holds back its own
/// answers and nothing else. A watch reads what comes next only once its last push has room: few frames wait here, and
/// the rest stays in the store.
const OUTBOX: usize = 16;

/// More calls than this in a minute come from an app gone wrong: this host serves the computer's own user.
const CALLS_PER_MINUTE: u32 = 3_000;

/// What this host applies to a connection.
pub(crate) fn limits(server: &Server) -> Limits {
    let limits = Limits {
        calls_per_minute: Some(CALLS_PER_MINUTE),
        ..Limits::default()
    };
    let shared = server.api.workbench().shares_commands().then_some(OUTPUT_LIMIT);
    let shells = server.shells.as_ref().map(|shells| shells.limits().buffer);
    match shells.into_iter().chain(shared).min() {
        Some(kept) => Limits {
            terminals: limits.terminals.filter(|_| shells.is_some()),
            terminal_kept_bytes: u32::try_from(kept).ok(),
            ..limits
        },
        None => Limits {
            terminals: None,
            terminal_output_bytes: None,
            terminal_write_bytes: None,
            terminal_kept_bytes: None,
            ..limits
        },
    }
}

type Frame = Result<Message, tungstenite::Error>;

/// Waits for a connection's first frame, and says whether its client speaks this protocol: its hello names a later
/// version than 1. The frame stays in `source` for whoever serves the client. `Err`: no frame came in time.
pub(crate) async fn speaks<St>(source: &mut Peekable<St>) -> Result<bool, tokio::time::error::Elapsed>
where
    St: Stream<Item = Frame> + Unpin,
{
    let first = tokio::time::timeout(HELLO_TIMEOUT, Pin::new(source).peek()).await?;
    let Some(Ok(Message::Text(text))) = first else {
        return Ok(false);
    };
    let version = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|frame| frame.pointer("/hello/protocol").and_then(Value::as_u64));
    Ok(version.is_some_and(|version| version > u64::from(crate::server::PROTOCOL)))
}

/// Where this host's sessions run.
fn place(server: &Server) -> Place {
    let machine = || Some(server.info.machine.clone());
    let (kind, machine) = if server.local.is_some() {
        (PlaceKind::Local, None)
    } else if server.on_cloud() {
        (PlaceKind::Cloud, machine())
    } else {
        (PlaceKind::Server, machine())
    };
    Place {
        kind,
        machine,
        // Gateway adds these to a session it serves for a person's computer.
        name: None,
        online: None,
    }
}

fn now() -> Time {
    Time(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

fn server_hello(server: &Server, limits: Limits) -> ServerHello {
    static CONNECTIONS: AtomicU64 = AtomicU64::new(1);
    let number = CONNECTIONS.fetch_add(1, Ordering::Relaxed);
    let mut features = vec![
        Feature::Sessions,
        Feature::Workspace,
        Feature::FullWorkspace,
        Feature::SessionLifecycle,
        Feature::RelatedSessions,
        Feature::MergeBack,
        Feature::SessionCards,
        Feature::SessionRequests,
        Feature::WorkspaceExtras,
        Feature::AgentWork,
        Feature::SessionDetails,
        Feature::PullRequests,
        Feature::GitSetup,
        Feature::CommitFiles,
        Feature::ProjectSettings,
        Feature::ProjectFiles,
        Feature::Folders,
        Feature::Schedules,
        Feature::Projects,
        Feature::NoProject,
        Feature::PlanAccount,
        Feature::OwnKey,
        Feature::NexusGoesOn,
        Feature::Agents,
        Feature::DeleteFile,
        Feature::RewindFiles,
        Feature::MessageDelivery,
        Feature::QueueHeldBy,
    ];
    if server.local.as_ref().is_some_and(|host| host.pull_watch().is_some()) {
        features.push(Feature::PullRequestWatch);
    }
    if server.api.workbench().sessions_by_person() {
        features.extend([Feature::SessionsByPerson, Feature::SchedulesByPerson]);
    }
    let shares = server.api.workbench().shares_commands();
    if server.shells.is_some() || shares {
        features.extend([Feature::Terminals, Feature::TerminalList]);
    }
    if shares {
        features.extend([Feature::SharedCommands, Feature::CommandHistory]);
    }
    ServerHello {
        protocol: PROTOCOL_VERSION,
        server: ServerInfo {
            kind: ServerKind::Engine,
            version: server.info.version.clone(),
            connection: format!("co_{}_{number}", std::process::id()),
            machine: Some(server.info.machine.clone()),
        },
        features,
        limits,
        auth: None,
        now: now(),
    }
}

/// A hello that this host takes: its answer, the features the app offers, and the app's name.
struct Welcome {
    ours: ServerHello,
    offers: Vec<Feature>,
    name: String,
    /// Who the client is, once its token says so: [`Peer::Outside`] for the outside token.
    peer: Peer,
    /// Set for outside access, until it ends ([`crate::outside`]).
    outside: Option<crate::outside::Admitted>,
}

/// Reads the client's hello. `Err`: what the client is told before
/// it is let go.
fn hello(first: Option<Frame>, server: &Server, peer: Peer, limits: Limits) -> Result<Welcome, ErrorObject> {
    let not_a_hello = || ErrorObject::new("invalid_request", "The first message is a hello.").with_param("hello");
    let Some(Ok(Message::Text(text))) = first else {
        return Err(not_a_hello());
    };
    let frame: Value = serde_json::from_str(&text).map_err(|_| not_a_hello())?;
    let token = frame
        .pointer("/hello/token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // Gateway checked who a relayed client is. Another program of the person's has the outside token, while the app
    // lets it in.
    let own = peer == Peer::Relayed || crate::files::same_token(token, &server.token);
    let outside = match (own, peer) {
        (false, Peer::Local) => server.outside.admits(token),
        _ => None,
    };
    let peer = if outside.is_some() { Peer::Outside } else { peer };
    let trusted = own || outside.is_some();
    let mut ours = server_hello(server, limits);
    if frame.pointer("/hello/protocol").and_then(Value::as_u64) != Some(u64::from(PROTOCOL_VERSION)) {
        if !trusted {
            ours.server.machine = None;
        }
        let message = format!("This Nexus host speaks protocol {PROTOCOL_VERSION}.");
        return Err(ErrorObject::new("protocol_unsupported", message)
            .with_param("protocol")
            .with_detail("hello", serde_json::to_value(ours).unwrap_or_default()));
    }
    if !trusted {
        return Err(ErrorObject::new("invalid_token", "The token is not this Nexus host's.").with_param("token"));
    }
    // As in version 1: an app that Gateway relays to a person's own computer answers none of its agents' requests.
    // Another program is no app, and answers none either.
    let mut offers = match peer == Peer::Outside || peer == Peer::Relayed && !server.on_cloud() {
        true => Vec::new(),
        false => frame
            .pointer("/hello/features")
            .and_then(|features| serde_json::from_value(features.clone()).ok())
            .unwrap_or_default(),
    };
    if peer != Peer::Local || server.local.is_none() || server.on_cloud() {
        offers.retain(|feature| *feature != Feature::Video);
    }
    if actions::offered(server, peer) {
        ours.features.push(Feature::Actions);
    }
    if engine_settings::offered(server, peer).is_some() {
        ours.features.push(Feature::EngineSettings);
    }
    if server.links_projects() {
        ours.features.extend([Feature::CloudProjects, Feature::CloudClones]);
    }
    if engine_update::offered(server, peer) {
        ours.features.push(Feature::EngineUpdate);
    }
    if mcp_servers::offered(server, peer).is_some() {
        ours.features.extend([Feature::McpServers, Feature::FreshStore]);
    }
    if own_worktrees::offered(server, peer) {
        ours.features.push(Feature::OwnWorktrees);
    }
    if sign_in::offered(server, peer) {
        ours.features.extend([Feature::KeepSignIn, Feature::SignOutStopsAgents]);
    }
    if sign_in::has_fixed_gateway(server, peer) {
        ours.features.push(Feature::FixedGateway);
    }
    if agents::offered(server, peer) {
        ours.features.push(Feature::AgentAccounts);
    }
    if custom_agents::offered(server, peer) {
        ours.features.push(Feature::CustomAgents);
    }
    if agents::installs_offered(server, peer) {
        ours.features.push(Feature::AgentInstalls);
    }
    if shared_memory::offered(server, peer) {
        ours.features.push(Feature::SharedMemory);
    }
    Ok(Welcome {
        ours,
        offers,
        name: actions::named(&frame),
        peer,
        outside,
    })
}

fn text(frame: &ServerFrame) -> Message {
    Message::text(serde_json::to_string(frame).unwrap_or_default())
}

fn close(code: CloseCode, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.into(),
    }))
}

/// A frame that is not a call: why, as the client is told, and whether its call can still be answered.
fn call(body: &str) -> Result<Call, ServerFrame> {
    let refused = |id, error| ServerFrame::Error { id, error };
    let not_a_call = |id| {
        refused(
            id,
            ErrorObject::new("invalid_request", "A message after the hello is a call."),
        )
    };
    let frame: Value = serde_json::from_str(body).map_err(|_| not_a_call(None))?;
    let id = frame.get("id").and_then(Value::as_u64);
    if frame.get("args").is_some_and(|args| !args.is_object()) {
        let error = ErrorObject::new("invalid_request", "args is an object.").with_param("args");
        return Err(refused(id, error));
    }
    serde_json::from_value(frame).map_err(|_| not_a_call(id))
}

fn answered(id: CallId, answer: calls::Answer) -> ServerFrame {
    match answer {
        Ok(ok) => ServerFrame::Ok { id, ok },
        Err(error) => ServerFrame::Error { id: Some(id), error },
    }
}

/// Counts the calls of each minute.
struct Pace {
    limit: u32,
    since: Instant,
    calls: u32,
}

impl Pace {
    /// How long to wait, when the call is one too many.
    fn over(&mut self, now: Instant) -> Option<Duration> {
        const MINUTE: Duration = Duration::from_secs(60);
        if now - self.since >= MINUTE {
            (self.since, self.calls) = (now, 0);
        }
        self.calls = self.calls.saturating_add(1);
        (self.calls > self.limit).then(|| MINUTE - (now - self.since))
    }
}

/// One version 2 client, from its hello until it leaves or the host stops.
pub(crate) async fn serve<Si, St>(
    mut sink: Si,
    mut source: St,
    server: Arc<Server>,
    mut stop: tokio::sync::watch::Receiver<bool>,
    peer: Peer,
    limits: Limits,
) where
    Si: Sink<Message> + Unpin,
    St: Stream<Item = Frame> + Unpin,
{
    let welcome = hello(source.next().await, &server, peer, limits);
    let Welcome {
        ours,
        offers,
        name,
        peer,
        mut outside,
    } = match welcome {
        Ok(hello) => hello,
        Err(error) => {
            let _ = sink.send(text(&ServerFrame::Error { id: None, error })).await;
            let _ = sink.send(close(CloseCode::Policy, "The hello was refused.")).await;
            return;
        }
    };
    // Before the answer: an app that has it is connected, so from then on an agent's calls are for it. A request that
    // comes now waits in `requests`, and goes out after the hello.
    let (joined, mut requests) = server.hub.v2.joins(offers.clone());
    let _joined = joined;
    let _shows_reviews = custom_agents::joins(&server, peer, &offers);
    let quiet = Duration::from_millis(limits.quiet_timeout_ms.into());
    let welcomed = sink.send(text(&ServerFrame::Hello { hello: ours }));
    if !matches!(tokio::time::timeout(quiet, welcomed).await, Ok(Ok(()))) {
        return;
    }
    let (outbox, mut waiting) = mpsc::channel::<Out>(OUTBOX);
    let mut watches = watch::Watches::new(limits.subscriptions);
    let mut lanes = commands::Lanes::default();
    let client = Arc::new(calls::Client {
        place: place(&server),
        server,
        peer,
        limits,
        name,
        running: commands::Running::new(),
        offers,
    });
    let mut pace = Pace {
        limit: limits.calls_per_minute.unwrap_or(u32::MAX),
        since: Instant::now(),
        calls: 0,
    };
    let every = Duration::from_millis(limits.ping_interval_ms.into());
    let mut pings = tokio::time::interval_at(Instant::now() + every, every);
    let silence = tokio::time::sleep(quiet);
    tokio::pin!(silence);
    loop {
        let message = tokio::select! {
            _ = crate::server::stopped(&mut stop) => {
                let _ = sink.send(close(CloseCode::Away, "The Nexus host is stopping.")).await;
                return;
            }
            _ = pings.tick() => Message::Ping(Vec::new().into()),
            () = &mut silence => return,
            () = crate::outside::ended(&mut outside) => {
                let _ = sink.send(close(CloseCode::Policy, "Outside access is off.")).await;
                return;
            }
            Some(out) = waiting.recv() => match watches.goes(out) {
                Some(frame) => text(&frame),
                None => continue,
            },
            Some(request) = requests.recv() => text(&ui::push(&request)),
            message = source.next() => {
                silence.as_mut().reset(Instant::now() + quiet);
                let body = match message {
                    Some(Ok(Message::Text(body))) => body,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => continue,
                };
                if body.len() > limits.frame_bytes as usize {
                    let _ = sink.send(close(CloseCode::Size, "The message is over limits.frameBytes.")).await;
                    return;
                }
                match call(&body) {
                    Ok(call) if peer == Peer::Outside && !crate::outside::allows_v2(&call.call) => {
                        // Only the person's own app makes it.
                        let error = ErrorObject::new("owner_only", crate::outside::REFUSED);
                        text(&ServerFrame::Error { id: Some(call.id), error })
                    }
                    Ok(call) => match pace.over(Instant::now()) {
                        None => {
                            let (client, outbox) = (client.clone(), outbox.clone());
                            if watch::is_watch(&call.call) {
                                match watches.open() {
                                    Ok(sub) => {
                                        let task = nexus_task::spawn(watch::run(client, call, sub, outbox));
                                        watches.runs(sub, task.abort_handle());
                                        continue;
                                    }
                                    Err(error) => {
                                        let refused = ServerFrame::Error { id: Some(call.id), error };
                                        text(&refused)
                                    }
                                }
                            } else if call.call == ops::Unwatch::INFO.name {
                                // At once, so no push of this subscription follows the answer.
                                let answer = watches.unwatch(call.args);
                                text(&answered(call.id, answer))
                            } else if commands::is_command(&call.call) {
                                let mut turn = lanes.line_up(&call);
                                nexus_task::spawn(async move {
                                    turn.comes().await;
                                    let runs = client.running.starts(&call);
                                    let (id, relists) = (call.id, terminals::relists(&call));
                                    let frame = answered(id, nexus_task::boxed(|| client.command(call)).await);
                                    let _ = outbox.send(Out::answer(frame)).await;
                                    drop(runs);
                                    if let Some(session) = relists {
                                        client.server.hub.moved(Moved::Session(session));
                                    }
                                });
                                continue;
                            } else {
                                // Each call runs on its own, so one that waits holds back no other.
                                nexus_task::spawn(async move {
                                    let runs = match call.call == ops::CheckAgents::INFO.name {
                                        true => Some(client.running.starts_on_agents()),
                                        false => client.holds_for_ui(&call),
                                    };
                                    let id = call.id;
                                    let frame = answered(id, nexus_task::boxed(|| client.answer(call)).await);
                                    let _ = outbox.send(Out::answer(frame)).await;
                                    drop(runs);
                                });
                                continue;
                            }
                        }
                        Some(wait) => {
                            let wait = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
                            let error = ErrorObject::new("rate_limited", "Too many calls in a minute.")
                                .with_detail("retryAfterMs", wait.into());
                            text(&ServerFrame::Error { id: Some(call.id), error })
                        }
                    },
                    // The app can tell which call it was, so the connection goes on.
                    Err(frame @ ServerFrame::Error { id: Some(_), .. }) => text(&frame),
                    Err(frame) => {
                        let _ = sink.send(text(&frame)).await;
                        let _ = sink.send(close(CloseCode::Policy, "That message is not a call.")).await;
                        return;
                    }
                }
            }
        };
        // A client that reads nothing for this long sends no pong either.
        let sent = tokio::select! {
            sent = sink.send(message) => sent.is_ok(),
            _ = crate::server::stopped(&mut stop) => false,
            () = tokio::time::sleep(quiet) => false,
        };
        if !sent {
            return;
        }
    }
}
