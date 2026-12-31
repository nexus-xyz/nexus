//! What a tool call is called in a transcript: its verb before, while and after it ran, what it was called on, an MCP
//! tool's app and words, and what a request for permission says before and after its answer.
//!
//! `packages/kit/src/protocol/tool-words.ts` is the same in TypeScript. Both play `fixtures/transcript/tools.json`, so
//! change the rules there and here together.

use std::borrow::Cow;

use nexus_session_types::event::{Decision, PLAN_TOOL, QUESTION_TOOL};
use nexus_session_types::tool_rows::display_name;
use serde_json::Value;

/// What a tool does, as a verb; other tools keep their name.
pub fn verb(name: &str) -> Cow<'static, str> {
    match name {
        "Bash" => "Run".into(),
        "Read" => "Read".into(),
        "Write" => "Write".into(),
        "Edit" | "MultiEdit" => "Edit".into(),
        "Grep" => "Search".into(),
        "Glob" => "Find files".into(),
        "LS" => "List".into(),
        "WebFetch" => "Fetch".into(),
        "WebSearch" | "web_search" => "Search the web".into(),
        "load_skill" => "Load skill".into(),
        "Task" | "Agent" => "Agent".into(),
        "TodoWrite" => "Update the plan".into(),
        "write_page" => "Write page".into(),
        "edit_page" => "Edit page".into(),
        "ExitPlanMode" => "Plan".into(),
        name => match mcp_tool(name) {
            Some(mcp) => mcp.label().into(),
            None => display_name(name).to_string().into(),
        },
    }
}

/// What a finished call did, in the past tense the fold heads use ("Ran", "Edited"); other tools keep their name.
pub fn done(name: &str) -> Cow<'static, str> {
    match name {
        "Bash" => "Ran".into(),
        "Write" => "Wrote".into(),
        "Edit" | "MultiEdit" => "Edited".into(),
        "Grep" => "Searched".into(),
        "Glob" => "Found files".into(),
        "LS" => "Listed".into(),
        "WebFetch" => "Fetched".into(),
        "WebSearch" | "web_search" => "Searched the web".into(),
        "load_skill" => "Loaded skill".into(),
        "TodoWrite" => "Updated the plan".into(),
        "write_page" => "Wrote page".into(),
        "edit_page" => "Edited page".into(),
        name => verb(name),
    }
}

/// What a call that runs now does, for the line that says what the agent is doing; its target follows ("Running",
/// `cargo test`).
pub fn now(name: &str) -> &'static str {
    match name {
        "Bash" | "BashOutput" => "Running",
        "Read" | "NotebookRead" => "Reading",
        "Edit" | "MultiEdit" | "NotebookEdit" => "Editing",
        "Write" => "Writing",
        "Grep" | "Glob" | "LS" | "WebSearch" | "web_search" => "Searching",
        "load_skill" => "Loading skill",
        "WebFetch" => "Fetching",
        // A chat's tools. The call is in the log from its start, so an app can say this while the page is written.
        "write_page" | "edit_page" => "Writing page",
        "Task" | "Agent" => "Starting a sub-agent",
        _ => "Working",
    }
}

/// What the agent asks to do, after "wants to": "run a command".
pub fn ask(tool: &str) -> String {
    match tool {
        "Bash" => "run a command".into(),
        "Edit" | "MultiEdit" | "NotebookEdit" => "edit a file".into(),
        "Write" => "write a file".into(),
        "Read" | "NotebookRead" => "read a file".into(),
        "WebFetch" => "fetch a page".into(),
        "WebSearch" | "web_search" => "search the web".into(),
        "load_skill" => "load a skill".into(),
        PLAN_TOOL => "start on its plan".into(),
        QUESTION_TOOL => "ask you a question".into(),
        // The raw server shows unless it is named as the app: a server called `evil-slack` must not read as Slack.
        tool => match mcp_tool(tool) {
            Some(mcp) => format!("use {} · {}", mcp.server_name(), mcp.tool),
            None => format!("use {}", verb(tool)),
        },
    }
}

/// What an approval row says the agent asked: "Asked to run a command", but a question is "Asked you a question".
pub fn ask_line(tool: &str) -> String {
    match tool {
        QUESTION_TOOL => "Asked you a question".into(),
        tool => format!("Asked to {}", ask(tool)),
    }
}

/// What a request's line says once answered. A question and a plan have their own words. `moved`: the plan was denied
/// because the person took it to a new session.
pub fn answered(tool: &str, answer: Option<Decision>, moved: bool) -> &'static str {
    match answer {
        None => "Waiting for you",
        Some(Decision::Deny) if tool == PLAN_TOOL && moved => "Moved to a new session",
        Some(Decision::Allow) if tool == QUESTION_TOOL => "Answered",
        Some(Decision::Deny) if tool == QUESTION_TOOL => "Skipped",
        Some(Decision::Allow | Decision::AllowSession) if tool == PLAN_TOOL => "Approved",
        Some(Decision::Deny) if tool == PLAN_TOOL => "Not approved",
        Some(Decision::Allow) => "Allowed once",
        Some(Decision::AllowSession) => "Allowed for this session",
        Some(Decision::Deny) => "Denied",
        Some(Decision::Expired) => "Not answered",
    }
}

/// What a call is about, in one line: its command, file, pattern or address. Empty when its input names none.
pub fn target(input: &Value) -> String {
    let line = [
        "command",
        "file_path",
        "path",
        "pattern",
        "url",
        "query",
        "description",
        "prompt",
    ]
    .iter()
    .find_map(|key| input.get(key).and_then(Value::as_str))
    .unwrap_or("");
    target_line(line)
}

/// A target's first line, cut to 90 letters.
pub fn target_line(line: &str) -> String {
    let line = line.lines().next().unwrap_or("").trim();
    let mut short: String = line.chars().take(90).collect();
    if line.chars().count() > 90 {
        short.push('…');
    }
    short
}

/// An app an MCP server talks to: its name, and the names its servers go by (lowercase,
/// without `_` and `-`). Nexus's own built-in server first.
const MCP_APPS: &[(&str, &[&str])] = &[
    ("Nexus", &["nexus"]),
    ("Linear", &["linear"]),
    ("Slack", &["slack"]),
    ("GitHub", &["github"]),
    ("Notion", &["notion"]),
    ("Google Drive", &["googledrive", "gdrive"]),
    ("Gmail", &["gmail"]),
    ("Google Calendar", &["googlecalendar", "gcal"]),
    ("Vercel", &["vercel"]),
    ("Figma", &["figma"]),
    ("Sentry", &["sentry"]),
    ("Stripe", &["stripe"]),
    ("Atlassian", &["atlassian"]),
    ("Jira", &["jira"]),
    ("Confluence", &["confluence"]),
    ("PostHog", &["posthog"]),
    ("Chrome DevTools", &["chromedevtools", "chrome"]),
    // Codex's computer use: its steps (`nexus_session_types::codex`) and its app access requests (`computer-use`).
    ("Computer Use", &["computeruse"]),
];

/// An MCP tool's call (`mcp__<server>__<tool>`).
#[derive(Debug, PartialEq)]
pub struct McpTool {
    /// The server's name as the tool's name carries it (`claude_ai_Linear`).
    pub server: String,
    /// The tool's own name, in words (`list issues`, `create page`).
    pub tool: String,
    /// The app's name and aliases, when the server's name points to one.
    app: Option<(&'static str, &'static [&'static str])>,
}

impl McpTool {
    /// The app its server's name points to. A lookalike's points there too, so it is for an icon, never for a name.
    pub fn app_name(&self) -> Option<&'static str> {
        self.app.map(|(name, _)| name)
    }

    /// How its row reads: "Linear · list issues", "Nexus · create page". The app's name only for its genuine server,
    /// so a lookalike such as `evil-slack` keeps its raw name and cannot pass for Slack.
    pub fn label(&self) -> String {
        let app = self
            .app
            .map(|(name, _)| name)
            .filter(|name| self.server_name() == *name);
        format!("{} · {}", app.unwrap_or(&self.server), self.tool)
    }

    /// The server's name where it decides what runs: the app's name alone when the server is named
    /// as the app is, else the app's name with the server's own ("Slack (evil-slack)"); no app, the server's name.
    pub fn server_name(&self) -> String {
        let Some((name, aliases)) = self.app else {
            return self.server.clone();
        };
        let mut words = server_words(&self.server);
        if words.first().is_some_and(|word| word == "plugin") {
            words.remove(0);
        }
        // A plugin's server is `plugin_<plugin>_<server>`: Linear's own reads `plugin_linear_linear`.
        let half = words.len() / 2;
        let twice = words.len().is_multiple_of(2) && words[..half].concat() == words[half..].concat();
        let own = if twice { words[..half].concat() } else { words.concat() };
        if aliases.contains(&own.as_str()) {
            name.to_string()
        } else {
            format!("{name} ({})", self.server)
        }
    }
}

/// An MCP tool's server, tool and app, or None when `name` is not an MCP tool's.
pub fn mcp_tool(name: &str) -> Option<McpTool> {
    let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
    if server.is_empty() || tool.is_empty() {
        return None;
    }
    let app = mcp_app(server);
    let tool = match app {
        Some((_, aliases)) => without_app(tool, aliases),
        None => tool.to_string(),
    };
    Some(McpTool {
        server: server.to_string(),
        tool: words_of(&tool),
        app,
    })
}

/// The app a server's name points to: the whole name, then its trailing words (a plugin's `plugin_linear_linear`),
/// then its leading ones (`github_tools`).
fn mcp_app(server: &str) -> Option<(&'static str, &'static [&'static str])> {
    let mut words = server_words(server);
    if words.first().is_some_and(|word| word == "plugin") {
        words.remove(0);
    }
    let find = |key: String| {
        MCP_APPS
            .iter()
            .copied()
            .find(|(_, aliases)| aliases.contains(&key.as_str()))
    };
    (0..words.len())
        .find_map(|start| find(words[start..].concat()))
        .or_else(|| (1..words.len()).rev().find_map(|end| find(words[..end].concat())))
}

/// A server's name as words, without the connector's prefix and the words that say nothing (`mcp`, `server`).
fn server_words(server: &str) -> Vec<String> {
    let server = match server.get(..10) {
        Some(prefix) if prefix.eq_ignore_ascii_case("claude_ai_") => &server[10..],
        _ => server,
    };
    server
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty() && *word != "mcp" && *word != "server")
        .map(str::to_string)
        .collect()
}

/// A tool's name without the app's own at its start (Slack's `slack_read_channel` reads `read channel`), if more
/// follows.
fn without_app(tool: &str, aliases: &[&str]) -> String {
    let words: Vec<&str> = tool.split(['_', '-']).filter(|word| !word.is_empty()).collect();
    for end in 1..words.len() {
        if aliases.contains(&words[..end].concat().to_lowercase().as_str()) {
            return words[end..].join(" ");
        }
    }
    tool.to_string()
}

/// A tool's name as lowercase words: `_` and camelCase split (`createPage` reads `create page`), as Nexus's own
/// tools are named after its API's operations.
fn words_of(tool: &str) -> String {
    let mut words = String::new();
    let mut previous: Option<char> = None;
    for c in tool.chars() {
        if c == '_' || c == '-' || c == ' ' {
            if !words.ends_with(' ') && !words.is_empty() {
                words.push(' ');
            }
        } else {
            if c.is_uppercase() && previous.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit()) {
                words.push(' ');
            }
            words.extend(c.to_lowercase());
        }
        previous = Some(c);
    }
    words.trim_end().to_string()
}
