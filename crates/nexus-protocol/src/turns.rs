//! Turns and prompts. A turn is the agent's work on one message. A prompt is a question that waits on a person.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::facts::PromptQuestion;
use crate::hello::Feature;
use crate::open_enum;
use crate::wire::Time;

/// A turn's state and, once it ends, its result (`getTurn`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    /// The id of the queued message the turn answers (`sendSessionMessage`'s `turn`).
    pub id: String,
    pub state: TurnState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Time>,
    /// A finished turn's result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<TurnResult>,
}

open_enum! {
    /// Where a turn is. `done`, `failed` and `interrupted` are final.
    pub enum TurnState {
        Queued = "queued",
        Running = "running",
        Done = "done",
        Failed = "failed",
        Interrupted = "interrupted",
    }
}

/// What a finished turn gave: the agent's last answer in it, its usage and its cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TurnResult {
    /// One page of the answer. Long text comes in pages: see `nextOffset`.
    pub text: Option<String>,
    /// The whole answer's length, in UTF-16 units. A page never cuts a character in two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_length: Option<u32>,
    /// Call `getTurn` again with this `offset` for the next page. `null` on the last page.
    #[serde(default)]
    pub next_offset: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// The tokens a turn used.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub input_tokens: u64,
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub output_tokens: u64,
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub cache_read_tokens: u64,
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub cache_write_tokens: u64,
}

/// A prompt that waits on a person. It opened with an `approval` event that carries the same `requestId`.
/// A `ui` prompt waits for an app that offers its `feature`. That app answers with `answerUiRequest`, or says no here
/// with `deny`, the one option.
/// A `signIn` prompt opened with a `notice` event whose `noticeKind` is `signInWait`. It takes no answer and has no
/// options: it closes when the `agent` is signed in, or when the person stops the session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenPrompt {
    pub request_id: String,
    pub kind: PromptKind,
    /// One line for a person, such as "Run `npm test`".
    pub summary: String,
    /// The decisions the agent accepts.
    pub options: Vec<PromptOption>,
    /// A `ui` prompt names the app feature that handles it.
    /// An approval can require a full review before the person allows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<Feature>,
    /// What a `question` prompt asks, in order. Any other prompt has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<PromptQuestion>,
    /// The agent that a `signIn` prompt waits for, such as `codex`. Any other prompt has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

open_enum! {
    /// What a prompt asks for.
    pub enum PromptKind {
        Approval = "approval",
        Question = "question",
        /// A tool that waits for an app with a `feature`.
        Ui = "ui",
        /// The session's start waits until the person signs its `agent` in.
        SignIn = "signIn",
    }
}

/// One decision a prompt accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptOption {
    pub decision: Decision,
    /// For people.
    pub label: String,
    /// The rule that `allowAlways` adds, when it adds one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

open_enum! {
    /// A person's answer to a prompt.
    pub enum Decision {
        Allow = "allow",
        /// Allow for the rest of the session.
        AllowSession = "allowSession",
        /// Allow, and add the option's `rule` for later sessions.
        AllowAlways = "allowAlways",
        Deny = "deny",
    }
}
