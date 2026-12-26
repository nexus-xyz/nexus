//! Small facts that a row, a prompt or a delta carries, so that no app has to read them out of a session's log.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::open_enum;
use crate::prompt_events::question_name;
use crate::turns::TurnState;

/// How a session's latest turn ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LastTurn {
    /// `done`, `failed` or `interrupted`.
    pub state: TurnState,
    /// Why a failed turn failed, in words for a person. Absent: the agent did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

open_enum! {
    /// What a streamed item is, by the `kind` of its final event.
    pub enum TextKind {
        /// An answer.
        Text = "text",
        /// The agent's thinking.
        Thinking = "thinking",
    }
}

/// One question of a prompt whose kind is `question`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PromptQuestion {
    /// What `answers` calls it. Opaque: do not show it.
    pub name: String,
    pub question: String,
    /// A short label for it, such as for a tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    /// The choices the agent offers. The person may always answer in their own words. Empty: only in their own words.
    pub options: Vec<QuestionOption>,
    /// The person may pick more than one.
    pub multiple: bool,
    /// The answer is a secret: hide it while the person types, and leave it out of `message`.
    pub secret: bool,
}

/// One choice of a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QuestionOption {
    /// The words that `answers` takes.
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The questions in the `input` of an agent's request, in order: each one that `answers` must name.
pub fn questions(input: &Value) -> Vec<PromptQuestion> {
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
    let on = |value: &Value, key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
    let list = |value: &Value, key: &str| value.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    let option = |option: &Value| {
        Some(QuestionOption {
            label: text(option, "label")?,
            description: text(option, "description"),
        })
    };
    let question = |asked: &Value| {
        let name = question_name(asked)?.to_owned();
        Some(PromptQuestion {
            question: text(asked, "question").unwrap_or_else(|| name.clone()),
            name,
            header: text(asked, "header"),
            options: list(asked, "options").iter().filter_map(option).collect(),
            multiple: on(asked, "multiSelect"),
            secret: on(asked, "isSecret"),
        })
    };
    list(input, "questions").iter().filter_map(question).collect()
}
