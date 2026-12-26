//! The coding agents that a server can run, such as Claude Code and Codex, under the `agents` feature: what is
//! installed, which accounts are signed in, and what is left of each plan. The `agentAccounts` feature signs an
//! account in and out, and says which one new sessions use.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::agent_installs::{AgentInstallRun, AgentUpdate};
use crate::open_enum;
use crate::wire::{Time, Token};

/// `agentsChanged`: every agent, each time. Replace what you have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentsChanged {
    pub agents: Vec<AgentStatus>,
}

/// An agent as the server has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatus {
    /// As in a session's `agent`.
    pub agent: String,
    /// Its name, for people, such as `Claude Code`.
    pub name: String,
    /// The plan that its accounts are on, for people, such as `Claude`. Absent: it runs on no plan of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    pub install: AgentInstall,
    /// The server reads the agent and its accounts now. Until it is done, the rest is what it read before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checking: bool,
    /// When the server last read it. Absent: it did not yet, so `install` and `accounts` say nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<Time>,
    /// The agent's own account comes first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<AgentAccount>,
    /// Sessions move to another account near a limit. Absent: this agent's sessions never do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switches_accounts: Option<bool>,
    /// What this server can do for the agent now. Without the `agentAccounts` and
    /// `agentInstalls` features it has `moveSession` at most.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub can: Vec<AgentAbility>,
    /// The sign-in that runs, or the last one that ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<AgentSignIn>,
    /// The shell command that signs it in, on the server's computer. Absent when `can` has `signIn`, and when the agent
    /// is not installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in_command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AgentInstall {
    pub state: InstallState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The shell command that installs it, as its maker gives it. Absent when it is installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Why it does not answer, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// A newer version. The maker's own list of versions has it. Only with the `agentInstalls` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<AgentUpdate>,
    /// The install or update that runs, or the last one. Only with the `agentInstalls` feature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<AgentInstallRun>,
}

open_enum! {
    pub enum InstallState {
        Installed = "installed",
        Missing = "missing",
        /// The server did not look yet.
        Unknown = "unknown",
    }
}

/// An account that an agent can run on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccount {
    /// As in the `account` of `configureSession`. Empty: the agent's own sign-in.
    pub id: String,
    pub state: AccountState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The plan that it is on, for people, such as `Claude Max`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// New sessions start on it while it has room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starts: bool,
    /// No session moves to it near a limit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<PlanLimit>,
    /// When the agent's maker reported `limits`. Absent: the server does not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits_at: Option<Time>,
    /// Resets that the person can use to clear the limits now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets: Option<PlanResets>,
    /// Why the server could not read the account or its limits, for people.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// When the sign-in ends, and the person must sign in again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<Time>,
}

open_enum! {
    pub enum AccountState {
        /// Signed in to a plan.
        SignedIn = "signedIn",
        /// Signed in with an API key: the calls bill the key and no plan.
        ApiKey = "apiKey",
        SignedOut = "signedOut",
        /// The agent did not say.
        Unknown = "unknown",
    }
}

/// One limit of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanLimit {
    /// For people, such as `Weekly`.
    pub label: String,
    /// The models that it covers. Empty: the whole plan.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    /// From 0 to 100.
    pub used_percent: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<Time>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanResets {
    pub available: u32,
    /// When the first one expires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Time>,
}

open_enum! {
    /// Something that a call does for an agent: `signInAgent` or `changeAgent`, unless it says another. Offer no control
    /// for what is not in the list.
    pub enum AgentAbility {
        /// `signInAgent` with an `account`.
        SignIn = "signIn",
        /// `signInAgent` with `new`.
        AddAccount = "addAccount",
        /// A sign-in in `deviceCode` mode.
        DeviceCode = "deviceCode",
        SignOut = "signOut",
        StartOn = "startOn",
        SwitchAccounts = "switchAccounts",
        UseReset = "useReset",
        /// `configureSession` with an `account`, on a session that has started. Else the agent keeps one account for
        /// the whole session.
        MoveSession = "moveSession",
        /// `installAgent`, for an agent that is missing.
        Install = "install",
        /// `installAgent`, for an agent that has an `update`.
        Update = "update",
    }
}

/// One sign-in of an agent. An agent has one at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSignIn {
    pub id: String,
    /// The account that it signs in. Absent: a new one, until it is signed in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    pub mode: SignInMode,
    pub state: SignInState,
    /// The page to sign in on. It is always one of the agent's maker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The agent opened the page itself, in the browser of the server's computer. Else the app opens `link`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opened: bool,
    /// The code that the person types on the page, in `deviceCode` mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// When `code` ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_ends_at: Option<Time>,
    /// The page can show a code that the person gives back, with `continueAgentSignIn`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub takes_code: bool,
    /// What the agent said last, for people. After `failed`: why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

open_enum! {
    pub enum SignInMode {
        /// The person signs in on `link`, and the page tells the agent.
        Browser = "browser",
        /// The person types `code` on `link`, in any browser.
        DeviceCode = "deviceCode",
    }
}

open_enum! {
    /// Where a sign-in is. `starting`, `waiting` and `reading` are not final.
    pub enum SignInState {
        Starting = "starting",
        /// It waits for the person.
        Waiting = "waiting",
        /// The person is done, and the server reads the account.
        Reading = "reading",
        Done = "done",
        /// The account is signed in, but it has no plan to pay with.
        NoPlan = "noPlan",
        /// The new account is one that the agent has already. `account` names that one.
        Duplicate = "duplicate",
        Cancelled = "cancelled",
        TimedOut = "timedOut",
        Failed = "failed",
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WatchAgentsArgs {
    /// The machine whose agents these are, as in a session's `where.machine`. Gateway needs it. An engine has only the
    /// agents of its own computer, and takes none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CheckAgentsArgs {
    /// As in [`WatchAgentsArgs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// Only this agent. Absent: all of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignInAgentArgs {
    /// As in [`WatchAgentsArgs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    pub agent: String,
    /// The account to sign in, or to sign in again. Empty or absent: the agent's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// Adds an account. It takes no `account`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
    /// Absent: the server picks what works on its computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<SignInMode>,
    pub idempotency_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignInAgentAnswer {
    /// The `id` of the agent's `signIn`.
    pub sign_in: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContinueAgentSignInArgs {
    /// As in [`WatchAgentsArgs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    pub sign_in: String,
    pub step: SignInStep,
    pub idempotency_key: String,
}

/// What the person does in a sign-in that is not final.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SignInStep {
    /// Gives the code that the page showed. The server passes it to the agent and keeps none.
    Code {
        code: Token,
    },
    /// Starts again in `deviceCode` mode.
    DeviceCode,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeAgentArgs {
    /// As in [`WatchAgentsArgs`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    pub agent: String,
    pub change: AgentChange,
    pub idempotency_key: String,
}

/// What the person changes of an agent. An empty `account` is the agent's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AgentChange {
    /// New sessions start on this account.
    StartOn { account: String },
    /// Sessions move to another account near a limit, or never do.
    SwitchAccounts { on: bool },
    /// No session moves to this account near a limit, or sessions can again.
    SkipAccount { account: String, skip: bool },
    /// Signs the account out. One that the person added goes away.
    SignOut { account: String },
    /// Uses one of the account's `resets`: it clears the limits now, and nothing brings it back.
    UseReset { account: String },
}
