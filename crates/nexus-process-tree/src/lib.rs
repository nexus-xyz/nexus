//! What an agent run left behind, found by its mark.
//!
//! A harness (Claude Code, Codex, OpenCode) starts MCP servers and shells. Some of them leave the harness's process
//! group (Codex gives each MCP server a group of its own, OpenCode a session of its own), so a signal to the group
//! misses them, and they outlive the run. Every process inherits its parent's environment, though: the app puts a
//! mark there when it starts the harness (`NEXUS_RUN=<id>`), and [`with_env`] finds each process that still carries it.
//!
//! - Linux reads `/proc/<pid>/environ`.
//! - macOS reads `sysctl(KERN_PROCARGS2)`, which holds the arguments and then the environment.
//! - Windows has no such reader: a Job Object holds the run's tree there instead.
//!
//! The environment read is the one a process started with. A process that drops the mark (`env -u`, `env -i`)
//! escapes; that is the documented way out.

mod environ;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(test, target_os = "macos"))]
mod macos_parse;

pub use environ::{has_env, with_env};
