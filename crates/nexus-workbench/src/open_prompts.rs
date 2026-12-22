//! The prompts of a session that wait for the person, as the core protocol lists them (docs/protocol, "Turns and
//! prompts"). They are read from the log: an `Approval` opens one, and an `ApprovalResolved` closes it.
//!
//! note: the protocol's `allowAlways` is not offered. [`Workbench::approve`] keeps a rule for the session only.

use nexus_protocol::turns::{Decision, OpenPrompt, PromptKind, PromptOption};
use serde_json::Value;

use crate::event::{PermissionSuggestion, QUESTION_TOOL, WbEvent};
use crate::store::Reader;
use crate::{Result, Workbench};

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

fn prompt(
    request_id: String,
    tool: &str,
    input: &Value,
    description: Option<&str>,
    suggestions: &[PermissionSuggestion],
) -> OpenPrompt {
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
        request_id,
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

pub(crate) fn read(reader: &Reader, thread_id: &str) -> Result<Vec<OpenPrompt>> {
    let mut open: Vec<OpenPrompt> = Vec::new();
    for stored in reader.events_of_kinds(thread_id, &["approval", "approvalResolved"], 0, i64::MAX)? {
        match stored.event {
            WbEvent::Approval {
                request_id,
                tool,
                input,
                description,
                suggestions,
                ..
            } => open.push(prompt(request_id, &tool, &input, description.as_deref(), &suggestions)),
            WbEvent::ApprovalResolved { request_id, .. } => open.retain(|prompt| prompt.request_id != request_id),
            _ => {}
        }
    }
    Ok(open)
}

impl Workbench {
    /// The session's prompts that wait for an answer, oldest first. Each `request_id` is what [`Workbench::approve`]
    /// takes. The caller checks that its client may read the session.
    pub fn open_prompts(&self, thread_id: &str) -> Result<Vec<OpenPrompt>> {
        read(self.reader(), thread_id)
    }
}

#[cfg(test)]
#[path = "open_prompts_tests.rs"]
mod tests;
