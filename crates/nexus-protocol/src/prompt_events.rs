//! What an open prompt shows and which answers it takes, by the `approval` event that opened it.
//!
//! Every server and client builds its prompts here, so an app shows the same prompt whichever of them it asks.
//!
//! note: `allowAlways` is not offered. An engine keeps a rule for the session only.

use nexus_session_types::event::{PermissionSuggestion, QUESTION_TOOL, WbEvent};
use serde_json::Value;

use crate::turns::{Decision, OpenPrompt, PromptKind, PromptOption};

/// The longest summary, in characters.
const SUMMARY_CHARS: usize = 200;

/// The rule "Allow for this session" keeps, as an index into an approval's suggestions: Codex's and Nexus's
/// `acceptForSession`, else a rule the agent already scoped to the session. A rule saved past the session never stands in
/// for it, so with none the answer is not offered.
pub fn session_suggestion(suggestions: &[PermissionSuggestion]) -> Option<usize> {
    let raw = |ix: usize| &suggestions[ix].raw;
    (0..suggestions.len())
        .find(|&ix| raw(ix).as_str() == Some("acceptForSession"))
        .or_else(|| {
            (0..suggestions.len()).find(|&ix| {
                let raw = raw(ix);
                let field = |key: &str| raw.get(key).and_then(Value::as_str);
                field("destination") == Some("session")
                    && field("behavior") != Some("deny")
                    && match field("type") {
                        Some("setMode") => field("mode") == Some("acceptEdits"),
                        Some("addRules" | "addDirectories") => true,
                        _ => false,
                    }
            })
        })
}

/// One line for the person: the question, the agent's own words, the command or file, or the tool's name.
fn summary(tool: &str, input: &Value, description: Option<&str>) -> String {
    let field = |value: &Value, key: &str| one_line(value.get(key).and_then(Value::as_str).unwrap_or_default());
    let question = input
        .get("questions")
        .and_then(|questions| questions.get(0))
        .map(|question| field(question, "question"));
    let command = field(input, "command");
    let path = field(input, "file_path");
    let line = match (question, description.map(one_line)) {
        (Some(question), _) if tool == QUESTION_TOOL && !question.is_empty() => question,
        (_, Some(description)) if !description.is_empty() => description,
        _ if !command.is_empty() => format!("Run `{command}`"),
        _ if !path.is_empty() => format!("{tool} {path}"),
        _ if !tool.is_empty() => tool.to_owned(),
        _ => "The agent waits for an answer.".to_owned(),
    };
    match line.char_indices().nth(SUMMARY_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl OpenPrompt {
    /// The prompt that an `approval` event opens. `None` for any other event.
    pub fn from_event(event: &WbEvent) -> Option<Self> {
        let WbEvent::Approval {
            request_id,
            tool,
            input,
            description,
            suggestions,
            ..
        } = event
        else {
            return None;
        };
        Some(Self::of_approval(
            request_id,
            tool,
            input,
            description.as_deref(),
            suggestions,
        ))
    }

    /// The prompt of an approval's parts. It always has a summary, and a plain yes or no: a server that lost the event
    /// can still show the prompt, with an empty `tool` and `input`.
    pub fn of_approval(
        request_id: &str,
        tool: &str,
        input: &Value,
        description: Option<&str>,
        suggestions: &[PermissionSuggestion],
    ) -> Self {
        let option = |decision, label: &str| PromptOption {
            decision,
            label: label.to_owned(),
            rule: None,
        };
        let question = tool == QUESTION_TOOL;
        let mut options = vec![option(Decision::Allow, if question { "Answer" } else { "Allow" })];
        if session_suggestion(suggestions).is_some() {
            options.push(option(Decision::AllowSession, "Allow for this session"));
        }
        options.push(option(Decision::Deny, "Deny"));
        OpenPrompt {
            request_id: request_id.to_owned(),
            kind: if question {
                PromptKind::Question
            } else {
                PromptKind::Approval
            },
            summary: summary(tool, input, description),
            options,
            feature: None,
        }
    }
}

#[cfg(test)]
#[path = "prompt_events_tests.rs"]
mod tests;
