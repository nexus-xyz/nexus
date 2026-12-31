//! What an open prompt shows and which answers it takes, by the `approval` event that opened it.
//!
//! Every server and client builds its prompts here, so an app shows the same prompt whichever of them it asks.
//!
//! `allowAlways` is the server's to add ([`OpenPrompt::offer_always`]): the agent itself saves that rule, so it is there
//! only where the server hands the agent its rule unchanged.

use std::collections::BTreeMap;

use nexus_session_types::event::{NoticeKind, PermissionSuggestion, QUESTION_TOOL, SessionAgent, WbEvent};
use serde_json::Value;

use crate::facts;
use crate::turns::{Decision, OpenPrompt, PromptKind, PromptOption};

/// What a prompt says while a start waits until the person signs `agent` in. It comes from the agent alone: a client never
/// shows the words of the event as Nexus's own.
pub fn sign_in_summary(agent: SessionAgent) -> String {
    let service = match agent {
        SessionAgent::Codex => "ChatGPT",
        agent => agent.coding().map_or("Nexus", |coding| coding.entry().identity.name),
    };
    format!("Sign in to {service} to start this session.")
}

/// What an answer calls one of a prompt's questions: its `id`, or its text when it has none.
pub fn question_name(question: &Value) -> Option<&str> {
    let field = |name: &str| question.get(name).and_then(Value::as_str);
    field("id").or_else(|| field("question"))
}

/// Why `answers` do not answer the questions in a prompt's `input`: one is left out, or a name is not one of theirs.
/// An agent may drop every answer when one is missing, so the server says it and leaves the prompt open.
pub fn unfit_answers(input: &Value, answers: &BTreeMap<String, Vec<String>>) -> Option<String> {
    let questions = input.get("questions").and_then(Value::as_array);
    let names: Vec<&str> = questions.into_iter().flatten().filter_map(question_name).collect();
    let answered = |name: &str| {
        let mut entries = answers.get(name).into_iter().flatten();
        entries.any(|entry| !entry.trim().is_empty())
    };
    if let Some(name) = answers.keys().find(|name| !names.contains(&name.as_str())) {
        return Some(format!("The prompt has no question \"{name}\"."));
    }
    if names.is_empty() {
        return Some("The prompt asks no question.".into());
    }
    let left = names.into_iter().find(|name| !answered(name))?;
    Some(format!("The question \"{left}\" has no answer."))
}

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

/// The rule "Always allow" adds, as an index into an approval's suggestions: one the agent saves in its settings, for
/// the narrowest place it names. With none, the answer is not offered.
pub fn always_suggestion(suggestions: &[PermissionSuggestion]) -> Option<usize> {
    SAVED.iter().find_map(|(destination, _)| {
        suggestions.iter().position(|suggestion| {
            let field = |key: &str| suggestion.raw.get(key).and_then(Value::as_str);
            field("type") == Some("addRules")
                && field("behavior") == Some("allow")
                && field("destination") == Some(destination)
                && rules(&suggestion.raw).is_some()
        })
    })
}

/// Where an agent saves a rule, and what the answer says of it. The narrowest place is first.
const SAVED: [(&str, &str); 3] = [
    ("localSettings", "Always allow in this project"),
    ("projectSettings", "Always allow in this project, for everyone"),
    ("userSettings", "Always allow in every project"),
];

/// The rules of a suggestion as its agent writes them, such as `Bash(npm test:*)`. None: it has none to show.
fn rules(raw: &Value) -> Option<String> {
    let one = |rule: &Value| {
        let tool = rule.get("toolName")?.as_str()?;
        match rule.get("ruleContent").and_then(Value::as_str) {
            Some(content) if !content.is_empty() => Some(format!("{tool}({content})")),
            _ => Some(tool.to_owned()),
        }
    };
    let rules: Vec<String> = raw.get("rules")?.as_array()?.iter().map(one).collect::<Option<_>>()?;
    (!rules.is_empty()).then(|| rules.join(", "))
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
    /// The prompt that an `approval` event opens, or a notice of a start that waits for a sign-in. `None` for any other
    /// event.
    pub fn from_event(event: &WbEvent) -> Option<Self> {
        if let WbEvent::Notice {
            kind: Some(NoticeKind::SignInWait { request_id, agent }),
            ..
        } = event
        {
            return Some(Self::of_sign_in(request_id, *agent));
        }
        let WbEvent::Approval {
            request_id,
            tool,
            input,
            description,
            suggestions,
            feature,
            ..
        } = event
        else {
            return None;
        };
        let mut prompt = Self::of_approval(request_id, tool, input, description.as_deref(), suggestions);
        if let Some(feature) = feature {
            prompt.feature = Some(feature.as_str().into());
            if feature != nexus_session_types::event::REVIEW_FULL_APPROVAL_FEATURE {
                prompt.kind = PromptKind::Ui;
            }
        }
        if prompt.kind == PromptKind::Ui
            || !nexus_session_types::tool_rows::can_allow_request(tool, input, feature.as_deref())
        {
            prompt.options.retain(|option| option.decision == Decision::Deny);
        }
        Some(prompt)
    }

    /// The prompt of a start that waits until the person signs `agent` in. Nothing answers it: the sign-in closes it.
    fn of_sign_in(request_id: &str, agent: SessionAgent) -> Self {
        OpenPrompt {
            request_id: request_id.to_owned(),
            kind: PromptKind::SignIn,
            summary: sign_in_summary(agent),
            options: Vec::new(),
            feature: None,
            questions: Vec::new(),
            agent: Some(agent.as_str().to_owned()),
        }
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
            questions: if question { facts::questions(input) } else { Vec::new() },
            agent: None,
        }
    }

    /// Adds "Always allow", with the rule it saves, when the agent offers one.
    pub fn offer_always(&mut self, suggestions: &[PermissionSuggestion]) {
        let Some(raw) = always_suggestion(suggestions).map(|index| &suggestions[index].raw) else {
            return;
        };
        let place = raw.get("destination").and_then(Value::as_str);
        let Some((_, label)) = SAVED.iter().find(|(name, _)| Some(*name) == place) else {
            return;
        };
        // "Deny" stays last.
        let at = self.options.len().saturating_sub(1);
        let always = PromptOption {
            decision: Decision::AllowAlways,
            label: (*label).to_owned(),
            rule: rules(raw),
        };
        self.options.insert(at, always);
    }
}

#[cfg(test)]
#[path = "prompt_events_tests.rs"]
mod tests;
