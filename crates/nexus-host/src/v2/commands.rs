//! The operations that change a session. The commands of one session run in the order the app sent them. So do the
//! changes in its folder, the calls to one terminal, and the chunks of one upload. None of these waits for another. A command the host took goes on
//! when its app leaves.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use nexus_protocol::args::{
    AddProjectArgs, AddSessionCardArgs, AnswerSessionPromptArgs, ChangeQueuedMessageArgs, ConfigureSessionArgs,
    DeleteSessionAnswer, DeleteSessionArgs, Empty, ProjectAnswer, RewindSessionArgs, RowAnswer, SendSessionMessageArgs,
    SessionCommandArgs, StopSessionArgs, UpdateSessionArgs, UploadAttachmentAnswer, UploadAttachmentArgs,
};
use nexus_protocol::envelope::Call;
use nexus_protocol::error::ErrorObject;
use nexus_protocol::ops::{self, Operation};
use nexus_protocol::related::{FinishSessionArgs, StartFromSessionArgs};
use nexus_protocol::requests::{AnswerSessionRequestArgs, UndoSessionActionArgs};
use nexus_protocol::start::CreateSessionAnswer;
use nexus_task::boxed;
use nexus_workbench::command_answers::Kept;
use nexus_workbench::project_rows::project_row;
use nexus_workbench::session_commands::Refusal;
use nexus_workbench::start_resolver::{NotStarted, Started};
use serde_json::{Value, json};
use tokio::sync::{oneshot, watch};

use super::calls::{Answer, Client, args, failed, no_session, ok, read};
use super::{
    agent_work, agents, custom_agents, extras, git_setup, own_worktrees, project_settings, projects, pull_requests,
    schedules, shared_memory,
};
use crate::server::Peer;

/// The operations this host offers that change something.
const OFFERED: &[&str] = &[
    ops::AddProject::INFO.name,
    ops::CreateSession::INFO.name,
    ops::SendSessionMessage::INFO.name,
    ops::ChangeQueuedMessage::INFO.name,
    ops::AnswerSessionPrompt::INFO.name,
    ops::InterruptSession::INFO.name,
    ops::ConfigureSession::INFO.name,
    ops::RewindSession::INFO.name,
    ops::UploadAttachment::INFO.name,
    ops::StopSession::INFO.name,
    ops::UpdateSession::INFO.name,
    ops::DeleteSession::INFO.name,
    ops::StartFromSession::INFO.name,
    ops::FinishSession::INFO.name,
    ops::AddSessionCard::INFO.name,
    ops::AnswerSessionRequest::INFO.name,
    ops::UndoSessionAction::INFO.name,
    ops::WriteSessionFile::INFO.name,
    ops::DeleteSessionFile::INFO.name,
    ops::RunSessionGit::INFO.name,
    ops::OpenSessionPullRequest::INFO.name,
    ops::OpenTerminal::INFO.name,
    ops::WriteTerminal::INFO.name,
    ops::ResizeTerminal::INFO.name,
    ops::ChangeTerminal::INFO.name,
    ops::CloseTerminal::INFO.name,
    ops::RunAppAction::INFO.name,
    ops::UndoAppAction::INFO.name,
    ops::UpdateEngineSettings::INFO.name,
    ops::ChangeMcpServer::INFO.name,
];

/// The app actions. They name no session.
const ACTIONS: &[&str] = &[ops::RunAppAction::INFO.name, ops::UndoAppAction::INFO.name];

/// Each makes a session.
const STARTS: &[&str] = &[
    ops::CreateSession::INFO.name,
    ops::StartFromSession::INFO.name,
    ops::StartCustomAgent::INFO.name,
];

/// The person's part in what a session's agent asks of the app.
const REQUESTS: &[&str] = &[ops::AnswerSessionRequest::INFO.name, ops::UndoSessionAction::INFO.name];

/// These hold back only the output of their terminal, and wait only for each other.
const ON_TERMINAL: &[&str] = &[
    ops::OpenTerminal::INFO.name,
    ops::WriteTerminal::INFO.name,
    ops::ResizeTerminal::INFO.name,
    ops::ChangeTerminal::INFO.name,
    ops::CloseTerminal::INFO.name,
];

/// The app makes these by itself, for a terminal on screen or for its watch of pull requests, so they are not the
/// person at work.
const QUIET: &[&str] = &[
    ops::ResizeTerminal::INFO.name,
    ops::CloseTerminal::INFO.name,
    ops::ChangeSessionPullRequests::INFO.name,
];

/// These change a session's folder and nothing in its log, so they hold back only the pushes of its changes.
const ON_FOLDER: &[&str] = &[
    ops::WriteSessionFile::INFO.name,
    ops::DeleteSessionFile::INFO.name,
    ops::WriteSessionUpload::INFO.name,
    ops::RunSessionGit::INFO.name,
    ops::OpenSessionPullRequest::INFO.name,
];

/// These can wait for an agent to start or to stop, or for a folder to be made, so the session's pushes do not wait for
/// them.
const SLOW: &[&str] = &[
    ops::SendSessionMessage::INFO.name,
    ops::ConfigureSession::INFO.name,
    ops::RewindSession::INFO.name,
    ops::StartFromSession::INFO.name,
    ops::FinishSession::INFO.name,
];

pub(super) fn is_command(name: &str) -> bool {
    [
        OFFERED,
        extras::COMMANDS,
        agent_work::COMMANDS,
        pull_requests::COMMANDS,
        git_setup::COMMANDS,
        project_settings::COMMANDS,
        own_worktrees::COMMANDS,
        schedules::COMMANDS,
        agents::COMMANDS,
        custom_agents::COMMANDS,
        agents::INSTALLS,
        projects::COMMANDS,
        shared_memory::COMMANDS,
    ]
    .iter()
    .any(|commands| commands.contains(&name))
}

/// Whether `name` changes the list of projects, or starts a clone.
fn on_projects(name: &str) -> bool {
    name == ops::AddProject::INFO.name
        || project_settings::COMMANDS.contains(&name)
        || projects::COMMANDS.contains(&name)
}

/// What the calls of one order share.
fn lane(call: &Call) -> String {
    let field = |name: &str| call.args.get(name).and_then(Value::as_str).unwrap_or_default();
    if call.call == ops::UploadAttachment::INFO.name {
        format!("upload\n{}\n{}", field("session"), field("upload"))
    } else if STARTS.contains(&call.call.as_str()) {
        // The new session waits for no other, so a stop of the one it comes from never waits behind it.
        format!("new\n{}", field("idempotencyKey"))
    } else if call.call == ops::AddProject::INFO.name || project_settings::COMMANDS.contains(&call.call.as_str()) {
        "projects".to_owned()
    } else if own_worktrees::COMMANDS.contains(&call.call.as_str()) {
        "own worktrees".to_owned()
    } else if call.call == ops::RunSchedule::INFO.name {
        // It waits for a session to start, and a change that stops a schedule never waits behind it.
        format!("new\n{}", field("idempotencyKey"))
    } else if schedules::COMMANDS.contains(&call.call.as_str()) {
        "schedules".to_owned()
    } else if projects::COMMANDS.contains(&call.call.as_str()) {
        "clones".to_owned()
    } else if call.call == ops::SetProjectCommands::INFO.name {
        // It can name a project alone, and the last list the app sent is the one that stays.
        "project commands".to_owned()
    } else if shared_memory::COMMANDS.contains(&call.call.as_str()) {
        "notes".to_owned()
    } else if ACTIONS.contains(&call.call.as_str()) {
        "actions".to_owned()
    } else if [ops::UpdateEngineSettings::INFO.name, ops::ChangeMcpServer::INFO.name].contains(&call.call.as_str()) {
        "settings".to_owned()
    } else if agents::COMMANDS.contains(&call.call.as_str()) || agents::INSTALLS.contains(&call.call.as_str()) {
        // A cancel names its sign-in or its install alone, so it never waits behind a slow change of the agent.
        format!("agent\n{}\n{}", field("agent"), field("signIn"))
    } else if custom_agents::COMMANDS.contains(&call.call.as_str()) {
        "custom agents".to_owned()
    } else if REQUESTS.contains(&call.call.as_str()) {
        // So an answer never waits behind a message that starts the agent.
        format!("request\n{}", field("session"))
    } else if agent_work::AT_ONCE.contains(&call.call.as_str()) {
        format!("at once\n{}", field("session"))
    } else if pull_requests::COMMANDS.contains(&call.call.as_str()) {
        // The code host can take half a minute, and changes nothing here.
        format!("pull request\n{}", field("session"))
    } else if ON_FOLDER.contains(&call.call.as_str()) {
        // So an interrupt never waits behind a slow `pull`.
        format!("folder\n{}", field("session"))
    } else if ON_TERMINAL.contains(&call.call.as_str()) {
        format!("terminal\n{}\n{}", field("session"), field("terminal"))
    } else {
        field("session").to_owned()
    }
}

/// How long a call that ends what a terminal runs waits for the calls before it. A program that reads no keys can keep a
/// `writeTerminal` waiting for as long as it runs, and only such a call frees it.
const ENDS_WITHIN: Duration = Duration::from_secs(1);

/// Whether `call` ends what its terminal runs.
fn ends_terminal(call: &Call) -> bool {
    call.call == ops::CloseTerminal::INFO.name
        || call.call == ops::ChangeTerminal::INFO.name
            && call.args.get("change").and_then(|change| change.get("kind")) == Some(&json!("stop"))
}

/// The order of one connection's commands.
#[derive(Default)]
pub(super) struct Lanes {
    /// Ends when the lane's last command so far has ended.
    last: HashMap<String, oneshot::Receiver<()>>,
}

/// A command's place in its lane. The next command starts when this is dropped.
pub(super) struct Turn {
    before: Option<oneshot::Receiver<()>>,
    /// The longest it waits. `None`: until the command before it has ended.
    within: Option<Duration>,
    _ends: oneshot::Sender<()>,
}

impl Lanes {
    pub(super) fn line_up(&mut self, call: &Call) -> Turn {
        self.last
            .retain(|_, last| matches!(last.try_recv(), Err(oneshot::error::TryRecvError::Empty)));
        let (ends, last) = oneshot::channel();
        Turn {
            before: self.last.insert(lane(call), last),
            within: ends_terminal(call).then_some(ENDS_WITHIN),
            _ends: ends,
        }
    }
}

impl Turn {
    pub(super) async fn comes(&mut self) {
        let Some(before) = self.before.take() else { return };
        match self.within {
            Some(within) => {
                let _ = tokio::time::timeout(within, before).await;
            }
            None => {
                let _ = before.await;
            }
        }
    }
}

/// The sessions with a quick command under way on a connection. A watch holds its pushes for that long, so an app
/// gets the answer to its command before what the command did.
#[derive(Clone)]
pub(super) struct Running {
    counts: watch::Sender<HashMap<Held, usize>>,
    /// How many commands on a folder had their answer.
    on_folder: watch::Sender<u64>,
    /// The same, on the shared notes.
    on_notes: watch::Sender<u64>,
}

/// The pushes that wait for a command.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Held {
    /// Of the session's log and text.
    Log(String),
    /// Of the changes in its folder.
    Folder(String),
    /// Of one terminal.
    Terminal(String),
    /// Of the agents of this computer.
    Agents,
    /// Of the list of projects.
    Projects,
    /// Of the notes that agents share.
    Notes,
}

pub(super) struct Runs {
    running: Running,
    held: Option<Held>,
}

impl Running {
    pub(super) fn new() -> Running {
        Running {
            counts: watch::Sender::new(HashMap::new()),
            on_folder: watch::Sender::new(0),
            on_notes: watch::Sender::new(0),
        }
    }

    pub(super) fn starts(&self, call: &Call) -> Runs {
        let name = call.call.as_str();
        let session = call.args.get("session").and_then(Value::as_str).map(str::to_owned);
        let held = if ON_FOLDER.contains(&name) {
            session.map(Held::Folder)
        } else if ON_TERMINAL.contains(&name) {
            let terminal = call.args.get("terminal").and_then(Value::as_str);
            terminal.map(|terminal| Held::Terminal(terminal.to_owned()))
        } else if agents::COMMANDS.contains(&name) || agents::INSTALLS.contains(&name) {
            Some(Held::Agents)
        } else if on_projects(name) {
            Some(Held::Projects)
        } else if shared_memory::COMMANDS.contains(&name) {
            Some(Held::Notes)
        } else if is_command(name)
            && ![SLOW, agent_work::SLOW, pull_requests::COMMANDS]
                .iter()
                .any(|slow| slow.contains(&name))
        {
            session.map(Held::Log)
        } else {
            None
        };
        self.holds(held)
    }

    /// A call that names no session changes the log of `session`.
    pub(super) fn starts_on(&self, session: String) -> Runs {
        self.holds(Some(Held::Log(session)))
    }

    fn holds(&self, held: Option<Held>) -> Runs {
        if let Some(held) = &held {
            self.counts
                .send_modify(|running| *running.entry(held.clone()).or_default() += 1);
        }
        Runs {
            running: self.clone(),
            held,
        }
    }

    /// Until every quick command on `session` has its answer.
    pub(super) async fn answered(&self, session: &str) {
        self.none(Held::Log(session.to_owned())).await;
    }

    /// Until every command on the folder of `session` has its answer.
    pub(super) async fn answered_on_folder(&self, session: &str) {
        self.none(Held::Folder(session.to_owned())).await;
    }

    /// Until every call to `terminal` has its answer.
    pub(super) async fn answered_in_terminal(&self, terminal: &str) {
        self.none(Held::Terminal(terminal.to_owned())).await;
    }

    /// Until every change of the agents has its answer.
    pub(super) async fn answered_on_agents(&self) {
        self.none(Held::Agents).await;
    }

    /// A read of the agents: its first push says that they are read.
    pub(super) fn starts_on_agents(&self) -> Runs {
        self.holds(Some(Held::Agents))
    }

    /// Until every command on the projects has its answer.
    pub(super) async fn answered_on_projects(&self) {
        self.none(Held::Projects).await;
    }

    /// Until every command on the shared notes has its answer.
    pub(super) async fn answered_on_notes(&self) {
        self.none(Held::Notes).await;
    }

    async fn none(&self, held: Held) {
        let mut counts = self.counts.subscribe();
        let _ = counts.wait_for(|running| !running.contains_key(&held)).await;
    }

    /// Moves when a command on a folder had its answer.
    pub(super) fn folder_commands(&self) -> watch::Receiver<u64> {
        self.on_folder.subscribe()
    }

    /// Moves when a command on the shared notes had its answer.
    pub(super) fn note_commands(&self) -> watch::Receiver<u64> {
        self.on_notes.subscribe()
    }
}

impl Drop for Runs {
    fn drop(&mut self) {
        let Some(held) = &self.held else { return };
        self.running.counts.send_modify(|running| {
            if let Some(count) = running.get_mut(held) {
                *count -= 1;
                if *count == 0 {
                    running.remove(held);
                }
            }
        });
        let answered = match held {
            Held::Folder(_) => &self.running.on_folder,
            Held::Notes => &self.running.on_notes,
            _ => return,
        };
        answered.send_modify(|answered| *answered += 1);
    }
}

fn refused(refusal: Refusal) -> ErrorObject {
    match refusal {
        Refusal::PromptNotOpen => {
            ErrorObject::new("prompt_not_open", "The prompt is not open any more.").with_param("requestId")
        }
        Refusal::NoTurn => {
            ErrorObject::new("turn_not_found", "The session has no message with this turn.").with_param("message")
        }
        Refusal::NameTaken => ErrorObject::new("name_taken", "Another session has this name.").with_param("name"),
        Refusal::Argument(name, reason) => ErrorObject::new("invalid_request", reason).with_param(name),
        Refusal::Confirm(reason) => ErrorObject::new("confirmation_required", reason),
        // The same call gets the same answer, so it is no fault of the host's that an app would try again.
        Refusal::Refused(reason) => ErrorObject::new("invalid_request", reason),
    }
}

pub(super) fn not_started(why: NotStarted) -> ErrorObject {
    match why {
        NotStarted::Refused(error) => error,
        NotStarted::Failed(refusal) => refused(refusal),
    }
}

/// The key a retry of a command carries.
fn key(call: &Call) -> Answer<String> {
    match call.args.get("idempotencyKey") {
        Some(Value::String(key)) => Ok(key.clone()),
        _ => {
            let message = format!("{} changes state: send idempotencyKey.", call.call);
            Err(ErrorObject::new("idempotency_key_required", message).with_param("idempotencyKey"))
        }
    }
}

/// An app corrects a call that got `invalid_request`, and tries again after a fault of the host's, or once the person's
/// own agents can run, or once the service has its sign-in or a store that opens: each runs anew with the same key. So does a change of a shared note that was another one then:
/// its refusal has the text of the note, and is in no kept answer.
fn is_first_answer(error: &ErrorObject) -> bool {
    !matches!(
        error.code.as_str(),
        "invalid_request"
            | "server_error"
            | "custom_agents_unavailable"
            | "engine_signed_out"
            | "note_changed"
            | "shared_memory_off"
            | "store_unreadable"
    )
}

/// An answer as the store keeps it.
fn kept(answer: Answer) -> Value {
    match answer {
        Ok(ok) => json!({ "ok": ok }),
        Err(error) => json!({ "error": error }),
    }
}

fn first(mut kept: Value) -> Answer {
    if let Value::Object(ok) = kept["ok"].take() {
        return Ok(ok);
    }
    Err(serde_json::from_value(kept["error"].take()).unwrap_or_else(|error| failed(error.to_string())))
}

impl Client {
    pub(super) async fn command(&self, call: Call) -> Answer {
        self.knows_whose(&call.call).await;
        self.reachable()?;
        if ACTIONS.contains(&call.call.as_str()) {
            // Before the key: this refusal is no answer to keep.
            self.offers_actions(&call.call)?;
        }
        if call.call == ops::UpdateEngineSettings::INFO.name {
            self.settings_here(&call.call)?;
        }
        if call.call == ops::ChangeMcpServer::INFO.name {
            self.servers_here(&call.call)?;
        }
        if shared_memory::COMMANDS.contains(&call.call.as_str()) {
            self.notes_here(&call.call)?;
        }
        if agents::COMMANDS.contains(&call.call.as_str()) && !agents::offered(&self.server, self.peer)
            || agents::INSTALLS.contains(&call.call.as_str()) && !agents::installs_offered(&self.server, self.peer)
        {
            return Err(ErrorObject::new(
                "unknown_call",
                format!("This Nexus host does not offer {} here.", call.call),
            ));
        }
        if custom_agents::COMMANDS.contains(&call.call.as_str()) {
            self.custom_agents(&call.call)?;
        }
        let key = key(&call)?;
        if !QUIET.contains(&call.call.as_str()) {
            // The person is at work here: an idle machine stays up.
            self.server.hub.interacted(chrono::Utc::now().timestamp_millis());
        }
        let (name, mut args) = (call.call.clone(), call.args.clone());
        args.remove("idempotencyKey");
        if name == ops::ChangeMcpServer::INFO.name {
            super::mcp_servers::without_values(&mut args);
        }
        // The notes can change between two tries of one start.
        if name == ops::CreateSession::INFO.name {
            args.remove("notes");
        }
        let run = async {
            let began_so = self.cannot_tell();
            let answer = boxed(|| self.run(call)).await;
            let answer = self.as_known(began_so, answer);
            let keep = answer.as_ref().err().is_none_or(is_first_answer);
            (kept(answer), keep)
        };
        match boxed(|| self.workbench().command_once(&name, &args, &key, run)).await {
            Ok(Kept::Answer(answer)) => first(answer),
            Ok(Kept::Reused) => {
                let error = ErrorObject::new("idempotency_key_reused", "This key went with other arguments.");
                Err(error.with_param("idempotencyKey"))
            }
            Err(error) => Err(failed(error)),
        }
    }

    /// Whether this host has `session`, and the call can work on it. A session on an agent of the person's own takes the
    /// calls of [`super::own_sessions`] alone.
    pub(super) async fn held(&self, session: &str) -> Answer<()> {
        if self.is_own_session(session).await? {
            let message = "This call does nothing for a session on an agent of the person's own.";
            return Err(ErrorObject::new("invalid_request", message).with_param("session"));
        }
        let id = session.to_owned();
        read(self.workbench(), move |workbench| {
            match workbench.holds_session(&id).map_err(failed)? {
                true => Ok(()),
                false => Err(no_session(&id)),
            }
        })
        .await
    }

    pub(super) async fn row(&self, session: String) -> Answer<RowAnswer> {
        let place = self.place.clone();
        read(self.workbench(), move |workbench| {
            let now = workbench.session_now(&session, &place).map_err(failed)?;
            Ok(RowAnswer {
                row: now.ok_or_else(|| no_session(&session))?.row,
            })
        })
        .await
    }

    /// Each call's future is boxed ([`boxed`]), or a session's start would have no room left on the stack.
    async fn run(&self, call: Call) -> Answer {
        if let Some(answer) = boxed(|| self.on_own_session(&call)).await {
            return answer;
        }
        let api = &self.server.api;
        let done = Empty {};
        match call.call.as_str() {
            name if name == ops::CreateSession::INFO.name => {
                let args = args::<ops::CreateSession>(call.args)?;
                let (typed, key) = (&self.server.hub.typed, args.idempotency_key.clone());
                let started = typed
                    .run(&key, self.typed_here(), boxed(|| api.create_session(args)))
                    .await;
                let Started { session, start, turn } = started.map_err(not_started)?;
                let RowAnswer { row } = self.row(session).await?;
                ok::<ops::CreateSession>(&CreateSessionAnswer { row, start, turn })
            }
            name if name == ops::AddProject::INFO.name => {
                let AddProjectArgs { folder, picked, .. } = args::<ops::AddProject>(call.args)?;
                let folder = folder.trim().to_owned();
                let refused = |reason: String| ErrorObject::new("invalid_request", reason).with_param("folder");
                // Any other path would be read from this process's own folder.
                if !folder.starts_with('~') && !Path::new(&folder).is_absolute() {
                    return Err(refused(format!("{folder} is not a full path.")));
                }
                // Nobody at this computer picked a folder that comes from another device, so its settings wait for a yes.
                let picked = picked && self.peer == Peer::Local;
                let added = boxed(|| api.project_add(folder, picked)).await.map_err(refused)?;
                ok::<ops::AddProject>(&ProjectAnswer {
                    project: self.linked(project_row(added)).await?,
                })
            }
            name if name == ops::SendSessionMessage::INFO.name => {
                let args: SendSessionMessageArgs = args::<ops::SendSessionMessage>(call.args)?;
                self.held(&args.session).await?;
                let typed = &self.server.hub.typed;
                let sends = boxed(|| api.send_session_message(&args));
                let sent = typed.run(&args.idempotency_key, self.typed_here(), sends).await;
                ok::<ops::SendSessionMessage>(&sent.map_err(refused)?)
            }
            name if name == ops::ChangeQueuedMessage::INFO.name => {
                let args: ChangeQueuedMessageArgs = args::<ops::ChangeQueuedMessage>(call.args)?;
                self.held(&args.session).await?;
                let (typed, key) = (&self.server.hub.typed, args.idempotency_key.clone());
                typed
                    .run(&key, self.typed_here(), boxed(|| api.change_queued_message(args)))
                    .await
                    .map_err(refused)?;
                ok::<ops::ChangeQueuedMessage>(&done)
            }
            name if name == ops::AnswerSessionPrompt::INFO.name => {
                let args: AnswerSessionPromptArgs = args::<ops::AnswerSessionPrompt>(call.args)?;
                self.held(&args.session).await?;
                self.may_close(&args.session, &args.request_id)?;
                // A page that a command opens waits for the host, not for an agent: a prompt's answer is a no.
                if self.server.hub.v2.deny_apart(&args.request_id) {
                    return ok::<ops::AnswerSessionPrompt>(&done);
                }
                boxed(|| api.answer_session_prompt(args)).await.map_err(refused)?;
                ok::<ops::AnswerSessionPrompt>(&done)
            }
            name if name == ops::InterruptSession::INFO.name => {
                let SessionCommandArgs { session, .. } = args::<ops::InterruptSession>(call.args)?;
                self.held(&session).await?;
                api.interrupt(&session).map_err(|reason| refused(reason.into()))?;
                ok::<ops::InterruptSession>(&done)
            }
            name if name == ops::StopSession::INFO.name => {
                let StopSessionArgs { session, restart, .. } = args::<ops::StopSession>(call.args)?;
                self.held(&session).await?;
                let stopped = match restart {
                    Some(true) => api.restart(&session),
                    _ => api.stop(&session),
                };
                stopped.map_err(|reason| refused(reason.into()))?;
                ok::<ops::StopSession>(&done)
            }
            name if name == ops::RewindSession::INFO.name => {
                let RewindSessionArgs { session, to, .. } = args::<ops::RewindSession>(call.args)?;
                self.held(&session).await?;
                let to = i64::try_from(to.0).unwrap_or(i64::MAX);
                let rewound = boxed(|| api.rewind_message(&session, to)).await;
                rewound.map_err(|reason| refused(reason.into()))?;
                ok::<ops::RewindSession>(&done)
            }
            name if name == ops::ConfigureSession::INFO.name => {
                let args: ConfigureSessionArgs = args::<ops::ConfigureSession>(call.args)?;
                self.held(&args.session).await?;
                let session = args.session.clone();
                boxed(|| api.configure_session(args)).await.map_err(refused)?;
                ok::<ops::ConfigureSession>(&self.row(session).await?)
            }
            name if name == ops::UpdateSession::INFO.name => {
                let args: UpdateSessionArgs = args::<ops::UpdateSession>(call.args)?;
                self.held(&args.session).await?;
                let session = args.session.clone();
                boxed(|| api.update_session(args)).await.map_err(refused)?;
                ok::<ops::UpdateSession>(&self.row(session).await?)
            }
            name if name == ops::DeleteSession::INFO.name => {
                let args: DeleteSessionArgs = args::<ops::DeleteSession>(call.args)?;
                self.held(&args.session).await?;
                let discard = args.discard_uncommitted == Some(true);
                let left = boxed(|| api.delete_session(&args.session, discard))
                    .await
                    .map_err(refused)?;
                self.close_terminals(args.session).await;
                ok::<ops::DeleteSession>(&DeleteSessionAnswer { left })
            }
            name if name == ops::StartFromSession::INFO.name => {
                let args: StartFromSessionArgs = args::<ops::StartFromSession>(call.args)?;
                self.held(&args.session).await?;
                let started = boxed(|| api.start_from_session(args)).await.map_err(refused)?;
                ok::<ops::StartFromSession>(&self.row(started).await?)
            }
            name if name == ops::FinishSession::INFO.name => {
                let FinishSessionArgs { session, how, .. } = args::<ops::FinishSession>(call.args)?;
                self.held(&session).await?;
                let finished = boxed(|| api.finish_session(&session, how)).await.map_err(refused)?;
                if finished.deleted {
                    self.close_terminals(session).await;
                }
                ok::<ops::FinishSession>(&finished)
            }
            name if name == ops::AddSessionCard::INFO.name => {
                let AddSessionCardArgs { session, card, .. } = args::<ops::AddSessionCard>(call.args)?;
                self.held(&session).await?;
                boxed(|| api.add_session_card(session, card)).await.map_err(refused)?;
                ok::<ops::AddSessionCard>(&done)
            }
            name if name == ops::AnswerSessionRequest::INFO.name => {
                let args: AnswerSessionRequestArgs = args::<ops::AnswerSessionRequest>(call.args)?;
                self.held(&args.session).await?;
                let answered = boxed(|| api.answer_session_request(args.session, args.request, args.answer)).await;
                answered.map_err(|refusal| match refusal {
                    Refusal::PromptNotOpen => super::ui::not_open(),
                    refusal => refused(refusal),
                })?;
                ok::<ops::AnswerSessionRequest>(&done)
            }
            name if name == ops::UndoSessionAction::INFO.name => {
                let UndoSessionActionArgs { session, run, .. } = args::<ops::UndoSessionAction>(call.args)?;
                self.held(&session).await?;
                boxed(|| api.undo_session_action(session, run)).await.map_err(refused)?;
                ok::<ops::UndoSessionAction>(&done)
            }
            name if name == ops::UploadAttachment::INFO.name => {
                let args: UploadAttachmentArgs = args::<ops::UploadAttachment>(call.args)?;
                if let Some(session) = &args.session {
                    self.held(session).await?;
                }
                let attachment = boxed(|| api.upload_attachment(args)).await.map_err(refused)?;
                ok::<ops::UploadAttachment>(&UploadAttachmentAnswer { attachment })
            }
            name if name == ops::WriteSessionFile::INFO.name => boxed(|| self.write_file(call)).await,
            name if name == ops::DeleteSessionFile::INFO.name => boxed(|| self.delete_file(call)).await,
            name if name == ops::RunSessionGit::INFO.name => boxed(|| self.run_git(call)).await,
            name if name == ops::OpenSessionPullRequest::INFO.name => boxed(|| self.open_pull_request(call)).await,
            name if extras::COMMANDS.contains(&name) => boxed(|| self.change_extras(call)).await,
            name if agent_work::COMMANDS.contains(&name) => boxed(|| self.change_agent_work(call)).await,
            name if pull_requests::COMMANDS.contains(&name) => boxed(|| self.change_pull_request(call)).await,
            name if git_setup::COMMANDS.contains(&name) => boxed(|| self.set_git_identity(call)).await,
            name if projects::COMMANDS.contains(&name) => boxed(|| self.clone_project(call)).await,
            name if project_settings::COMMANDS.contains(&name) => boxed(|| self.change_project(call)).await,
            name if own_worktrees::COMMANDS.contains(&name) => boxed(|| self.own_worktrees(call)).await,
            name if custom_agents::COMMANDS.contains(&name) => boxed(|| self.change_custom_agents(call)).await,
            name if schedules::COMMANDS.contains(&name) => boxed(|| self.change_schedules(call)).await,
            name if agents::COMMANDS.contains(&name) => boxed(|| self.change_agents(call)).await,
            name if agents::INSTALLS.contains(&name) => boxed(|| self.change_installs(call)).await,
            name if shared_memory::COMMANDS.contains(&name) => boxed(|| self.change_notes(call)).await,
            name if ON_TERMINAL.contains(&name) => boxed(|| self.terminal(call)).await,
            name if name == ops::RunAppAction::INFO.name => boxed(|| self.run_action(call)).await,
            name if name == ops::UndoAppAction::INFO.name => boxed(|| self.undo_action(call)).await,
            name if name == ops::UpdateEngineSettings::INFO.name => boxed(|| self.change_engine_settings(call)).await,
            name if name == ops::ChangeMcpServer::INFO.name => boxed(|| self.change_mcp_server(call)).await,
            name => Err(ErrorObject::new(
                "unknown_call",
                format!("This Nexus host does not offer {name}."),
            )),
        }
    }
}
