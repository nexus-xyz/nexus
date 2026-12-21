//! How `nexus opencode` starts OpenCode. OpenCode's TUI is a client of a server: by default the person's background
//! service, which never sees this run's environment. So a TUI run starts with `--standalone`: a private server inside
//! the TUI, which takes this run's environment.

use crate::agents::Conversation;

/// OpenCode's subcommands. Any other first word is the folder the TUI opens.
const SUBCOMMANDS: &[&str] = &[
    "upgrade",
    "update",
    "uninstall",
    "acp",
    "api",
    "debug",
    "auth",
    "mcp",
    "plugin",
    "models",
    "stats",
    "mini",
    "run",
    "session",
    "service",
    "reload",
    "pair",
    "serve",
    "help",
];

/// OpenCode's options that take a value, so their value is not read as a subcommand.
const WITH_VALUE: &[&str] = &[
    "--server",
    "--session",
    "-s",
    "--prompt",
    "--log-level",
    "--completions",
];

/// Whether `args` open OpenCode's TUI on a server the run may choose: no subcommand, no `--help` or `--version`, and
/// no `--server` or `--standalone` of the person's own.
pub fn starts_tui(args: &[String]) -> bool {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let flag = arg.split('=').next().unwrap_or(arg);
        if matches!(
            flag,
            "--server" | "--standalone" | "--help" | "-h" | "--version" | "-v" | "--wizard" | "--completions"
        ) {
            return false;
        }
        if WITH_VALUE.contains(&arg.as_str()) {
            args.next();
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return !SUBCOMMANDS.contains(&arg.as_str());
    }
    true
}

/// Which OpenCode session a TUI run is. `--session <id>` names it. `--continue` leaves it to OpenCode, so the run does
/// not know it. Otherwise the CLI picks a new id, which OpenCode creates.
pub fn conversation(args: &[String]) -> Conversation {
    if !starts_tui(args) {
        return Conversation::Unknown;
    }
    let mut args_iter = args.iter();
    while let Some(arg) = args_iter.next() {
        let named = match arg.as_str() {
            "--session" | "-s" => args_iter.next().map(String::as_str),
            "--continue" | "-c" => return Conversation::Unknown,
            _ => arg.strip_prefix("--session="),
        };
        if let Some(id) = named {
            return if is_session_id(id) {
                Conversation::Known(id.to_string())
            } else {
                Conversation::Unknown
            };
        }
    }
    Conversation::New(format!("ses_{}", uuid::Uuid::new_v4().simple()))
}

/// Whether `id` is one of OpenCode's session ids.
fn is_session_id(id: &str) -> bool {
    id.starts_with("ses") && id.len() <= 128 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The TUI's arguments, on its own private server.
pub fn standalone_args(args: &[String]) -> Vec<String> {
    let mut out = vec!["--standalone".to_string()];
    out.extend(args.iter().cloned());
    out
}

#[cfg(test)]
#[path = "opencode_run_tests.rs"]
mod tests;
