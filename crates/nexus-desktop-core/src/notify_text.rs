//! The words of a session's notification ([`crate::notify`]): a title that says which session it is (its name, its
//! project, the computer it runs on), a first body line that says what the session wants (the command, the file, the
//! question, the error), and a second line that names its agent and model.

use nexus_workbench::event::{ThreadSummary, TurnStatus, WbEvent};
use nexus_workbench::harness::harness;
use serde_json::Value;

/// A session's title when it has no name and no title yet.
pub const UNTITLED: &str = "Untitled session";
/// A title's session part longer than this is cut, so the project still shows.
const TITLE_CHARS: usize = 60;
/// A command, a question or an error longer than this is cut: the body shows two lines at most.
pub(crate) const ASK_CHARS: usize = 120;
/// A path longer than this keeps its end: the file name says the most.
const PATH_CHARS: usize = 80;

/// `text`'s first non-empty line, trimmed, and cut to `max` characters with an ellipsis.
pub fn cut(text: &str, max: usize) -> String {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
    match line.char_indices().nth(max) {
        Some((at, _)) => format!("{}\u{2026}", line[..at].trim_end()),
        None => line.to_string(),
    }
}

/// `path`, or its last `PATH_CHARS` characters after an ellipsis.
fn cut_path(path: &str) -> String {
    let path = path.trim();
    let count = path.chars().count();
    if count <= PATH_CHARS {
        return path.to_string();
    }
    let tail: String = path.chars().skip(count - PATH_CHARS).collect();
    format!("\u{2026}{tail}")
}

fn text<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).map(str::trim).unwrap_or("")
}

/// The notification's title: the session's name, else its title, else `fallback` (the caller's title), else
/// [`UNTITLED`]; then its project and, for a remote session, the computer.
pub fn title(session: Option<&ThreadSummary>, fallback: &str, project: Option<&str>, machine: Option<&str>) -> String {
    let filled = |text: &str| Some(text.trim().to_string()).filter(|text| !text.is_empty());
    let head = session
        .and_then(|session| session.name.as_deref().and_then(filled))
        .or_else(|| session.and_then(|session| filled(&session.title)))
        .or_else(|| filled(fallback))
        .unwrap_or_else(|| UNTITLED.to_string());
    let head = cut(&head, TITLE_CHARS);
    let project = project.and_then(filled);
    let machine = machine.and_then(filled);
    match (project, machine) {
        (Some(project), Some(machine)) => format!("{head} \u{b7} {project} on {machine}"),
        (Some(project), None) => format!("{head} \u{b7} {project}"),
        (None, Some(machine)) => format!("{head} \u{b7} on {machine}"),
        (None, None) => head,
    }
}

/// The body's second line: the session's agent and model ("Claude Code · Opus 5.5").
pub fn context(session: &ThreadSummary) -> String {
    let agent = harness(session.agent).label();
    match session
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
    {
        Some(model) => format!("{agent} \u{b7} {}", nexus_workbench::cycle::model_label(model)),
        None => agent.to_string(),
    }
}

/// `message` with `context` under it, when there is one.
pub fn body(message: &str, context: Option<&str>) -> String {
    match context.filter(|context| !context.is_empty()) {
        Some(context) => format!("{message}\n{context}"),
        None => message.to_string(),
    }
}

/// What to say about an event, if it is worth a notification. `asker`: the name of the sub-agent an approval comes
/// from, when it comes from one.
pub fn message(event: &WbEvent, asker: Option<&str>) -> Option<String> {
    let said = match event {
        WbEvent::Approval {
            tool,
            input,
            description,
            ..
        } => ask(tool, input, description.as_deref()),
        WbEvent::TurnEnd {
            status: TurnStatus::Completed,
            duration_ms,
            ..
        } => match took(*duration_ms) {
            Some(took) => format!("Finished after {took}"),
            None => "Finished".into(),
        },
        WbEvent::TurnEnd {
            status: TurnStatus::Error,
            error,
            ..
        } => match error
            .as_deref()
            .map(|error| cut(error, ASK_CHARS))
            .filter(|error| !error.is_empty())
        {
            Some(error) => format!("Stopped: {error}"),
            None => "Stopped with an error".into(),
        },
        _ => return None,
    };
    Some(match (event, asker) {
        (WbEvent::Approval { .. }, Some(asker)) => {
            format!("The sub-agent \u{201c}{asker}\u{201d} {}", lower_first(&said))
        }
        _ => said,
    })
}

/// The action text a command or URL notification actually shows.
pub(crate) fn shown_action(tool: &str, input: &Value) -> Option<String> {
    let field = match tool {
        "Bash" => "command",
        "WebFetch" => "url",
        _ => return None,
    };
    let action = cut(text(input, field), ASK_CHARS);
    (!action.is_empty()).then_some(action)
}

/// What an approval asks for: the command, the file, the question, or the tool.
fn ask(tool: &str, input: &Value, description: Option<&str>) -> String {
    let path = || {
        [
            text(input, "file_path"),
            text(input, "notebook_path"),
            text(input, "path"),
        ]
        .into_iter()
        .find(|path| !path.is_empty())
        .map(cut_path)
    };
    let said = match tool {
        "AskUserQuestion" => return question(input),
        "ExitPlanMode" => return "Has a plan for you to approve".into(),
        "Bash" => shown_action(tool, input).map(|action| format!("Wants to run: {action}")),
        "Write" => path().map(|path| format!("Wants to write: {path}")),
        "Edit" | "MultiEdit" | "NotebookEdit" => path().map(|path| format!("Wants to edit: {path}")),
        "WebFetch" => shown_action(tool, input).map(|action| format!("Wants to fetch: {action}")),
        _ => match tool.strip_prefix("mcp__").and_then(|rest| rest.split_once("__")) {
            Some((server, name)) if !server.is_empty() && !name.is_empty() => {
                Some(format!("Wants to use {name} ({server})"))
            }
            _ => None,
        },
    };
    said.or_else(|| {
        description
            .map(|description| cut(description, ASK_CHARS))
            .filter(|description| !description.is_empty())
            .map(|description| format!("Needs your approval: {description}"))
    })
    .unwrap_or_else(|| match tool.trim() {
        "" => "Needs your approval".into(),
        tool => format!("Needs your approval for {tool}"),
    })
}

/// An `AskUserQuestion`'s first question, and how many follow it.
fn question(input: &Value) -> String {
    let questions = input.get("questions").and_then(Value::as_array);
    let first = questions
        .and_then(|questions| questions.first())
        .map(|question| cut(text(question, "question"), ASK_CHARS))
        .filter(|question| !question.is_empty());
    match (first, questions.map_or(0, Vec::len)) {
        (Some(first), 0 | 1) => format!("Asks: {first}"),
        (Some(first), count) => format!("Asks: {first} (and {} more)", count - 1),
        (None, _) => "Has a question for you".into(),
    }
}

/// A turn's length as people say it ("38 s", "4 min 12 s", "1 h 3 min"); None under a second.
fn took(duration_ms: u64) -> Option<String> {
    let seconds = duration_ms / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    Some(match (hours, minutes, seconds) {
        (0, 0, 0) => return None,
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, 0) => format!("{minutes} min"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, 0, _) => format!("{hours} h"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    })
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
#[path = "notify_text_tests.rs"]
mod tests;
