//! The first frame each way. The app sends [`ClientHello`] within 10 seconds; the server answers [`ServerHello`], or
//! an error with code `protocol_unsupported` that carries its own hello under `nexus.hello`, then closes.
//! On a connection that a computer's engine opened to Gateway, Gateway is the app: it sends the first hello.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::{Time, Token};

/// The version of the message format this crate describes. Version 1 is the engine's older format.
pub const PROTOCOL_VERSION: u32 = 2;

/// The app's hello.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClientHello {
    /// The message format the app speaks: 2.
    pub protocol: u32,
    /// A Gateway token, or the engine's token from its token file. Never in the URL. Gateway sends none to an engine that
    /// connected to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<Token>,
    /// Who the app is, for the server's logs and for consent on an engine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<ClientInfo>,
    /// The optional parts the app takes, including the screen work it can do for the engine.
    #[serde(default)]
    pub features: Vec<Feature>,
}

/// An app's name and version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientInfo {
    pub name: String,
    pub version: String,
}

/// The server's hello.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerHello {
    /// The message format the server speaks on this connection.
    pub protocol: u32,
    pub server: ServerInfo,
    /// The optional parts the server offers. An app uses a feature only when the server lists it.
    #[serde(default)]
    pub features: Vec<Feature>,
    pub limits: Limits,
    /// Who the connection acts for. Absent on an engine that signs nobody in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    /// The server's clock, for relative times.
    pub now: Time,
}

/// Which server answered, and the name of this connection in its logs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServerInfo {
    pub kind: ServerKind,
    pub version: String,
    /// Names this connection in the server's logs. Show it in an app's diagnostics.
    pub connection: String,
    /// An engine names its machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

open_enum! {
    /// Which kind of server speaks.
    pub enum ServerKind {
        Gateway = "gateway",
        Engine = "engine",
    }
}

open_enum! {
    /// An optional part of the protocol. Servers offer `sessions`, `account` and `actions`.
    /// Apps offer the screen work they can do for the engine: `browser`, `video`, `secret`, `window`, `consent` and
    /// `signIn`.
    pub enum Feature {
        Sessions = "sessions",
        Account = "account",
        Actions = "actions",
        Browser = "browser",
        Video = "video",
        Secret = "secret",
        Window = "window",
        Consent = "consent",
        Workspace = "workspace",
        Terminals = "terminals",
        ChatSettings = "chatSettings",
        FullWorkspace = "fullWorkspace",
        SharedCommands = "sharedCommands",
        CommandHistory = "commandHistory",
        SessionLifecycle = "sessionLifecycle",
        RelatedSessions = "relatedSessions",
        SessionCards = "sessionCards",
        WorkspaceExtras = "workspaceExtras",
        SessionRequests = "sessionRequests",
        AgentWork = "agentWork",
        SessionDetails = "sessionDetails",
        ProjectSettings = "projectSettings",
        ProjectFiles = "projectFiles",
        CloudProjects = "cloudProjects",
        CloudClones = "cloudClones",
        Folders = "folders",
        Schedules = "schedules",
        NestedSessions = "nestedSessions",
        Projects = "projects",
        NoProject = "noProject",
        PullRequests = "pullRequests",
        PullRequestWatch = "pullRequestWatch",
        DeleteFile = "deleteFile",
        Machines = "machines",
        GitSetup = "gitSetup",
        TerminalList = "terminalList",
        CommitFiles = "commitFiles",
        EngineSettings = "engineSettings",
        McpServers = "mcpServers",
        MergeBack = "mergeBack",
        CancelStart = "cancelStart",
        Agents = "agents",
        AgentAccounts = "agentAccounts",
        CustomAgents = "customAgents",
        AgentInstalls = "agentInstalls",
        PlanAccount = "planAccount",
        PlanAttachments = "planAttachments",
        OwnKey = "ownKey",
        NexusGoesOn = "nexusGoesOn",
        RewindFiles = "rewindFiles",
        MessageDelivery = "messageDelivery",
        SharedMemory = "sharedMemory",
        StartNotes = "startNotes",
        KeepSignIn = "keepSignIn",
        FreshStore = "freshStore",
        FixedGateway = "fixedGateway",
        OwnWorktrees = "ownWorktrees",
        QueueHeldBy = "queueHeldBy",
        SignOutStopsAgents = "signOutStopsAgents",
        EngineUpdate = "engineUpdate",
        SessionsByPerson = "sessionsByPerson",
        SchedulesByPerson = "schedulesByPerson",
        SessionDirectory = "sessionDirectory",
        /// The app opens a page that a command on the engine's machine asks for, such as a sign-in, in a tab of the
        /// session that only the person uses, and catches the page's return to a loopback address of the machine. The
        /// request is an open prompt of the session, also when its agent is not running.
        SignIn = "signIn",
        Incognito = "incognito",
    }
}

impl Feature {
    /// Whether a request for this feature waits for a person, so it is also an open prompt of its session. The app does
    /// the work of the others by itself.
    pub fn opens_prompt(&self) -> bool {
        !matches!(self, Feature::Browser | Feature::Video | Feature::Window)
    }
}

/// The limits and timings the server applies to this connection. Each server picks its own values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// A larger frame closes the connection with code 1009.
    pub frame_bytes: u32,
    /// The server sends a WebSocket ping this often.
    pub ping_interval_ms: u32,
    /// The server closes a connection that reads nothing, or answers no ping, for this long.
    pub quiet_timeout_ms: u32,
    /// The first reconnect waits a random time up to this. Each later wait may be twice as long.
    pub reconnect_base_ms: u32,
    /// No reconnect waits longer than this. A connection that stays up this long starts the waits over.
    pub reconnect_max_ms: u32,
    /// More calls in a minute get `rate_limited`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calls_per_minute: Option<u32>,
    /// More subscriptions on the connection get `subscription_limit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscriptions: Option<u32>,
    /// The longest `waitMs` that `getTurn` honours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_wait_ms: Option<u32>,
    /// The most UTF-16 units of `result.text` in one `getTurn` answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_text_units: Option<u32>,
    /// The most tools in one `listSessionTools` page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<u32>,
    /// The most bytes of a file in one `readSessionFile` or `writeSessionFile`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_bytes: Option<u32>,
    /// A larger diff gets `diff_too_large`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_bytes: Option<u32>,
    /// The most entries in one `listSessionFiles` page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_entries: Option<u32>,
    /// The most matches in one `searchSessionFiles` page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_matches: Option<u32>,
    /// The most files in one page of a session's changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_files: Option<u32>,
    /// More open terminals in a session get `terminal_limit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminals: Option<u32>,
    /// The most bytes in one `terminalOutput`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_output_bytes: Option<u32>,
    /// The most bytes in one `writeTerminal`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_write_bytes: Option<u32>,
    /// The bytes of output the server keeps for each terminal. A watch cannot start before them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_kept_bytes: Option<u32>,
}

impl Default for Limits {
    /// Example values, as in the spec's hello. A server states its own.
    fn default() -> Self {
        Limits {
            frame_bytes: 1 << 20,
            ping_interval_ms: 20_000,
            quiet_timeout_ms: 45_000,
            reconnect_base_ms: 1_000,
            reconnect_max_ms: 30_000,
            calls_per_minute: Some(300),
            subscriptions: Some(200),
            turn_wait_ms: Some(60_000),
            turn_text_units: Some(100_000),
            tools: Some(200),
            file_bytes: Some(512 * 1024),
            diff_bytes: Some(512 * 1024),
            folder_entries: Some(1_000),
            search_matches: Some(200),
            changed_files: Some(1_000),
            terminals: Some(16),
            terminal_output_bytes: Some(64 * 1024),
            terminal_write_bytes: Some(64 * 1024),
            terminal_kept_bytes: Some(1 << 20),
        }
    }
}

/// Who the connection acts for, and when its token ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Auth {
    pub person: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    /// Call `refreshAuth` before then. At expiry, Gateway closes with code 4001.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Time>,
}
