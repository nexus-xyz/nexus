//! The operation table: each operation's name, arguments, answer, scope, level, servers and pushes.
//! Names are Gateway's `operationId`s: where a REST twin exists, it has the same name.

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::agent_installs::*;
use crate::agent_work::*;
use crate::agents::*;
use crate::args::*;
use crate::cancel_start::*;
use crate::cloud_notes::*;
use crate::custom_agents::*;
use crate::delete_file::*;
use crate::engine_settings::*;
use crate::engine_update::EngineUpdateChanged;
use crate::extras::*;
use crate::folders::*;
use crate::git_setup::{DraftSessionTextAnswer, DraftSessionTextArgs, GitIdentity, SetGitIdentityArgs};
use crate::machines::*;
use crate::mcp_servers::*;
use crate::own_worktrees::*;
use crate::project_files::*;
use crate::project_settings::*;
use crate::projects::*;
use crate::pull_requests::*;
use crate::related::*;
use crate::requests::*;
use crate::rewind::*;
use crate::schedules::*;
use crate::session_directory::SessionDirectory;
use crate::shared_memory::*;
use crate::start::*;
use crate::terminals::*;
use crate::workspace::*;

/// One operation, as a type: `ops::SendSessionMessage` and its argument and answer types.
pub trait Operation {
    type Args: Serialize + DeserializeOwned + JsonSchema;
    type Answer: Serialize + DeserializeOwned + JsonSchema;
    const INFO: OpInfo;
}

/// What the table says about one operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpInfo {
    pub name: &'static str,
    /// What it does, in a sentence or two: the spec's table prints it.
    pub summary: &'static str,
    /// The OAuth scope a third-party token needs. `None`: no scope.
    pub scope: Option<&'static str>,
    pub level: Level,
    pub servers: Servers,
    /// The server feature that offers it. `None`: every server offers it.
    pub feature: Option<&'static str>,
    /// It changes state, so its `args` carry an `idempotencyKey`.
    pub changes_state: bool,
    /// The pushes its subscription sends. Empty for a plain call.
    pub pushes: &'static [&'static str],
}

/// How an operation may change ([`docs/openapi/DEPRECATION.md`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Follows the deprecation policy.
    Stable,
    /// Can change with 30 days' notice.
    Beta,
    /// Nexus apps only. A third-party token gets `client_scope`.
    Internal,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Stable => "stable",
            Level::Beta => "beta",
            Level::Internal => "internal",
        }
    }
}

/// Which servers offer an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Servers {
    Both,
    Gateway,
    Engine,
}

impl Servers {
    pub fn names(self) -> &'static [&'static str] {
        match self {
            Servers::Both => &["gateway", "engine"],
            Servers::Gateway => &["gateway"],
            Servers::Engine => &["engine"],
        }
    }
}

/// Writes one schema into a generator and answers it, or a reference to it.
pub type SchemaFn = fn(&mut SchemaGenerator) -> Schema;

/// One row of [`TABLE`] with its schemas: what `protocol.json` lists.
#[derive(Debug, Clone, Copy)]
pub struct OpEntry {
    pub info: OpInfo,
    pub args: SchemaFn,
    pub answer: SchemaFn,
}

macro_rules! operations {
    ($(
        $(#[doc = $summary:literal])+
        $ty:ident = $name:literal ($args:ty => $answer:ty) {
            scope: $scope:expr, level: $level:ident, servers: $servers:ident, feature: $feature:expr,
            changes_state: $changes:literal, pushes: [$($push:literal),*] $(,)?
        }
    )+) => {
        $(
            $(#[doc = $summary])+
            #[derive(Debug, Clone, Copy)]
            pub struct $ty;

            impl Operation for $ty {
                type Args = $args;
                type Answer = $answer;
                const INFO: OpInfo = OpInfo {
                    name: $name,
                    summary: concat!($($summary),+).trim_ascii(),
                    scope: $scope,
                    level: Level::$level,
                    servers: Servers::$servers,
                    feature: $feature,
                    changes_state: $changes,
                    pushes: &[$($push),*],
                };
            }
        )+

        /// Every operation, in the spec's order.
        pub const TABLE: &[OpEntry] = &[$(
            OpEntry {
                info: <$ty as Operation>::INFO,
                args: |generator| generator.subschema_for::<$args>(),
                answer: |generator| generator.subschema_for::<$answer>(),
            },
        )+];
    };
}

const SESSIONS: Option<&str> = Some("sessions");
const RELATED_SESSIONS: Option<&str> = Some("relatedSessions");
const SESSION_REQUESTS: Option<&str> = Some("sessionRequests");
const ACCOUNT: Option<&str> = Some("account");
const ACTIONS: Option<&str> = Some("actions");
const WORKSPACE: Option<&str> = Some("workspace");
const FULL_WORKSPACE: Option<&str> = Some("fullWorkspace");
const WORKSPACE_EXTRAS: Option<&str> = Some("workspaceExtras");
const AGENT_WORK: Option<&str> = Some("agentWork");
const REWIND_FILES: Option<&str> = Some("rewindFiles");
const PULL_REQUESTS: Option<&str> = Some("pullRequests");
const PULL_REQUEST_WATCH: Option<&str> = Some("pullRequestWatch");
const GIT_SETUP: Option<&str> = Some("gitSetup");
const TERMINAL_LIST: Option<&str> = Some("terminalList");
const DELETE_FILE: Option<&str> = Some("deleteFile");
const CANCEL_START: Option<&str> = Some("cancelStart");
const PROJECT_SETTINGS: Option<&str> = Some("projectSettings");
const PROJECT_FILES: Option<&str> = Some("projectFiles");
const FOLDERS: Option<&str> = Some("folders");
const PROJECTS: Option<&str> = Some("projects");
const CLOUD_CLONES: Option<&str> = Some("cloudClones");
const MACHINES: Option<&str> = Some("machines");
const ENGINE_SETTINGS: Option<&str> = Some("engineSettings");
const ENGINE_UPDATE: Option<&str> = Some("engineUpdate");
const MCP_SERVERS: Option<&str> = Some("mcpServers");
const KEEP_SIGN_IN: Option<&str> = Some("keepSignIn");
const FRESH_STORE: Option<&str> = Some("freshStore");
const OWN_WORKTREES: Option<&str> = Some("ownWorktrees");
const SCHEDULES: Option<&str> = Some("schedules");
const AGENTS: Option<&str> = Some("agents");
const SHARED_MEMORY: Option<&str> = Some("sharedMemory");
const AGENT_ACCOUNTS: Option<&str> = Some("agentAccounts");
const CUSTOM_AGENTS: Option<&str> = Some("customAgents");
const AGENT_INSTALLS: Option<&str> = Some("agentInstalls");
const TERMINALS: Option<&str> = Some("terminals");
const SESSION_CARDS: Option<&str> = Some("sessionCards");
const COMMAND_HISTORY: Option<&str> = Some("commandHistory");
const SESSION_DIRECTORY: Option<&str> = Some("sessionDirectory");

operations! {
    /// Answers `{now}`.
    Ping = "ping" (Empty => PingAnswer) {
        scope: None, level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// Puts a new token on a live connection.
    RefreshAuth = "refreshAuth" (RefreshAuthArgs => RefreshAuthAnswer) {
        scope: None, level: Stable, servers: Gateway, feature: None, changes_state: false, pushes: []
    }
    /// Ends a subscription.
    Unwatch = "unwatch" (UnwatchArgs => Empty) {
        scope: None, level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// The person and their current organization.
    Whoami = "whoami" (Empty => WhoamiAnswer) {
        scope: None, level: Stable, servers: Gateway, feature: ACCOUNT, changes_state: false, pushes: []
    }
    /// The person's organizations.
    ListOrgs = "listOrgs" (Empty => ListOrgsAnswer) {
        scope: Some("org.read"), level: Stable, servers: Gateway, feature: ACCOUNT, changes_state: false, pushes: []
    }
    /// The projects the person can see.
    ListProjects = "listProjects" (ListProjectsArgs => ListProjectsAnswer) {
        scope: Some("projects.use"), level: Stable, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// The projects the person can see, archived ones too, then each change.
    WatchProjects = "watchProjects" (Empty => WatchAnswer) {
        scope: Some("projects.use"), level: Beta, servers: Both, feature: PROJECTS, changes_state: false,
        pushes: ["projectsChanged", "lagged", "subscriptionEnded"]
    }
    /// Clones a repository on the engine's computer, and adds the clone as a project. It answers when the clone starts.
    CloneProject = "cloneProject" (CloneProjectArgs => CloneProjectAnswer) {
        scope: None, level: Internal, servers: Engine, feature: PROJECTS, changes_state: true, pushes: []
    }
    /// Clones every repository of a project of the organization into one folder, and links the folder to the project.
    CloneCloudProject = "cloneCloudProject" (CloneCloudProjectArgs => CloneProjectAnswer) {
        scope: None, level: Internal, servers: Engine, feature: CLOUD_CLONES, changes_state: true, pushes: []
    }
    /// Adds a folder on the engine's computer as a project. A folder that is one already gives that project.
    AddProject = "addProject" (AddProjectArgs => ProjectAnswer) {
        scope: None, level: Internal, servers: Engine, feature: None, changes_state: true, pushes: []
    }
    /// The folders in a folder of the engine's computer, for the person who looks for one to add as a project.
    ListFolders = "listFolders" (ListFoldersArgs => ListFoldersAnswer) {
        scope: None, level: Internal, servers: Engine, feature: FOLDERS, changes_state: false, pushes: []
    }
    /// A project's name, whether it is pinned or archived, its setup script, and what its agents share.
    GetProjectSettings = "getProjectSettings" (GetProjectSettingsArgs => ProjectSettings) {
        scope: None, level: Internal, servers: Engine, feature: PROJECT_SETTINGS, changes_state: false, pushes: []
    }
    /// Renames a project, pins it, archives it, links it to a project of the organization, or changes its setup script
    /// or what its agents share.
    UpdateProject = "updateProject" (UpdateProjectArgs => ProjectSettings) {
        scope: None, level: Internal, servers: Engine, feature: PROJECT_SETTINGS, changes_state: true, pushes: []
    }
    /// Finds files of a project by name, before any session runs in it.
    SearchProjectFiles = "searchProjectFiles" (SearchProjectFilesArgs => SearchProjectFilesAnswer) {
        scope: None, level: Internal, servers: Engine, feature: PROJECT_FILES, changes_state: false, pushes: []
    }
    /// Takes a project off the list and archives its sessions. Its folder stays.
    RemoveProject = "removeProject" (RemoveProjectArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: PROJECT_SETTINGS, changes_state: true, pushes: []
    }
    /// Makes folders that an older app made the sessions' own, after an update replaced that app. It deletes nothing.
    OwnSessionWorktrees = "ownSessionWorktrees" (OwnSessionWorktreesArgs => OwnSessionWorktreesAnswer) {
        scope: None, level: Internal, servers: Engine, feature: OWN_WORKTREES, changes_state: true, pushes: []
    }
    /// What the person set for the engine: subsessions, worktrees, hooks and conversations from other tools.
    GetEngineSettings = "getEngineSettings" (Empty => EngineSettings) {
        scope: None, level: Internal, servers: Engine, feature: ENGINE_SETTINGS, changes_state: false, pushes: []
    }
    /// Changes some of these settings. It keeps every setting that the call leaves out.
    UpdateEngineSettings = "updateEngineSettings" (UpdateEngineSettingsArgs => EngineSettings) {
        scope: None, level: Internal, servers: Engine, feature: ENGINE_SETTINGS, changes_state: true, pushes: []
    }
    /// What an update of this engine waits for, then each change.
    WatchEngineUpdate = "watchEngineUpdate" (Empty => WatchAnswer) {
        scope: None, level: Internal, servers: Engine, feature: ENGINE_UPDATE, changes_state: false,
        pushes: ["engineUpdateChanged", "lagged", "subscriptionEnded"]
    }
    /// The person's own MCP servers on this computer.
    ListMcpServers = "listMcpServers" (Empty => McpServers) {
        scope: None, level: Internal, servers: Engine, feature: MCP_SERVERS, changes_state: false, pushes: []
    }
    /// Adds, changes, turns on or off, or removes one MCP server. Answers the whole list.
    ChangeMcpServer = "changeMcpServer" (ChangeMcpServerArgs => McpServers) {
        scope: None, level: Internal, servers: Engine, feature: MCP_SERVERS, changes_state: true, pushes: []
    }
    /// The scheduled sessions of the engine's computer.
    ListSchedules = "listSchedules" (Empty => ListSchedulesAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: false, pushes: []
    }
    /// The same schedules, then each change.
    WatchSchedules = "watchSchedules" (Empty => WatchAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: false,
        pushes: ["schedulesChanged", "lagged", "subscriptionEnded"]
    }
    /// A schedule and its prompt.
    GetSchedule = "getSchedule" (GetScheduleArgs => GetScheduleAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: false, pushes: []
    }
    /// Adds a schedule.
    AddSchedule = "addSchedule" (AddScheduleArgs => ScheduleAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: true, pushes: []
    }
    /// Changes a schedule, or turns it on or off.
    UpdateSchedule = "updateSchedule" (UpdateScheduleArgs => ScheduleAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: true, pushes: []
    }
    /// Deletes a schedule. The sessions it started stay.
    DeleteSchedule = "deleteSchedule" (ScheduleCommandArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: true, pushes: []
    }
    /// Starts a run now, also of a schedule that is off, and gives the row of its session.
    RunSchedule = "runSchedule" (ScheduleCommandArgs => RowAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: true, pushes: []
    }
    // It takes no idempotencyKey: a server keeps the answer that goes with a key, and this one has a secret. A second
    // call makes another token, so a lost answer needs no more than that.
    /// Turns a schedule's webhook on with a new token, or off.
    SetScheduleWebhook = "setScheduleWebhook" (SetScheduleWebhookArgs => SetScheduleWebhookAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SCHEDULES, changes_state: false, pushes: []
    }
    /// Whether shared memory is on, and the notes that the person's agents share on this computer, then each change.
    WatchSharedMemory = "watchSharedMemory" (Empty => WatchAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: false,
        pushes: ["sharedMemoryChanged", "lagged", "subscriptionEnded"]
    }
    /// Turns shared memory on or off. The notes stay.
    SetSharedMemory = "setSharedMemory" (SetSharedMemoryArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// The notes of a place, or the ones that match a search, in pages.
    ListNotes = "listNotes" (ListNotesArgs => ListNotesAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: false, pushes: []
    }
    /// A note and its whole text.
    GetNote = "getNote" (GetNoteArgs => NoteAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: false, pushes: []
    }
    /// The repositories that have notes or a project.
    ListNoteRepositories = "listNoteRepositories" (Empty => ListNoteRepositoriesAnswer) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: false, pushes: []
    }
    /// The notes that a new cloud session may read, for `createSession`. The person's own notes never are among them.
    ReadNotesForCloud = "readNotesForCloud" (ReadNotesForCloudArgs => CloudNotes) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: false, pushes: []
    }
    /// Adds a note of the person's.
    AddNote = "addNote" (AddNoteArgs => NoteSaved) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Puts another text in a note, moves it to another place, or copies it there.
    ChangeNote = "changeNote" (ChangeNoteArgs => NoteSaved) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Deletes notes, all of them or none. There is no undo.
    DeleteNotes = "deleteNotes" (DeleteNotesArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Deletes every note of a place, or every note. There is no undo.
    ClearNotes = "clearNotes" (ClearNotesArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Gives the notes of a repository to the repository that a folder is in.
    MoveNotes = "moveNotes" (MoveNotesArgs => NoteCount) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Copies the notes of an agent's own memory. A note from an earlier import gets its new text.
    ImportNotes = "importNotes" (ImportNotesArgs => NoteCount) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Copies notes to an agent's own memory, or to a Markdown file.
    ExportNotes = "exportNotes" (ExportNotesArgs => NoteCount) {
        scope: None, level: Internal, servers: Engine, feature: SHARED_MEMORY, changes_state: true, pushes: []
    }
    /// Organizations and projects, then each change.
    WatchAccount = "watchAccount" (Empty => WatchAnswer) {
        scope: Some("org.read"), level: Beta, servers: Gateway, feature: ACCOUNT, changes_state: false,
        pushes: ["accountChanged", "lagged", "subscriptionEnded"]
    }
    /// The person's cloud machines, then each change.
    WatchMachines = "watchMachines" (Empty => WatchAnswer) {
        scope: None, level: Internal, servers: Gateway, feature: MACHINES, changes_state: false,
        pushes: ["machinesChanged", "lagged", "subscriptionEnded"]
    }
    /// Wakes a cloud machine, puts it to sleep, or keeps it awake.
    ChangeMachine = "changeMachine" (ChangeMachineArgs => MachineAnswer) {
        scope: None, level: Internal, servers: Gateway, feature: MACHINES, changes_state: true, pushes: []
    }
    /// The coding agents of the server, their accounts and what is left of their plans, then each change.
    WatchAgents = "watchAgents" (WatchAgentsArgs => WatchAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENTS, changes_state: false,
        pushes: ["agentsChanged", "lagged", "subscriptionEnded"]
    }
    // It changes nothing that the person has. The server reads again what it can read at any time.
    /// Reads the agents and their accounts again now.
    CheckAgents = "checkAgents" (CheckAgentsArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: AGENTS, changes_state: false, pushes: []
    }
    /// Starts the sign-in of an agent's account. The agent's `signIn` says how it goes.
    SignInAgent = "signInAgent" (SignInAgentArgs => SignInAgentAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENT_ACCOUNTS, changes_state: true, pushes: []
    }
    /// Gives a sign-in the code from its page, starts it again with a device code, or cancels it.
    ContinueAgentSignIn = "continueAgentSignIn" (ContinueAgentSignInArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: AGENT_ACCOUNTS, changes_state: true, pushes: []
    }
    /// Picks the account of new sessions, sets how sessions move between accounts, signs one out, or uses a reset.
    ChangeAgent = "changeAgent" (ChangeAgentArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: AGENT_ACCOUNTS, changes_state: true, pushes: []
    }
    /// The approved agents of the person's own.
    ListCustomAgents = "listCustomAgents" (Empty => ListCustomAgentsAnswer) {
        scope: None, level: Internal, servers: Engine, feature: CUSTOM_AGENTS, changes_state: false, pushes: []
    }
    /// All of an agent that a session's agent proposes, for the person to decide on.
    ReviewCustomAgent = "reviewCustomAgent" (ReviewCustomAgentArgs => ReviewCustomAgentAnswer) {
        scope: None, level: Internal, servers: Engine, feature: CUSTOM_AGENTS, changes_state: false, pushes: []
    }
    /// Approves an agent of the person's own, exactly as a review showed it.
    ApproveCustomAgent = "approveCustomAgent" (ApproveCustomAgentArgs => ApproveCustomAgentAnswer) {
        scope: None, level: Internal, servers: Engine, feature: CUSTOM_AGENTS, changes_state: true, pushes: []
    }
    /// Declines a proposed agent.
    DeclineCustomAgent = "declineCustomAgent" (DeclineCustomAgentArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: CUSTOM_AGENTS, changes_state: true, pushes: []
    }
    /// Takes an approval back. The agent's sessions stop, and no new one starts.
    RevokeCustomAgent = "revokeCustomAgent" (RevokeCustomAgentArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: CUSTOM_AGENTS, changes_state: true, pushes: []
    }
    /// Starts a session on an approved agent.
    StartCustomAgent = "startCustomAgent" (StartCustomAgentArgs => StartCustomAgentAnswer) {
        scope: None, level: Internal, servers: Engine, feature: CUSTOM_AGENTS, changes_state: true, pushes: []
    }
    /// Installs a missing agent, or updates one, on the engine's computer. It answers when the installer starts.
    InstallAgent = "installAgent" (InstallAgentArgs => InstallAgentAnswer) {
        scope: None, level: Internal, servers: Engine, feature: AGENT_INSTALLS, changes_state: true, pushes: []
    }
    /// Stops an install or an update that runs.
    CancelAgentInstall = "cancelAgentInstall" (CancelAgentInstallArgs => Empty) {
        scope: None, level: Internal, servers: Engine, feature: AGENT_INSTALLS, changes_state: true, pushes: []
    }
    /// A page of session rows.
    ListSessions = "listSessions" (ListSessionsArgs => ListSessionsAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The person's sessions on their other computers, on cloud machines and in bot runs, from Gateway's directory.
    ListSessionDirectory = "listSessionDirectory" (Empty => SessionDirectory) {
        scope: None, level: Internal, servers: Engine, feature: SESSION_DIRECTORY, changes_state: false, pushes: []
    }
    /// The same rows, then each change.
    WatchSessions = "watchSessions" (WatchSessionsArgs => WatchAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false,
        pushes: ["sessionsChanged", "lagged", "subscriptionEnded"]
    }
    /// One row, its open prompts and its current turn.
    GetSession = "getSession" (SessionArgs => GetSessionAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// A page of stored events after a `seq`.
    ListSessionEvents = "listSessionEvents" (ListSessionEventsArgs => ListSessionEventsAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// Events after a `seq`, then live events and deltas.
    WatchSession = "watchSession" (WatchSessionArgs => WatchSessionAnswer) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false,
        pushes: ["sessionEvents", "sessionLive", "sessionDelta", "sessionQueue", "sessionRequests", "lagged", "subscriptionEnded"]
    }
    /// A turn's state and result. It can wait for the turn's end.
    GetTurn = "getTurn" (GetTurnArgs => crate::turns::Turn) {
        scope: Some("sessions.read"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The agent's tools, and what each needs from an app.
    ListSessionTools = "listSessionTools" (ListSessionToolsArgs => ListSessionToolsAnswer) {
        scope: Some("sessions.read"), level: Beta, servers: Engine, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// The agents and models the person can pick.
    ListModels = "listModels" (Empty => ListModelsAnswer) {
        scope: Some("models.use"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// Sends a message. It starts a turn, joins the running one, or waits in the queue.
    SendSessionMessage = "sendSessionMessage" (SendSessionMessageArgs => SendSessionMessageAnswer) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Edits, moves, holds, sends now or cancels a queued message.
    ChangeQueuedMessage = "changeQueuedMessage" (ChangeQueuedMessageArgs => Empty) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Answers an open prompt.
    AnswerSessionPrompt = "answerSessionPrompt" (AnswerSessionPromptArgs => Empty) {
        scope: Some("sessions.decide"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Stops the running turn. The session stays open.
    InterruptSession = "interruptSession" (SessionCommandArgs => Empty) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Changes the agent, the model, the effort, the mode, fast mode, or who pays.
    ConfigureSession = "configureSession" (ConfigureSessionArgs => RowAnswer) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Goes back to an earlier message.
    RewindSession = "rewindSession" (RewindSessionArgs => Empty) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Adds what the app itself did in the session to the log: a voice call or a purchase.
    AddSessionCard = "addSessionCard" (AddSessionCardArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: SESSION_CARDS, changes_state: true, pushes: []
    }
    /// Uploads a file in chunks, for a later message.
    UploadAttachment = "uploadAttachment" (UploadAttachmentArgs => UploadAttachmentAnswer) {
        scope: Some("sessions.steer"), level: Beta, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// The start for an intent, and the values this caller may pick. Changes nothing.
    ResolveSessionStart = "resolveSessionStart" (StartIntent => ResolveSessionStartAnswer) {
        scope: Some("sessions.start"), level: Stable, servers: Both, feature: SESSIONS, changes_state: false, pushes: []
    }
    /// Starts a session from an intent.
    CreateSession = "createSession" (CreateSessionArgs => CreateSessionAnswer) {
        scope: Some("sessions.start"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Ends a session. It stays readable.
    StopSession = "stopSession" (StopSessionArgs => Empty) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Renames, names, archives, pins, settles or snoozes a session, or sets if it continues at a limit's reset.
    UpdateSession = "updateSession" (UpdateSessionArgs => RowAnswer) {
        scope: Some("sessions.steer"), level: Stable, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Deletes a session and its events.
    DeleteSession = "deleteSession" (DeleteSessionArgs => DeleteSessionAnswer) {
        scope: None, level: Internal, servers: Both, feature: SESSIONS, changes_state: true, pushes: []
    }
    /// Ends the start of a cloud session before its agent has the first message. Nothing of the session stays.
    CancelSessionStart = "cancelSessionStart" (CancelSessionStartArgs => Empty) {
        scope: None, level: Internal, servers: Gateway, feature: CANCEL_START, changes_state: true, pushes: []
    }
    /// Starts a fork, a side chat or a subsession of a session.
    StartFromSession = "startFromSession" (StartFromSessionArgs => RowAnswer) {
        scope: None, level: Internal, servers: Both, feature: RELATED_SESSIONS, changes_state: true, pushes: []
    }
    /// Sends back, merges, keeps, discards or closes a session that comes from another one.
    FinishSession = "finishSession" (FinishSessionArgs => FinishSessionAnswer) {
        scope: None, level: Internal, servers: Both, feature: RELATED_SESSIONS, changes_state: true, pushes: []
    }
    /// Answers an agent's request to start a session or to run an app action.
    AnswerSessionRequest = "answerSessionRequest" (AnswerSessionRequestArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: SESSION_REQUESTS, changes_state: true, pushes: []
    }
    /// Undoes an app action that a session's agent ran.
    UndoSessionAction = "undoSessionAction" (UndoSessionActionArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: SESSION_REQUESTS, changes_state: true, pushes: []
    }
    /// Stops a sub-agent or a command of the agent, or moves its command to the background.
    ChangeTask = "changeTask" (ChangeTaskArgs => ChangeTaskAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: true,
        pushes: []
    }
    /// The latest output of a command that the agent runs in the background.
    ReadTaskOutput = "readTaskOutput" (ReadTaskOutputArgs => ReadTaskOutputAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: false,
        pushes: []
    }
    /// Makes the agent sum up the conversation, so its context has room.
    CompactSession = "compactSession" (CompactSessionArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: true,
        pushes: []
    }
    /// What the agent's process says of itself now: model, payer, account, MCP servers and skills.
    GetSessionConnection = "getSessionConnection" (SessionArgs => GetSessionConnectionAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: false,
        pushes: []
    }
    /// Stops the project's setup script. The messages that wait then go to the agent.
    StopSessionSetup = "stopSessionSetup" (SessionCommandArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: true,
        pushes: []
    }
    /// Puts the files back as they were at the end of a turn, or counts them.
    RestoreSessionFiles = "restoreSessionFiles" (RestoreSessionFilesArgs => RestoreSessionFilesAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: true,
        pushes: []
    }
    /// Goes back to an earlier message and puts the files back too: both, or neither.
    RewindSessionWithFiles = "rewindSessionWithFiles" (RewindSessionWithFilesArgs => RewindSessionWithFilesAnswer) {
        scope: None, level: Internal, servers: Both, feature: REWIND_FILES, changes_state: true,
        pushes: []
    }
    /// Moves the session to a worktree of its own, or removes its worktree.
    ChangeSessionWorktree = "changeSessionWorktree" (ChangeSessionWorktreeArgs => RowAnswer) {
        scope: None, level: Internal, servers: Both, feature: AGENT_WORK, changes_state: true,
        pushes: []
    }
    /// The action catalog this server offers.
    ListAppActions = "listAppActions" (Empty => ListAppActionsAnswer) {
        scope: Some("actions.use"), level: Beta, servers: Both, feature: ACTIONS, changes_state: false, pushes: []
    }
    /// Runs one action.
    RunAppAction = "runAppAction" (RunAppActionArgs => RunAppActionAnswer) {
        scope: Some("actions.use"), level: Beta, servers: Both, feature: ACTIONS, changes_state: true, pushes: []
    }
    /// Undoes a reversible action.
    UndoAppAction = "undoAppAction" (UndoAppActionArgs => Empty) {
        scope: Some("actions.use"), level: Beta, servers: Both, feature: ACTIONS, changes_state: true, pushes: []
    }
    /// Answers a request that the server sent to this app.
    AnswerUiRequest = "answerUiRequest" (AnswerUiRequestArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: None, changes_state: false, pushes: []
    }
    /// Signs the local engine in to an account.
    // No idempotency key, as `refreshAuth`: signing in twice changes nothing more, and no token goes in the store.
    SignInEngine = "signInEngine" (SignInEngineArgs => SignInAnswer) {
        scope: None, level: Internal, servers: Engine, feature: None, changes_state: false, pushes: []
    }
    /// Signs the local engine out, and forgets the sign-in that it kept. The agents that run on the account stop first.
    SignOutEngine = "signOutEngine" (Empty => SignInAnswer) {
        scope: None, level: Internal, servers: Engine, feature: KEEP_SIGN_IN, changes_state: false, pushes: []
    }
    /// Starts a new store of saved sign-ins and keys, when the engine's own never opens again. Only on the person's yes.
    // No idempotency key: a store that opens stays as it is, so a second call changes nothing more.
    StartFreshStore = "startFreshStore" (Empty => Empty) {
        scope: None, level: Internal, servers: Engine, feature: FRESH_STORE, changes_state: false, pushes: []
    }
    /// A page of the entries in a folder.
    ListSessionFiles = "listSessionFiles" (ListSessionFilesArgs => ListSessionFilesAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: []
    }
    /// Finds files by name, or lines by text.
    SearchSessionFiles = "searchSessionFiles" (SearchSessionFilesArgs => SearchSessionFilesAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: []
    }
    /// Reads a file or a range, with its `sha256`.
    ReadSessionFile = "readSessionFile" (ReadSessionFileArgs => ReadSessionFileAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: []
    }
    /// Writes a file, if it still has the `sha256` the app read.
    WriteSessionFile = "writeSessionFile" (WriteSessionFileArgs => WriteSessionFileAnswer) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE, changes_state: true,
        pushes: []
    }
    /// Deletes a file, if it still has the `sha256` the app read. So a person discards a new one.
    DeleteSessionFile = "deleteSessionFile" (DeleteSessionFileArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: DELETE_FILE, changes_state: true,
        pushes: []
    }
    /// Reads a file that an answer names, also one outside the session's folder.
    ReadSessionOutput = "readSessionOutput" (ReadSessionOutputArgs => ReadSessionFileAnswer) {
        scope: None, level: Internal, servers: Both, feature: FULL_WORKSPACE, changes_state: false,
        pushes: []
    }
    /// The changed files against a turn, a commit, the session's start, the base or `HEAD`.
    GetSessionChanges = "getSessionChanges" (GetSessionChangesArgs => GetSessionChangesAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: []
    }
    /// One file's changes, as hunks.
    GetSessionDiff = "getSessionDiff" (GetSessionDiffArgs => GetSessionDiffAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: []
    }
    /// A page of the changed files with their hunks: the whole patch in few calls.
    ListSessionDiffs = "listSessionDiffs" (ListSessionDiffsArgs => ListSessionDiffsAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: FULL_WORKSPACE, changes_state: false,
        pushes: []
    }
    /// The changed files, then the list again after each change of a file or of git's state, such as a push.
    WatchSessionChanges = "watchSessionChanges" (WatchSessionChangesArgs => WatchAnswer) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: ["sessionChanges", "lagged", "subscriptionEnded"]
    }
    /// Branch, upstream, ahead and behind, uncommitted changes, commits and pull requests.
    GetSessionGit = "getSessionGit" (GetSessionGitArgs => SessionGit) {
        scope: Some("workspace.read"), level: Beta, servers: Both, feature: WORKSPACE, changes_state: false,
        pushes: []
    }
    /// Commits, fetches, pulls, pushes, creates a branch or switches branch.
    RunSessionGit = "runSessionGit" (RunSessionGitArgs => SessionGit) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE, changes_state: true,
        pushes: []
    }
    /// Commits, pushes and opens the pull request of the session's own branch, or updates the open one.
    OpenSessionPullRequest = "openSessionPullRequest" (OpenSessionPullRequestArgs => OpenSessionPullRequestAnswer) {
        scope: None, level: Internal, servers: Both, feature: FULL_WORKSPACE, changes_state: true,
        pushes: []
    }
    /// Writes a file from an upload, if it still has the `sha256` the app read: for one over `limits.fileBytes`.
    WriteSessionUpload = "writeSessionUpload" (WriteSessionUploadArgs => WriteSessionFileAnswer) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE_EXTRAS, changes_state: true,
        pushes: []
    }
    /// The pull requests that are linked to a session, and the branches its agent pushed.
    GetSessionPullRequests = "getSessionPullRequests" (SessionArgs => SessionPullRequests) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE_EXTRAS, changes_state: false,
        pushes: []
    }
    /// Links pull requests to a session, takes them off, or says that one merged.
    ChangeSessionPullRequests = "changeSessionPullRequests" (ChangeSessionPullRequestsArgs => SessionPullRequests) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE_EXTRAS, changes_state: true,
        pushes: []
    }
    /// A session's pull request on its code host now: checks, reviews, comments, and what a merge does.
    GetPullRequest = "getPullRequest" (GetPullRequestArgs => PullRequestPage) {
        scope: None, level: Internal, servers: Both, feature: PULL_REQUESTS, changes_state: false,
        pushes: []
    }
    /// Comments, answers, resolves or opens a review thread, or stops an automatic merge.
    ChangePullRequest = "changePullRequest" (ChangePullRequestArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: PULL_REQUESTS, changes_state: true,
        pushes: []
    }
    /// Merges a pull request as the person confirmed it. Only the person's own app may call it.
    MergePullRequest = "mergePullRequest" (MergePullRequestArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: PULL_REQUESTS, changes_state: true,
        pushes: []
    }
    /// The pull requests of every session as the server last read them, then each change, and what is new.
    WatchPullRequests = "watchPullRequests" (Empty => WatchAnswer) {
        scope: None, level: Internal, servers: Engine, feature: PULL_REQUEST_WATCH, changes_state: false,
        pushes: ["pullRequestsChanged", "pullRequestNews", "lagged", "subscriptionEnded"]
    }
    /// Turns the watch of one session on or off, for the person or for its agent, or marks it as seen.
    ChangePullRequestWatch = "changePullRequestWatch" (ChangePullRequestWatchArgs => WatchedPullRequests) {
        scope: None, level: Internal, servers: Engine, feature: PULL_REQUEST_WATCH, changes_state: true,
        pushes: []
    }
    /// The name and email that a commit in the session's folder has.
    GetGitIdentity = "getGitIdentity" (GetSessionGitArgs => GitIdentity) {
        scope: None, level: Internal, servers: Both, feature: GIT_SETUP, changes_state: false,
        pushes: []
    }
    /// Saves the person's name and email for git on that computer.
    SetGitIdentity = "setGitIdentity" (SetGitIdentityArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: GIT_SETUP, changes_state: true,
        pushes: []
    }
    /// A model writes the message of a commit, or the title and text of a pull request, from the changes.
    DraftSessionText = "draftSessionText" (DraftSessionTextArgs => DraftSessionTextAnswer) {
        scope: None, level: Internal, servers: Both, feature: GIT_SETUP, changes_state: false,
        pushes: []
    }
    /// The shell commands that the person keeps for a project.
    GetProjectCommands = "getProjectCommands" (GetProjectCommandsArgs => ProjectCommands) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE_EXTRAS, changes_state: false,
        pushes: []
    }
    /// Replaces the commands of a project. It starts none.
    SetProjectCommands = "setProjectCommands" (SetProjectCommandsArgs => ProjectCommands) {
        scope: None, level: Internal, servers: Both, feature: WORKSPACE_EXTRAS, changes_state: true,
        pushes: []
    }
    /// The session's terminals: the person's shells and the shared commands.
    ListTerminals = "listTerminals" (ListTerminalsArgs => ListTerminalsAnswer) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: false,
        pushes: []
    }
    /// Opens a shell in the session's folder, at a size, or runs one command there.
    OpenTerminal = "openTerminal" (OpenTerminalArgs => TerminalAnswer) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: true,
        pushes: []
    }
    /// The session's terminals, then each that opens, changes, ends or goes.
    WatchTerminals = "watchTerminals" (SessionArgs => WatchAnswer) {
        scope: None, level: Internal, servers: Both, feature: TERMINAL_LIST, changes_state: false,
        pushes: ["terminalsChanged", "lagged", "subscriptionEnded"]
    }
    /// Output after a byte cursor, then live output.
    WatchTerminal = "watchTerminal" (WatchTerminalArgs => WatchTerminalAnswer) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: false,
        pushes: ["terminalOutput", "terminalExit", "lagged", "subscriptionEnded"]
    }
    /// Sends input.
    WriteTerminal = "writeTerminal" (WriteTerminalArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: true,
        pushes: []
    }
    /// Changes the size.
    ResizeTerminal = "resizeTerminal" (ResizeTerminalArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: true,
        pushes: []
    }
    /// Hangs up a terminal, ends its processes and takes it off the list.
    CloseTerminal = "closeTerminal" (CloseTerminalArgs => Empty) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: true,
        pushes: []
    }
    /// Runs, stops, takes, returns, shares, hides, declines, renames, moves, asks again or restores a shared command.
    ChangeTerminal = "changeTerminal" (ChangeTerminalArgs => TerminalAnswer) {
        scope: None, level: Internal, servers: Both, feature: TERMINALS, changes_state: true,
        pushes: []
    }
    /// What the agent typed in a shared shell, as the engine recorded it.
    ListAgentInputs = "listAgentInputs" (ListAgentInputsArgs => ListAgentInputsAnswer) {
        scope: None, level: Internal, servers: Both, feature: COMMAND_HISTORY, changes_state: false,
        pushes: []
    }
}

/// Operations whose level is lower for now than the spec's, with the spec's level. Each has a shape that is not the
/// spec's yet, and a stable shape cannot change. None now. `protocol.json` calls the spec's level `becomes`.
pub const BECOMES: &[(&str, Level)] = &[];

/// An operation the spec names that has no types yet. Servers answer `unknown_call` to it. The slice that builds it
/// moves its row to [`TABLE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedOp {
    pub name: &'static str,
    /// The operation before it in the spec's order, from [`TABLE`] or earlier in [`PLANNED`].
    pub after: &'static str,
    pub summary: &'static str,
    pub scope: Option<&'static str>,
    pub level: Level,
    pub servers: Servers,
    pub feature: Option<&'static str>,
}

/// The operations the spec names that have no types yet. None now.
pub const PLANNED: &[PlannedOp] = &[];

/// The pushes, with their payload schemas.
pub const PUSHES: &[(&str, SchemaFn)] = &[
    ("sessionEvents", |g| g.subschema_for::<crate::session::SessionEvents>()),
    ("sessionLive", |g| g.subschema_for::<crate::session::SessionLive>()),
    ("sessionDelta", |g| g.subschema_for::<crate::session::SessionDelta>()),
    ("sessionQueue", |g| g.subschema_for::<crate::session::SessionQueue>()),
    ("sessionRequests", |g| {
        g.subschema_for::<crate::requests::SessionRequests>()
    }),
    ("lagged", |g| g.subschema_for::<crate::session::Lagged>()),
    ("subscriptionEnded", |g| {
        g.subschema_for::<crate::session::SubscriptionEnded>()
    }),
    ("sessionsChanged", |g| {
        g.subschema_for::<crate::session::SessionsChanged>()
    }),
    ("projectsChanged", |g| g.subschema_for::<ProjectsChanged>()),
    ("terminalsChanged", |g| {
        g.subschema_for::<crate::terminals::TerminalsChanged>()
    }),
    ("pullRequestsChanged", |g| {
        g.subschema_for::<crate::pull_requests::PullRequestsChanged>()
    }),
    ("pullRequestNews", |g| {
        g.subschema_for::<crate::pull_requests::PullRequestNews>()
    }),
    ("schedulesChanged", |g| g.subschema_for::<SchedulesChanged>()),
    ("accountChanged", |g| {
        g.subschema_for::<crate::session::AccountChanged>()
    }),
    ("machinesChanged", |g| g.subschema_for::<MachinesChanged>()),
    ("engineUpdateChanged", |g| g.subschema_for::<EngineUpdateChanged>()),
    ("agentsChanged", |g| g.subschema_for::<AgentsChanged>()),
    ("sharedMemoryChanged", |g| g.subschema_for::<SharedMemoryChanged>()),
    ("sessionChanges", |g| g.subschema_for::<SessionChanges>()),
    ("terminalOutput", |g| g.subschema_for::<TerminalOutput>()),
    ("terminalExit", |g| g.subschema_for::<TerminalExit>()),
    ("uiRequest", |g| g.subschema_for::<crate::session::UiRequest>()),
];

/// The table's row for an operation name.
pub fn find(name: &str) -> Option<&'static OpEntry> {
    TABLE.iter().find(|entry| entry.info.name == name)
}
