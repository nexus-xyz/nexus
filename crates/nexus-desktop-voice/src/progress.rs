//! What a Code session's agent is doing, read from its transcript (`code::Block`s), as one short sentence a voice can
//! say: the step under way ("Running the tests."), and the milestones it reaches ("Changed parser.rs.", "The tests
//! passed."). Plain rules, no model call. The call says the step on request and a milestone as a note (`notes.rs`).
//!
//! Only the turn after the person's last message counts. A sub-agent's steps count as the agent's.

use std::collections::HashSet;

use nexus_desktop_models::code_blocks::{Block, TodoStatus};

/// What Nexus says while the agent works with no step to name yet.
pub const THINKING: &str = "The agent is thinking it through.";

/// Commands that run a test suite.
const TEST_COMMANDS: &[&str] = &[
    "cargo test",
    "cargo nextest",
    "npm test",
    "npm run test",
    "pnpm test",
    "pnpm run test",
    "yarn test",
    "bun test",
    "pytest",
    "go test",
    "jest",
    "vitest",
    "make test",
    "rspec",
    "mvn test",
    "gradle test",
    "swift test",
];

/// Tools that only read the code.
const READS: &[&str] = &["read", "grep", "glob", "ls", "search", "find", "read_file", "list_dir"];

/// One read of the transcript.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// A turn is under way: the person's last message has no end after it.
    pub working: bool,
    /// The step under way, as Nexus says it; None at rest.
    pub now: Option<String>,
    /// The newest milestone since the last read, as Nexus says it.
    pub milestone: Option<String>,
}

/// The steps already looked at, so each milestone is given once. The first read only notes what is there. A read
/// formats only the steps it has not seen: it runs at each streamed piece of a long turn.
#[derive(Debug, Default)]
pub struct Progress {
    read_once: bool,
    /// Finished tool calls, by call id.
    tools: HashSet<String>,
    /// Finished plan steps, by their text.
    steps: HashSet<String>,
}

impl Progress {
    /// The transcript now: the step under way, and the newest milestone not given before.
    pub fn read(&mut self, blocks: &[Block]) -> Reading {
        let start = blocks
            .iter()
            .rposition(|block| matches!(block, Block::User { .. }))
            .map(|at| at + 1);
        let Some(start) = start else {
            return Reading::default();
        };
        let turn = &blocks[start..];
        let working = !turn.iter().any(|block| matches!(block, Block::Turn { .. }));
        let mut milestone = None;
        for block in turn {
            if let Some(line) = self.milestone(block)
                && self.read_once
            {
                milestone = Some(line);
            }
        }
        self.read_once = true;
        Reading {
            working,
            now: working.then(|| now(turn)),
            milestone,
        }
    }
}

/// The step under way: the tool still running, else the plan's step in progress, else thinking.
fn now(turn: &[Block]) -> String {
    let last_tool = turn.iter().rev().find_map(|block| match block.inner() {
        Block::Tool { .. } => Some(block.inner()),
        _ => None,
    });
    if let Some(Block::Tool {
        name,
        summary,
        edit,
        call,
        ..
    }) = last_tool
        && call.output.is_none()
    {
        return running(name, summary, edit.as_ref().map(|(_, file)| file.as_str()), &call.input);
    }
    let step = turn.iter().rev().find_map(|block| match block {
        Block::Plan(todos) => todos.iter().find(|todo| todo.status == TodoStatus::InProgress),
        _ => None,
    });
    match step {
        Some(todo) => format!("Working on: {}.", trim_end_marks(&todo.content)),
        None => THINKING.into(),
    }
}

/// A running tool, as Nexus says it.
fn running(name: &str, summary: &str, file: Option<&str>, input: &serde_json::Value) -> String {
    if let Some(file) = file {
        return format!("Editing {}.", file_name(file));
    }
    if let Some(command) = command(summary, input) {
        return if runs_tests(&command) {
            "Running the tests.".into()
        } else {
            "Running a command.".into()
        };
    }
    if READS.contains(&name.to_ascii_lowercase().as_str()) {
        return "Reading the code.".into();
    }
    "Using a tool.".into()
}

impl Progress {
    /// The newest milestone `block` reaches that was not seen before: a file changed, tests ran, a command failed, a
    /// plan step finished.
    fn milestone(&mut self, block: &Block) -> Option<String> {
        match block.inner() {
            Block::Tool {
                call_id,
                summary,
                error,
                edit,
                call,
                ..
            } => {
                let output = call.output.as_ref()?;
                if self.tools.contains(call_id.as_str()) {
                    return None;
                }
                self.tools.insert(call_id.clone());
                let failed = error.is_some() || output.error;
                match (edit, command(summary, &call.input)) {
                    (Some((_, file)), _) if !failed => Some(format!("Changed {}.", file_name(file))),
                    (None, Some(command)) if runs_tests(&command) => Some(
                        if failed || tests_failed(&output.text) {
                            "The tests failed."
                        } else {
                            "The tests passed."
                        }
                        .into(),
                    ),
                    (None, Some(_)) if failed => Some("A command failed.".into()),
                    _ => None,
                }
            }
            Block::Plan(todos) => {
                let mut newest = None;
                for todo in todos.iter().filter(|todo| todo.status == TodoStatus::Completed) {
                    if !self.steps.contains(todo.content.as_str()) {
                        self.steps.insert(todo.content.clone());
                        newest = Some(format!("Finished: {}.", trim_end_marks(&todo.content)));
                    }
                }
                newest
            }
            _ => None,
        }
    }
}

/// The shell command a tool ran, if it is a shell.
fn command(summary: &str, input: &serde_json::Value) -> Option<String> {
    let command = input.get("command")?;
    let text = match command {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => summary.to_string(),
    };
    (!text.trim().is_empty()).then_some(text)
}

fn runs_tests(command: &str) -> bool {
    let command = command.to_ascii_lowercase();
    TEST_COMMANDS.iter().any(|test| command.contains(test))
}

/// Whether a test run's output reports a failure: a count of failed tests above zero, or a FAILED verdict.
fn tests_failed(output: &str) -> bool {
    if output.contains("FAILED") || output.contains("FAIL ") {
        return true;
    }
    let words: Vec<&str> = output
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .collect();
    words.windows(2).any(|pair| {
        pair[0].parse::<u64>().is_ok_and(|count| count > 0)
            && (pair[1].starts_with("failed") || pair[1].starts_with("failing"))
    })
}

/// A path's last part: a voice says "parser.rs", not the whole path.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn trim_end_marks(text: &str) -> &str {
    text.trim().trim_end_matches(['.', '!', '?'])
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
