//! Turns and prompts. A turn is the agent's work on one message. A prompt is a question that waits on a person.

use nexus_session_types::event::{QUESTION_TOOL, WbEvent};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenPrompt {
    pub request_id: String,
    pub kind: PromptKind,
    /// One line for a person, such as "Run `npm test`".
    pub summary: String,
    /// The decisions the agent accepts.
    pub options: Vec<PromptOption>,
    /// For a `ui` prompt: the app feature it waits for. Only an app that offers it can answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature: Option<Feature>,
}

impl OpenPrompt {
    /// The prompt that an `approval` event opens. `None` for any other event.
    ///
    /// The event names no options, so the prompt gets the three decisions every agent takes. `getSession` and
    /// `sessionLive` carry the server's own list.
    pub fn from_event(event: &WbEvent) -> Option<Self> {
        let WbEvent::Approval {
            request_id,
            tool,
            description,
            ..
        } = event
        else {
            return None;
        };
        let option = |decision, label: &str| PromptOption {
            decision,
            label: label.to_owned(),
            rule: None,
        };
        Some(OpenPrompt {
            request_id: request_id.clone(),
            kind: if tool == QUESTION_TOOL {
                PromptKind::Question
            } else {
                PromptKind::Approval
            },
            summary: description.clone().unwrap_or_else(|| tool.clone()),
            options: vec![
                option(Decision::Allow, "Allow"),
                option(Decision::AllowSession, "Allow for this session"),
                option(Decision::Deny, "Deny"),
            ],
            feature: None,
        })
    }
}

open_enum! {
    /// What a prompt asks for.
    pub enum PromptKind {
        Approval = "approval",
        Question = "question",
        /// A tool that waits for an app with a `feature`.
        Ui = "ui",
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
