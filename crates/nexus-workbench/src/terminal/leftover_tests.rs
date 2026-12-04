use std::sync::Arc;

use super::*;
use crate::terminal::Execution;

/// A command the agent wrote and runs now, under its control.
fn running(terminals: &Terminals, thread: &str, request: &str, command: &str) -> Arc<Execution> {
    let entry = terminals
        .stage(
            "",
            thread,
            std::path::PathBuf::from("/unused"),
            &serde_json::json!({"command": command, "request_id": request}),
        )
        .expect("stage");
    {
        let mut state = entry.state();
        state.info.status = "running".into();
        state.info.agent_written = true;
        state.info.owner = "agent".into();
    }
    entry
}

fn names(leftovers: &[Leftover]) -> Vec<String> {
    leftovers.iter().map(|leftover| leftover.name.clone()).collect()
}

#[test]
fn only_commands_the_agent_left_running_and_still_controls_are_named_and_each_once() {
    let terminals = Terminals::default();
    running(&terminals, "t", "a", "npm run dev");
    running(&terminals, "t", "b", "sleep 1").state().keep_running = true;
    running(&terminals, "t", "c", "cargo build").state().watch.requested = true;
    running(&terminals, "t", "d", "taken").state().info.owner = "user".into();
    running(&terminals, "t", "e", "typed").state().info.agent_written = false;
    running(&terminals, "t", "f", "secret").state().info.private = true;
    running(&terminals, "t", "g", "done").state().info.status = "completed".into();
    running(&terminals, "t", "h", "shell").state().info.interactive = true;
    running(&terminals, "other", "a", "elsewhere");

    assert_eq!(names(&terminals.take_leftovers("", "t")), ["npm run dev"]);
    // Named once: the agent that keeps it on purpose is not asked again.
    assert!(terminals.take_leftovers("", "t").is_empty());
    // A command started since is named on its own.
    running(&terminals, "t", "i", "python -m http.server");
    assert_eq!(names(&terminals.take_leftovers("", "t")), ["python -m http.server"]);
    // Another scope's session is not this one.
    assert!(terminals.take_leftovers("elsewhere", "other").is_empty());
}

fn leftover(id: &str, name: &str) -> Leftover {
    Leftover {
        id: id.into(),
        name: name.into(),
    }
}

#[test]
fn the_notice_names_the_commands_and_says_how_to_stop_them() {
    assert_eq!(
        format_notice(&[leftover("cmd-1", "npm run dev")]),
        "This command you started is still running after your turn ended: \"npm run dev\" (cmd-1). Stop it if you \
         no longer need it with terminal_stop. Keep one running only when the person needs it, such as a server they \
         asked for, and tell them."
    );
    assert_eq!(
        format_notice(&[leftover("cmd-1", "npm run dev"), leftover("cmd-2", "")]),
        "These commands you started are still running after your turn ended: \"npm run dev\" (cmd-1), cmd-2. Stop \
         each one you no longer need with terminal_stop. Keep one running only when the person needs it, such as a \
         server they asked for, and tell them."
    );
    let many: Vec<_> = (1..=7).map(|n| leftover(&format!("cmd-{n}"), "sleep")).collect();
    let text = format_notice(&many);
    assert!(text.contains("\"sleep\" (cmd-5), 2 more. "), "{text}");
    assert!(!text.contains("cmd-6"), "{text}");
}

/// Readers find some notices by their text (`Workbench::steer_notice`): this one matches none of them.
#[test]
fn the_notice_matches_no_other_notice_reader() {
    let text = format_notice(&[leftover("cmd-1", "npm run dev")]);
    assert!(crate::terminal::watch::watch_notice(&text).is_none());
    assert!(!text.starts_with(crate::moving::MOVED));
    assert!(!text.contains("compacted the conversation"));
    assert!(!text.starts_with("The watched "));
}
