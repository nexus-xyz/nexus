use nexus_desktop_models::code_blocks::{Todo, TodoStatus, ToolCall, ToolOutput};
use nexus_workbench::event::TurnStatus;

use super::*;
use crate::fakes::{turn, user};

/// A tool call `id`: `command` for a shell, `file` for a file tool; `out` once it finished (`Err` when it failed).
fn call(id: &str, name: &str, command: &str, file: Option<&str>, out: Option<Result<&str, &str>>) -> Block {
    let (output, error) = match out {
        None => (None, None),
        Some(Ok(text)) => (
            Some(ToolOutput {
                text: text.into(),
                ..Default::default()
            }),
            None,
        ),
        Some(Err(text)) => (
            Some(ToolOutput {
                text: text.into(),
                error: true,
                ..Default::default()
            }),
            Some(text.to_string()),
        ),
    };
    Block::Tool {
        call_id: id.into(),
        name: name.into(),
        summary: file.unwrap_or(command).into(),
        error,
        edit: file.map(|file| (1, file.to_string())),
        images: Vec::new(),
        call: Box::new(ToolCall {
            id: id.into(),
            input: match name {
                "Bash" => serde_json::json!({ "command": command }),
                _ => serde_json::json!({ "pattern": command }),
            },
            output,
        }),
    }
}

fn plan(steps: &[(&str, TodoStatus)]) -> Block {
    Block::Plan(
        steps
            .iter()
            .map(|(content, status)| Todo {
                content: content.to_string(),
                status: *status,
                active_form: None,
            })
            .collect(),
    )
}

#[test]
fn the_step_under_way_is_said_as_a_short_sentence() {
    let mut progress = Progress::default();
    let mut blocks = vec![user(1, "fix it")];
    assert_eq!(
        progress.read(&blocks).now,
        Some(THINKING.into()),
        "working, no step yet"
    );
    blocks.push(call("a", "Bash", "cargo nextest run -p voice", None, None));
    assert_eq!(progress.read(&blocks).now, Some("Running the tests.".into()));
    blocks.push(call("b", "Edit", "", Some("crates/voice/src/stream.rs"), None));
    assert_eq!(progress.read(&blocks).now, Some("Editing stream.rs.".into()));
    blocks.push(call("c", "Grep", "BRIEF_CHARS", None, None));
    assert_eq!(progress.read(&blocks).now, Some("Reading the code.".into()));
    blocks.push(call("d", "Bash", "git status", None, None));
    assert_eq!(progress.read(&blocks).now, Some("Running a command.".into()));
    blocks.push(call("e", "mcp__linear__get_issue", "", None, None));
    assert_eq!(
        progress.read(&blocks).now,
        Some("Using a tool.".into()),
        "never a raw tool name"
    );
}

#[test]
fn between_tools_the_plans_step_is_said() {
    let mut progress = Progress::default();
    let blocks = vec![
        user(1, "fix it"),
        call("a", "Bash", "ls", None, Some(Ok("a b"))),
        plan(&[
            ("Find the bug", TodoStatus::Completed),
            ("Fix the parser", TodoStatus::InProgress),
        ]),
    ];
    assert_eq!(progress.read(&blocks).now, Some("Working on: Fix the parser.".into()));
}

#[test]
fn an_ended_turn_is_not_work() {
    let mut progress = Progress::default();
    let blocks = vec![
        user(1, "fix it"),
        call("a", "Bash", "cargo test", None, Some(Ok("ok"))),
        turn(3, TurnStatus::Completed),
    ];
    let reading = progress.read(&blocks);
    assert!(!reading.working);
    assert_eq!(reading.now, None);
    assert!(!progress.read(&[]).working, "an empty session rests");
}

#[test]
fn each_milestone_is_given_once_and_what_was_there_before_is_not() {
    let mut progress = Progress::default();
    let mut blocks = vec![
        user(1, "fix it"),
        call("old", "Edit", "", Some("src/old.rs"), Some(Ok("ok"))),
    ];
    assert_eq!(
        progress.read(&blocks).milestone,
        None,
        "the first read only notes what is there"
    );
    blocks.push(call("a", "Edit", "", Some("src/parser.rs"), None));
    assert_eq!(progress.read(&blocks).milestone, None, "still running");
    blocks[2] = call("a", "Edit", "", Some("src/parser.rs"), Some(Ok("ok")));
    assert_eq!(progress.read(&blocks).milestone, Some("Changed parser.rs.".into()));
    assert_eq!(progress.read(&blocks).milestone, None, "once");
}

#[test]
fn tests_that_ran_say_how_they_went() {
    let mut progress = Progress::default();
    let mut blocks = vec![user(1, "fix it")];
    progress.read(&blocks);
    blocks.push(call(
        "a",
        "Bash",
        "cargo test",
        None,
        Some(Ok("test result: ok. 12 passed; 0 failed")),
    ));
    assert_eq!(progress.read(&blocks).milestone, Some("The tests passed.".into()));
    blocks.push(call(
        "b",
        "Bash",
        "npm test",
        None,
        Some(Ok("Tests: 1 failed, 4 passed")),
    ));
    assert_eq!(progress.read(&blocks).milestone, Some("The tests failed.".into()));
    blocks.push(call("c", "Bash", "pytest", None, Some(Err("exit 1"))));
    assert_eq!(progress.read(&blocks).milestone, Some("The tests failed.".into()));
}

#[test]
fn a_failed_command_and_a_finished_plan_step_are_milestones_a_read_is_not() {
    let mut progress = Progress::default();
    let mut blocks = vec![user(1, "fix it")];
    progress.read(&blocks);
    blocks.push(call("a", "Read", "src/lib.rs", None, Some(Ok("..."))));
    blocks.push(call("b", "Bash", "ls", None, Some(Ok("a b"))));
    assert_eq!(
        progress.read(&blocks).milestone,
        None,
        "reading and a command that worked are not news"
    );
    blocks.push(call("c", "Bash", "cargo build", None, Some(Err("error[E0425]"))));
    assert_eq!(progress.read(&blocks).milestone, Some("A command failed.".into()));
    blocks.push(plan(&[("Find the bug", TodoStatus::InProgress)]));
    progress.read(&blocks);
    let last = blocks.len() - 1;
    blocks[last] = plan(&[("Find the bug", TodoStatus::Completed)]);
    assert_eq!(progress.read(&blocks).milestone, Some("Finished: Find the bug.".into()));
}

#[test]
fn the_newest_milestone_of_a_read_wins() {
    let mut progress = Progress::default();
    let mut blocks = vec![user(1, "fix it")];
    progress.read(&blocks);
    blocks.push(call("a", "Edit", "", Some("a.rs"), Some(Ok("ok"))));
    blocks.push(call("b", "Bash", "cargo test", None, Some(Ok("ok. 0 failed"))));
    assert_eq!(progress.read(&blocks).milestone, Some("The tests passed.".into()));
}

#[test]
fn a_sub_agents_steps_count() {
    let mut progress = Progress::default();
    let mut blocks = vec![user(1, "fix it")];
    progress.read(&blocks);
    blocks.push(Block::Inside {
        path: vec!["task".into()],
        block: Box::new(call("a", "Edit", "", Some("a.rs"), None)),
    });
    assert_eq!(progress.read(&blocks).now, Some("Editing a.rs.".into()));
}
