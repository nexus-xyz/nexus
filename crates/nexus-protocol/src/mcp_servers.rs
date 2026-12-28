//! The person's own MCP servers on their computer, under the `mcpServers` feature. An agent gets them when it starts, so
//! a session that runs keeps the ones it has. Every Nexus app on that computer shares the list, and another app can
//! change it at any time.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::open_enum;
use crate::wire::Token;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct McpServers {
    pub servers: Vec<McpServer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    /// Its id too: no other server has it, in any case.
    pub name: String,
    /// The person's switch. An agent starts without the servers that are off.
    pub on: bool,
    pub runs: McpRun,
    pub secrets: Vec<McpSecret>,
    /// Agents do not get this server, whatever `on` says. Absent: nothing is wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<McpProblem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum McpRun {
    /// A program that the agent starts on this computer.
    Command {
        command: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
    },
    /// A server on the web, over streamable HTTP.
    Url { url: String },
}

/// An environment variable of a command, or a header of a URL. No answer has its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct McpSecret {
    pub name: String,
    /// A value is saved. Without one the server starts, and this variable or header is missing.
    pub saved: bool,
}

open_enum! {
    pub enum McpProblem {
        /// Nexus keeps this name for its own tools, or it has characters that a name cannot have.
        Name = "name",
        /// It says that it comes from a plugin. The person can only remove it.
        Plugin = "plugin",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeMcpServerArgs {
    pub change: McpServerChange,
    pub idempotency_key: String,
}

/// A change of one server, by its name. The other servers stay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum McpServerChange {
    /// The new server is on.
    Add {
        server: McpServerInput,
    },
    /// It stays on or off. With another name it starts with no saved values: send them again.
    Replace {
        name: String,
        server: McpServerInput,
    },
    Turn {
        name: String,
        on: bool,
    },
    /// Its saved values go too.
    Remove {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInput {
    /// From 1 to 64 letters, digits, `-` and `_`.
    pub name: String,
    pub runs: McpRun,
    /// All of them: a secret that is not here goes, with its value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secrets: Vec<McpSecretInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct McpSecretInput {
    pub name: String,
    /// It goes to the computer's credential store. Absent or empty: the saved one stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Token>,
}
