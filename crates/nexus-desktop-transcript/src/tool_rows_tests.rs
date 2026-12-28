use super::*;
use crate::agent_questions::{PLAN_TOOL, QUESTION_TOOL};
use core::prelude::v1::test;
use nexus_session_types::event::Decision;

#[test]
fn mcp_tools_read_in_words() {
    assert_eq!(tool_verb("mcp__nexus__createPage"), "Nexus · create page");
    assert_eq!(tool_verb("mcp__nexus__writePageVersion"), "Nexus · write page version");
    assert_eq!(tool_verb("mcp__claude_ai_Linear__list_issues"), "Linear · list issues");
    assert_eq!(tool_verb("mcp__slack__slack_read_channel"), "Slack · read channel");
    assert_eq!(tool_verb("mcp__plugin_linear_linear__get_issue"), "Linear · get issue");
    assert_eq!(tool_verb("mcp__my-tools__do_thing"), "my-tools · do thing");
    // A lookalike keeps its own name, so it cannot pass for the app.
    assert_eq!(tool_verb("mcp__evil-slack__post"), "evil-slack · post");
    assert_eq!(ask_verb("mcp__evil-slack__post"), "use Slack (evil-slack) · post");
    assert_eq!(ask_verb("mcp__nexus__createPage"), "use Nexus · create page");
    assert_eq!(ask_verb("mcp__computer-use__Safari"), "use Computer Use · safari");
    assert_eq!(
        mcp_tool("mcp__computer_use__Open_Downloads")
            .expect("an MCP tool")
            .label(),
        "Computer Use · open downloads"
    );
    for name in [
        "mcp__nexus__createPage",
        "mcp__claude_ai_Linear__list_issues",
        "mcp__x__y",
    ] {
        assert!(!tool_verb(name).contains("mcp__"), "{name}");
        assert!(!ask_verb(name).contains("mcp__"), "{name}");
    }
    assert_eq!(tool_verb("Bash"), "Run");
    assert_eq!(tool_verb("mcp__"), "mcp__");
}

#[test]
fn an_answered_tool_request_reads_with_the_canons_words() {
    let line = |tool, answer| answered_label(tool, answer, false);
    assert_eq!(line("Bash", Some(Decision::Allow)), "Allowed once");
    assert_eq!(line("Bash", Some(Decision::AllowSession)), "Allowed for this session");
    assert_eq!(line("Bash", Some(Decision::Deny)), "Denied");
    assert_eq!(line("Bash", Some(Decision::Expired)), "Not answered");
    assert_eq!(line("Bash", None), "Waiting for you");
    // Questions and plans keep their own words.
    assert_eq!(line(QUESTION_TOOL, Some(Decision::Allow)), "Answered");
    assert_eq!(line(PLAN_TOOL, Some(Decision::AllowSession)), "Approved");
    assert_eq!(line(PLAN_TOOL, Some(Decision::Deny)), "Not approved");
    assert_eq!(
        answered_label(PLAN_TOOL, Some(Decision::Deny), true),
        "Moved to a new session"
    );
}

#[test]
fn ask_the_agent_to_fix_it_sends_the_step_and_its_error() {
    assert_eq!(
        fix_request("Bash", "gh pr create --draft", "error: no upstream\n"),
        "This step failed: Ran gh pr create --draft\n\n```\nerror: no upstream\n```\n\nFix it."
    );
    assert!(fix_request("Bash", "", "boom").starts_with("This step failed: Ran\n"));
}

#[test]
fn mcp_tool_apps_keep_their_bundled_marks() {
    // Each app `mcp_tool` knows, but Nexus (its own mark) and Computer Use (no service), by its server's name.
    let servers = [
        "linear",
        "slack",
        "github",
        "notion",
        "gdrive",
        "gmail",
        "gcal",
        "vercel",
        "figma",
        "sentry",
        "stripe",
        "atlassian",
        "jira",
        "confluence",
        "posthog",
        "chrome",
    ];
    for server in servers {
        let call = mcp_tool(&format!("mcp__{server}__list")).expect("an MCP tool");
        let label = call.app_name().expect("a known app");
        assert!(nexus_desktop_ui::assets::mcp_mark(label).is_some(), "{server}");
    }
}
