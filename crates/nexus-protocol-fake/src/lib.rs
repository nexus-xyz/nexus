//! An in-memory core protocol server with a fake clock and a fake engine, for tests.
//!
//! It implements [`Target`], so it plays the conformance scenarios directly, with no socket. It offers the session
//! reads, `watchSessions`, `watchSession`, `getTurn`, `sendSessionMessage`, `changeQueuedMessage`, `interruptSession`,
//! `answerSessionPrompt`, `configureSession`, `updateSession` and `deleteSession`; other operations get `unknown_call`. A session whose first row has no `listing` stands for an
//! older server's: `updateSession` ignores its pin, snooze and settle.
//! It also offers the workspace and terminal operations, over files and output it keeps in memory.
//! It plays Gateway for a session on a person's computer, and an engine that connected to Gateway itself.
//! It lists a session's tools, asks an app for one, and starts sessions by the settings of the scenario.
//! It plays the engine of a person's computer too: an app signs it in, adds its one folder as a project, and
//! clones repositories of GitHub.
//! The hello token `$var:guestToken` signs in a person each session is shared with, and `$var:appToken` a third-party
//! app of the owner. Any other token is the owner's Nexus app.
//! Its queue fills by message count only: it keeps no byte limit and does not merge waiting deltas.
//! [`serve`] puts it on a loopback WebSocket for a client that needs a real socket.
//! Its TypeScript twin, `packages/kit/src/protocol/fake-server.ts`, behaves the same way.

// A refusal is half of what the fake answers, and the fake serves tests: boxing every `ErrorObject` buys nothing.
#![expect(
    clippy::result_large_err,
    reason = "a test fake that answers errors as often as values"
)]

mod agent_installs;
mod agent_work;
mod agents;
mod calls;
mod clock;
mod computer;
mod custom_agents;
mod engine;
mod engine_settings;
mod engine_update;
mod extras;
mod git_setup;
mod lists;
mod machines;
mod mcp_servers;
mod own_computer;
mod own_worktrees;
mod project_files;
mod project_settings;
mod projects;
mod pull_requests;
mod queue;
mod related;
mod requests;
mod schedules;
#[cfg(not(target_family = "wasm"))]
pub mod serve;
mod shared_memory;
mod start;
mod terminal_list;
mod terminals;
mod tools;
mod workspace;
mod workspace_calls;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use nexus_protocol::agents::AgentStatus;
use nexus_protocol::args::WatchSessionsArgs;
use nexus_protocol::conformance::{Received, Setup, SetupSchedule, SetupStart, SetupWorkspace, Target};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::extras::ProjectCommand;
use nexus_protocol::hello::{Auth, Feature, Limits, PROTOCOL_VERSION, ServerHello, ServerInfo, ServerKind};
use nexus_protocol::machines::Machine;
use nexus_protocol::projects::ProjectClone;
use nexus_protocol::rows::{Org, Project};
use nexus_protocol::schedules::Schedule;
use nexus_protocol::wire::Time;
use nexus_protocol::workspace::{ChangedFile, WatchSessionChangesArgs};
use serde_json::{Map, Value, json};

use crate::engine::Session;
use crate::terminals::Terminal;
use crate::tools::UiWait;
use crate::workspace::{Reader, Workspace};

/// A connection that sends no hello within this time closes with 1008.
const HELLO_WITHIN_MS: u64 = 10_000;
/// The fake's queue per connection, in messages, when a scenario names none.
const QUEUE: usize = 1024;

/// The token of a person each session is shared with. A scenario names it, and the fake needs no value for it.
const GUEST_TOKEN: &str = "$var:guestToken";

/// The token of a third-party app that the owner allowed, with every scope.
const APP_TOKEN: &str = "$var:appToken";

/// One frame waiting for the app, with the subscription and the last seq it carries.
#[derive(Debug, Clone)]
struct Queued {
    frame: Value,
    sub: Option<u32>,
    seq: Option<u64>,
}

/// A `getTurn` call that waits for its turn to end, or for its deadline.
#[derive(Debug, Clone)]
struct Waiting {
    id: u64,
    session: String,
    turn: String,
    offset: u32,
    deadline: u64,
}

/// What a subscription follows: a part of its session, or the list.
#[derive(Debug, Clone, PartialEq)]
enum Follows {
    /// The events, and what it last said of the messages that wait and of what the agent asks for.
    Events {
        queue: Value,
        asks: (Value, Value),
    },
    /// The changed files, and the list and the state of git it sent last.
    Changes {
        args: WatchSessionChangesArgs,
        sent: Vec<ChangedFile>,
        git: Value,
    },
    Terminal(String),
    /// The person's organizations and projects, which stay as the setup has them.
    Account,
    Projects(projects::Told),
    /// The person's cloud machines.
    Machines,
    /// The schedules it sent last.
    Schedules(Vec<Schedule>),
    /// The agents of the server.
    Agents,
    /// What an update of the engine waits for, as it sent it last.
    EngineUpdate(Value),
    /// The notes that agents share.
    Notes(shared_memory::Told),
    /// The rows a filter takes, and each row it sent last, by id.
    Sessions {
        filter: WatchSessionsArgs,
        sent: BTreeMap<String, Value>,
    },
    /// The session's terminals, as it sent them last, with no `head`.
    Terminals {
        sent: BTreeMap<String, Value>,
    },
    /// The pull requests of each session, as it sent them last.
    PullRequests {
        sent: BTreeMap<String, Value>,
    },
}

/// One subscription.
#[derive(Debug, Clone)]
struct Watch {
    /// The session. Empty for a watch on the list.
    session: String,
    follows: Follows,
    /// The last seq the app has read on it: what `lagged` names.
    read: u64,
}

/// A call's first answer, kept under its idempotency key.
#[derive(Debug, Clone)]
struct Remembered {
    call: String,
    args: Value,
    answer: Result<Value, ErrorObject>,
}

/// The fake server. One connection at a time.
#[derive(Debug, Default)]
pub struct FakeServer {
    clock: u64,
    token: Option<String>,
    token_expires_ms: Option<u64>,
    queue_limit: usize,
    sessions: BTreeMap<String, Session>,
    /// By who sent the key: one person's key never gets another person's answer.
    remembered: BTreeMap<(bool, String), Remembered>,
    turn_counter: u64,
    terminal_counter: u64,
    session_counter: u64,
    attachment_counter: u64,
    ask_counter: u64,
    attachments: BTreeSet<String>,
    /// The bytes of the uploads that are not done, by session and the app's name for each.
    chunks: BTreeMap<(Option<String>, String), Vec<u8>>,
    /// The session of each finished upload, and its bytes.
    uploads: BTreeMap<String, (String, Vec<u8>)>,
    /// What people did on each pull request, by its URL.
    on_host: BTreeMap<String, pull_requests::OnHost>,
    /// The person's name and email for git.
    git_identity: nexus_protocol::git_setup::GitIdentity,
    /// Who asked for the watch of a session's pull requests.
    pull_watch: BTreeMap<String, nexus_protocol::pull_requests::WatchAsked>,
    project_commands: BTreeMap<String, Vec<ProjectCommand>>,
    start: SetupStart,
    orgs: Vec<Org>,
    projects: Vec<Project>,
    /// Some projects' folders, by the project's id.
    project_folders: BTreeMap<String, nexus_protocol::conformance::SetupWorkspace>,
    machines: Vec<Machine>,
    agents: Vec<AgentStatus>,
    custom: custom_agents::CustomAgents,
    memory: shared_memory::Memory,
    /// The sign-ins of agents so far.
    sign_ins: u32,
    installs: u32,
    /// By the project's id.
    kept_projects: BTreeMap<String, project_settings::Kept>,
    /// By id.
    clones: BTreeMap<String, ProjectClone>,
    /// `None`: the person changed none.
    settings: Option<nexus_protocol::engine_settings::EngineSettings>,
    mcp: Vec<nexus_protocol::mcp_servers::McpServer>,
    schedules: Vec<SetupSchedule>,
    schedule_counter: u64,
    /// The tools that wait for an app.
    ui_waits: Vec<UiWait>,
    limits: Limits,
    connections: u64,
    /// The engine opened the connection itself, to Gateway.
    connects_out: bool,

    helloed: bool,
    /// The connection is a guest's, not the owner's.
    guest: bool,
    /// The connection is a third-party app's.
    third_party: bool,
    /// The features the app listed in its hello.
    offered: Vec<String>,
    opened_at: u64,
    closing: Option<u16>,
    outbox: VecDeque<Queued>,
    paused: bool,
    watches: BTreeMap<u32, Watch>,
    next_sub: u32,
    waits: Vec<Waiting>,
}

impl FakeServer {
    pub fn new() -> Self {
        FakeServer {
            queue_limit: QUEUE,
            turn_counter: 100,
            terminal_counter: 100,
            session_counter: 100,
            attachment_counter: 100,
            schedule_counter: 100,
            next_sub: 1,
            ..FakeServer::default()
        }
    }

    fn now(&self) -> String {
        clock::time(self.clock)
    }

    fn server_hello(&self) -> ServerHello {
        ServerHello {
            protocol: PROTOCOL_VERSION,
            server: ServerInfo {
                kind: ServerKind::Engine,
                version: "fake".into(),
                connection: format!("co_{}", self.connections),
                machine: self.connects_out.then(|| "fake-computer".into()),
            },
            features: vec![
                Feature::Sessions,
                Feature::Workspace,
                Feature::Terminals,
                Feature::ChatSettings,
                Feature::FullWorkspace,
                Feature::SharedCommands,
                Feature::CommandHistory,
                Feature::SessionLifecycle,
                Feature::RelatedSessions,
                Feature::MergeBack,
                Feature::CancelStart,
                Feature::SessionCards,
                Feature::SessionRequests,
                Feature::WorkspaceExtras,
                Feature::AgentWork,
                Feature::SessionDetails,
                Feature::ProjectSettings,
                Feature::ProjectFiles,
                Feature::CloudProjects,
                Feature::CloudClones,
                Feature::NestedSessions,
                Feature::PullRequests,
                Feature::PullRequestWatch,
                Feature::GitSetup,
                Feature::TerminalList,
                Feature::CommitFiles,
                Feature::Folders,
                Feature::Projects,
                Feature::NoProject,
                Feature::DeleteFile,
                Feature::Machines,
                Feature::EngineSettings,
                Feature::McpServers,
                Feature::Schedules,
                Feature::Agents,
                Feature::AgentAccounts,
                Feature::CustomAgents,
                Feature::AgentInstalls,
                Feature::PlanAccount,
                Feature::RewindFiles,
                Feature::MessageDelivery,
                Feature::SharedMemory,
                Feature::StartNotes,
                Feature::KeepSignIn,
                Feature::FreshStore,
                Feature::OwnWorktrees,
                Feature::QueueHeldBy,
                Feature::SignOutStopsAgents,
                Feature::EngineUpdate,
                Feature::SessionsByPerson,
                Feature::SchedulesByPerson,
            ],
            limits: self.limits,
            auth: self.token_expires_ms.map(|ms| Auth {
                person: "pe_fake".into(),
                org: None,
                expires_at: Some(Time(clock::time(ms))),
            }),
            now: Time(self.now()),
        }
    }

    fn hello(&mut self, frame: &Value) {
        let Some(hello) = frame.get("hello").filter(|hello| hello.is_object()) else {
            let error = ErrorObject::new("invalid_request", "The first message is a hello.");
            return self.close_with(1008, json!({"error": error}));
        };
        if hello.get("protocol").and_then(Value::as_u64) != Some(u64::from(PROTOCOL_VERSION)) {
            let ours = serde_json::to_value(self.server_hello()).unwrap_or_default();
            let error = ErrorObject::new("protocol_unsupported", "This server speaks protocol 2.")
                .with_param("protocol")
                .with_detail("hello", ours);
            return self.close_with(1008, json!({"error": error}));
        }
        let token = hello.get("token").and_then(Value::as_str);
        self.guest = token == Some(GUEST_TOKEN);
        self.third_party = token == Some(APP_TOKEN);
        let offered = hello.get("features").and_then(Value::as_array).into_iter().flatten();
        self.offered = offered
            .filter_map(|feature| Some(feature.as_str()?.to_owned()))
            .collect();
        if let Some(accepted) = &self.token
            && !self.connects_out
            && token != Some(accepted.as_str())
        {
            let error = ErrorObject::new("invalid_token", "The token is not valid.");
            return self.close_with(1008, json!({"error": error}));
        }
        self.helloed = true;
        let hello = json!({"hello": self.server_hello()});
        self.push(hello, None, None);
        self.send_waiting_requests();
    }

    fn close_with(&mut self, code: u16, frame: Value) {
        self.push(frame, None, None);
        self.closing = Some(code);
    }

    fn push(&mut self, frame: Value, sub: Option<u32>, seq: Option<u64>) {
        self.outbox.push_back(Queued { frame, sub, seq });
    }

    /// Sends a push to each watch of a session's events.
    fn fan_out(&mut self, session: &str, event: &str, payload: &Value, seq: Option<u64>) {
        for sub in self.subs(session, |follows| matches!(follows, Follows::Events { .. })) {
            self.send_to(sub, event, payload.clone(), seq);
        }
    }

    /// The subscriptions to one part of a session.
    fn subs(&self, session: &str, follows: impl Fn(&Follows) -> bool) -> Vec<u32> {
        let of = |watch: &Watch| watch.session == session && follows(&watch.follows);
        let watches = self.watches.iter().filter(|(_, watch)| of(watch));
        watches.map(|(sub, _)| *sub).collect()
    }

    /// Sends a push to one subscription. A full queue ends it with `lagged`. False: it ended.
    fn send_to(&mut self, sub: u32, event: &str, payload: Value, seq: Option<u64>) -> bool {
        if self.outbox.len() < self.queue_limit {
            self.push(json!({"event": event, "sub": sub, "payload": payload}), Some(sub), seq);
            return true;
        }
        self.outbox.retain(|item| item.sub != Some(sub));
        if let Some(watch) = self.watches.remove(&sub) {
            let payload = match watch.follows {
                Follows::Events { .. } => json!({"session": watch.session, "after": watch.read}),
                Follows::Changes { .. } | Follows::Terminals { .. } => json!({"session": watch.session}),
                Follows::Terminal(terminal) => json!({"session": watch.session, "terminal": terminal}),
                Follows::Account
                | Follows::Machines
                | Follows::Agents
                | Follows::EngineUpdate(_)
                | Follows::Notes(_)
                | Follows::Projects(_)
                | Follows::Schedules(_)
                | Follows::Sessions { .. }
                | Follows::PullRequests { .. } => json!({}),
            };
            self.push(json!({"event": "lagged", "sub": sub, "payload": payload}), None, None);
        }
        false
    }

    fn reader(&self) -> Reader {
        if self.guest { Reader::Guest } else { Reader::Owner }
    }

    /// Stores an event in a session and sends it to the session's watches.
    fn store(&mut self, session_id: &str, event: Value, turn: Option<String>) -> Result<(), ErrorObject> {
        let at = self.now();
        let session = self.session_mut(session_id)?;
        let stored = session.store(event, turn, &at);
        session.row.insert("updatedAt".into(), at.into());
        let seq = stored.get("seq").and_then(Value::as_u64);
        let event = &stored["event"];
        let ended = (event["kind"] == "turnEnd").then(|| (text(event, "turnId"), text(event, "status")));
        let payload = json!({"session": session_id, "events": [stored]});
        self.fan_out(session_id, "sessionEvents", &payload, seq);
        if let Some((turn, status)) = ended {
            let joined = self.session(session_id)?.joined.clone();
            self.answer_waits(|wait| {
                wait.session == session_id && (wait.turn == turn || joined.get(&wait.turn) == Some(&turn))
            });
            self.hold_queue(session_id, &status);
            self.run_queue(session_id);
        }
        Ok(())
    }

    /// Answers the waiting `getTurn` calls that `done` picks, with the turn as it is now.
    fn answer_waits(&mut self, done: impl Fn(&Waiting) -> bool) {
        let (ready, waiting): (Vec<Waiting>, Vec<Waiting>) =
            std::mem::take(&mut self.waits).into_iter().partition(done);
        self.waits = waiting;
        for wait in ready {
            let frame = match self.turn_page(&wait.session, &wait.turn, wait.offset) {
                Ok(ok) => json!({"id": wait.id, "ok": ok}),
                Err(error) => json!({"id": wait.id, "error": error}),
            };
            self.push(frame, None, None);
        }
    }

    fn session(&self, id: &str) -> Result<&Session, ErrorObject> {
        self.sessions.get(id).ok_or_else(|| not_found(id))
    }

    fn session_mut(&mut self, id: &str) -> Result<&mut Session, ErrorObject> {
        self.sessions.get_mut(id).ok_or_else(|| not_found(id))
    }
}

/// The example limits, with a scenario's own values over them.
fn with_limits(changed: &Map<String, Value>) -> Limits {
    let mut limits = serde_json::to_value(Limits::default()).unwrap_or_default();
    for (name, value) in changed {
        limits[name] = value.clone();
    }
    serde_json::from_value(limits).unwrap_or_default()
}

fn not_found(id: &str) -> ErrorObject {
    ErrorObject::new("session_not_found", format!("No session {id}.")).with_param("session")
}

fn text(value: &Value, field: &str) -> String {
    value.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

impl Target for FakeServer {
    fn setup(&mut self, setup: &Setup) {
        self.token = setup.token.clone();
        self.token_expires_ms = setup.token_expires_ms;
        self.queue_limit = setup.queue.map_or(QUEUE, |queue| queue as usize);
        let at = self.now();
        self.limits = with_limits(&setup.limits);
        self.start = setup.start.clone().unwrap_or_default();
        self.orgs.clone_from(&setup.orgs);
        self.projects.clone_from(&setup.projects);
        self.project_folders.clone_from(&setup.project_folders);
        self.machines.clone_from(&setup.machines);
        self.schedules.clone_from(&setup.schedules);
        self.agents.clone_from(&setup.agents);
        self.memory = shared_memory::Memory::new(setup.notes.as_ref());
        self.connects_out = setup.connects_out;
        for start in &setup.sessions {
            let row = start.row.as_object().cloned().unwrap_or_else(Map::new);
            let empty = SetupWorkspace::default();
            let workspace = Workspace::new(start.workspace.as_ref().unwrap_or(&empty), &at);
            let mut session = Session::new(row, workspace);
            session.tools.clone_from(&start.tools);
            session.not_included = start.not_included;
            session.first_message.clone_from(&start.first_message);
            for open in &start.terminals {
                let state = open.state.as_deref().unwrap_or("running");
                let mut terminal = Terminal::new(&open.id, &open.kind, state, (80, 24), &at);
                terminal.runs(open.command.as_deref());
                terminal.agent_inputs.clone_from(&open.agent_inputs);
                terminal.print(
                    open.output.as_bytes(),
                    workspace_calls::most(self.limits.terminal_kept_bytes),
                );
                session.terminals.push(terminal);
            }
            for event in &start.events {
                session.store(event.clone(), None, &at);
            }
            self.sessions.insert(text(&start.row, "id"), session);
        }
    }

    fn connect(&mut self) {
        self.connections += 1;
        self.helloed = false;
        self.opened_at = self.clock;
        self.closing = None;
        self.outbox.clear();
        self.paused = false;
        self.watches.clear();
        self.waits.clear();
    }

    fn send(&mut self, frame: Value) {
        if self.closing.is_some() {
            return;
        }
        if !self.helloed {
            return self.hello(&frame);
        }
        let (Some(id), Some(call)) = (
            frame.get("id").and_then(Value::as_u64),
            frame.get("call").and_then(Value::as_str),
        ) else {
            let error = ErrorObject::new("invalid_request", "A message after hello is a call.");
            return self.close_with(1008, json!({"error": error}));
        };
        let args = frame.get("args").cloned().unwrap_or_else(|| json!({}));
        if call == "getTurn" && self.wait_for_turn(id, &args) {
            return;
        }
        // What the call makes happen after its answer, such as the first pushes of a watch.
        let mut after = Vec::new();
        let answer = self.call(call, &args, &mut after);
        let frame = match answer {
            Ok(ok) => json!({"id": id, "ok": ok}),
            Err(error) => json!({"id": id, "error": error}),
        };
        self.push(frame, None, None);
        for effect in after {
            self.run(effect);
        }
        self.send_news();
    }

    fn receive(&mut self) -> Received {
        if self.paused {
            return Received::Quiet;
        }
        if let Some(next) = self.outbox.pop_front() {
            if let (Some(sub), Some(seq)) = (next.sub, next.seq)
                && let Some(watch) = self.watches.get_mut(&sub)
            {
                watch.read = seq;
            }
            return Received::Frame(next.frame);
        }
        self.closing.map_or(Received::Quiet, Received::Closed)
    }

    fn advance(&mut self, ms: u64) {
        self.clock += ms;
        self.end_waits();
        self.continue_at_resets();
        if self.closing.is_some() {
            return;
        }
        let now = self.clock;
        self.answer_waits(|wait| wait.deadline <= now);
        self.send_news();
        if !self.helloed && self.clock - self.opened_at >= HELLO_WITHIN_MS {
            self.closing = Some(1008);
        } else if self.helloed && self.token_expires_ms.is_some_and(|expires| self.clock >= expires) {
            self.closing = Some(4001);
        }
    }

    fn emit(&mut self, emit: &Value) {
        if let Some(change) = emit.get("computer") {
            self.computer(change);
            return self.send_news();
        }
        if emit.get("event").is_none() {
            self.act(emit);
            return self.send_news();
        }
        let turn = emit.get("turn").and_then(Value::as_str).map(str::to_owned);
        let event = emit.get("event").cloned().unwrap_or(Value::Null);
        // A scenario that names an unknown session is wrong; the next expect step says where.
        let _ = self.store(&text(emit, "session"), event, turn);
        self.send_news();
    }

    fn emit_delta(&mut self, emit: &Value) {
        let session_id = text(emit, "session");
        let delta = emit.get("delta").cloned().unwrap_or(Value::Null);
        let offset = delta.get("offset").and_then(Value::as_u64);
        let Ok(session) = self.session_mut(&session_id) else {
            return;
        };
        session.delta(
            &text(&delta, "id"),
            &text(&delta, "text"),
            offset,
            delta["kind"].as_str(),
        );
        let payload = json!({"session": session_id, "delta": delta});
        self.fan_out(&session_id, "sessionDelta", &payload, None);
    }

    fn pause(&mut self) {
        self.paused = true;
    }

    fn resume(&mut self) {
        self.paused = false;
    }
}
