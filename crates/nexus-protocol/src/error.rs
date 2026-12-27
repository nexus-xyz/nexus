//! Errors: the object Gateway's REST API returns under `error`, with a stable string `code`.
//! Branch on `code`, never on `message`. Handle an unknown code by its `type`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::open_enum;

/// One error, as both servers and the REST API send it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorObject {
    /// The class of the error. Handle an unknown `code` by it.
    #[serde(rename = "type")]
    pub kind: ErrorType,
    /// Stable. The codes this protocol uses are in [`CODES`].
    pub code: String,
    /// For people. It can change at any time.
    pub message: String,
    /// The argument at fault, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
    /// Details, when the error has any, such as `retryAfterMs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nexus: Option<Map<String, Value>>,
}

impl ErrorObject {
    /// An error with a code from [`CODES`]: its type comes from the table. An unlisted code gets `server_error`.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        let kind = CODES
            .iter()
            .find(|known| known.code == code)
            .map_or(ErrorType::ServerError, |known| ErrorType::from(known.kind));
        ErrorObject {
            kind,
            code: code.to_owned(),
            message: message.into(),
            param: None,
            nexus: None,
        }
    }

    /// The same error, naming the argument at fault.
    pub fn with_param(mut self, param: impl Into<String>) -> Self {
        self.param = Some(param.into());
        self
    }

    /// The same error with one detail under `nexus`.
    pub fn with_detail(mut self, key: &str, value: Value) -> Self {
        self.nexus.get_or_insert_with(Map::new).insert(key.to_owned(), value);
        self
    }
}

open_enum! {
    /// The class of an error.
    pub enum ErrorType {
        InvalidRequest = "invalid_request_error",
        Authentication = "authentication_error",
        Permission = "permission_error",
        NotFound = "not_found",
        RateLimit = "rate_limit_error",
        Billing = "billing_error",
        ServerError = "server_error",
    }
}

/// One error code: its class and what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeInfo {
    pub code: &'static str,
    /// An [`ErrorType`] wire value.
    pub kind: &'static str,
    pub meaning: &'static str,
}

const fn code(code: &'static str, kind: &'static str, meaning: &'static str) -> CodeInfo {
    CodeInfo { code, kind, meaning }
}

/// The codes this protocol adds, then the REST API's codes that apps meet often.
/// Gateway's REST API holds the full list; both servers draw from it.
pub const CODES: &[CodeInfo] = &[
    code(
        "protocol_unsupported",
        "invalid_request_error",
        "The server does not speak this version. Its hello follows under `nexus.hello`.",
    ),
    code(
        "seq_ahead",
        "invalid_request_error",
        "`after` is past the session's last event.",
    ),
    code(
        "subscription_limit",
        "rate_limit_error",
        "The connection has too many subscriptions.",
    ),
    code(
        "prompt_not_open",
        "invalid_request_error",
        "The prompt already has an answer, or it closed.",
    ),
    code("turn_not_found", "not_found", "No such turn in the session."),
    code(
        "ui_unavailable",
        "server_error",
        "No app can take the request, and the engine has no fallback.",
    ),
    code(
        "feature_required",
        "permission_error",
        "Only the owner's Nexus app that offers the prompt's feature may answer it.",
    ),
    code(
        "start_refused",
        "invalid_request_error",
        "The caller may not use this value for a new session. `param` names the field.",
    ),
    code(
        "clone_failed",
        "invalid_request_error",
        "The repository could not be cloned. The message has git's reason.",
    ),
    code(
        "sign_in_running",
        "invalid_request_error",
        "A sign-in of this agent runs already. Cancel it first.",
    ),
    code(
        "sign_in_not_open",
        "invalid_request_error",
        "The agent's sign-in is over.",
    ),
    code(
        "install_running",
        "invalid_request_error",
        "An agent is being installed or updated already. One goes at a time.",
    ),
    code(
        "install_not_running",
        "invalid_request_error",
        "The install or update is over.",
    ),
    code(
        "install_failed",
        "server_error",
        "The agent's installer failed. The message has its reason.",
    ),
    code(
        "agent_in_use",
        "invalid_request_error",
        "A session runs a turn on the agent, so it is not replaced now.",
    ),
    code(
        "password_needed",
        "permission_error",
        "The installer needs an administrator's password. The person runs its command themself.",
    ),
    code(
        "no_reset_left",
        "invalid_request_error",
        "The account has no reset to use.",
    ),
    code("name_taken", "invalid_request_error", "Another session has this name."),
    code(
        "engine_signed_out",
        "authentication_error",
        "The local engine has no sign-in.",
    ),
    code(
        "store_unreadable",
        "server_error",
        "The engine's store of saved sign-ins and keys does not open. Nothing changed. `startFreshStore` starts a new one.",
    ),
    code(
        "other_gateway",
        "invalid_request_error",
        "The local engine was started for another Gateway. Nothing changed.",
    ),
    code(
        "access_revoked",
        "permission_error",
        "The person lost access to the session, or remote control went off. It ends a subscription.",
    ),
    code(
        "session_deleted",
        "not_found",
        "The session was deleted. It ends a subscription.",
    ),
    code(
        "path_outside_session",
        "invalid_request_error",
        "The path leaves the session's folder.",
    ),
    code("path_protected", "invalid_request_error", "The path is inside `.git`."),
    code(
        "path_private",
        "permission_error",
        "The file is git-ignored, or the folder has no git repository. Only the owner reads such files.",
    ),
    code("file_not_found", "not_found", "No such file or folder in the session."),
    code(
        "file_changed",
        "invalid_request_error",
        "The file changed after the app read it.",
    ),
    code(
        "file_too_large",
        "invalid_request_error",
        "The write is over the limit.",
    ),
    code(
        "diff_too_large",
        "invalid_request_error",
        "The diff is over the limit. The answer still carries its line counts, as `nexus.added` and `nexus.removed`.",
    ),
    code(
        "git_failed",
        "invalid_request_error",
        "Git refused the action. `nexus.output` holds its message.",
    ),
    code(
        "pull_request_not_found",
        "not_found",
        "No such pull request is linked to the session.",
    ),
    code(
        "pull_request_changed",
        "invalid_request_error",
        "The pull request changed after the app read it. Show it again before a merge.",
    ),
    code(
        "merge_blocked",
        "invalid_request_error",
        "The pull request cannot merge now. The message says why.",
    ),
    code(
        "code_host_failed",
        "invalid_request_error",
        "The code host did not do this. `nexus.reason` is `notInstalled`, `signedOut`, `timeout`, `unsupported`, `refused` or `failed`.",
    ),
    code(
        "draft_failed",
        "server_error",
        "The model wrote no text. The message says why, for the person.",
    ),
    code(
        "other_app_running",
        "invalid_request_error",
        "The other app, or its background service, still runs. Nothing changed. Close it, then call again.",
    ),
    code(
        "watch_elsewhere",
        "invalid_request_error",
        "Another app on that computer runs the watch of the pull requests. Change it there.",
    ),
    code("terminal_not_found", "not_found", "No such terminal in the session."),
    code(
        "terminal_limit",
        "rate_limit_error",
        "The session has too many open terminals. Close one first.",
    ),
    code(
        "terminal_wrong_state",
        "invalid_request_error",
        "The terminal's state does not allow this, such as keys after it ended.",
    ),
    code(
        "owner_only",
        "permission_error",
        "Only the session's owner may do this.",
    ),
    code(
        "invalid_token",
        "authentication_error",
        "The hello's token is not valid. The server closes with code 1008.",
    ),
    code(
        "unknown_call",
        "invalid_request_error",
        "This server has no such operation.",
    ),
    code(
        "invalid_request",
        "invalid_request_error",
        "The arguments do not match the schema. `param` names the field.",
    ),
    code("session_not_found", "not_found", "This server holds no such session."),
    code(
        "session_local",
        "invalid_request_error",
        "The session lives on a person's computer, and Gateway does not serve it: remote control does not include it.",
    ),
    code(
        "session_ended",
        "invalid_request_error",
        "The session stopped or failed. It takes no more commands.",
    ),
    code(
        "session_started",
        "invalid_request_error",
        "The session's agent has its first message, so there is no start left to end. Nothing changed.",
    ),
    code(
        "host_offline",
        "server_error",
        "Gateway cannot reach the session's machine now.",
    ),
    code(
        "computer_offline",
        "invalid_request_error",
        "The session's computer is offline, and this call does not wait for it.",
    ),
    code(
        "idempotency_key_required",
        "invalid_request_error",
        "This operation needs `idempotencyKey`.",
    ),
    code(
        "idempotency_key_reused",
        "invalid_request_error",
        "The key came before with other arguments.",
    ),
    code(
        "confirmation_required",
        "permission_error",
        "The action needs the person to confirm.",
    ),
    code(
        "shared_memory_off",
        "invalid_request_error",
        "Shared memory is off on this computer. Turn it on first.",
    ),
    code("note_not_found", "not_found", "No such note in shared memory."),
    code(
        "note_changed",
        "invalid_request_error",
        "The note changed after the person saw it. What is there now follows under `nexus`.",
    ),
    code(
        "action_not_found",
        "not_found",
        "This server offers no such app action.",
    ),
    code(
        "custom_agent_not_found",
        "not_found",
        "The person has no such approved agent of their own.",
    ),
    code(
        "custom_agent_exists",
        "invalid_request_error",
        "An approved agent has this name or this command already.",
    ),
    code(
        "custom_agents_unavailable",
        "invalid_request_error",
        "The engine cannot run the person's own agents now. The message says why.",
    ),
    code(
        "review_changed",
        "invalid_request_error",
        "This is not the last review of the proposal, or the proposal changed after it. Review it again.",
    ),
    code(
        "policy_locked",
        "permission_error",
        "A managed policy holds this setting. The person cannot change it either.",
    ),
    code(
        "client_scope",
        "permission_error",
        "The token's scopes do not allow this operation.",
    ),
    code(
        "rate_limited",
        "rate_limit_error",
        "Too many calls. `nexus.retryAfterMs` says when to retry.",
    ),
];
