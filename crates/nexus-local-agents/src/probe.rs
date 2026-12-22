//! Lets the host protect a probe before the caller configures its pipes and process lifetime.

use std::collections::HashSet;
use std::io;
use std::process::Command;
use std::sync::{LazyLock, Mutex, OnceLock};

use crate::Agent;

/// Replaces a probe command. The boolean says whether the command inherits its parent's environment.
/// The caller configures stdin, stdout, stderr and the deadline on the returned command.
/// `Ok(None)` means the host's policy permits this agent to run without wrapping.
pub type Wrap = fn(Agent, &Command, bool) -> io::Result<Option<Command>>;

static WRAP: OnceLock<Wrap> = OnceLock::new();

/// Installs the host's probe wrapper. Only the first call takes effect.
pub fn install(wrap: Wrap) {
    let _ = WRAP.set(wrap);
}

/// Returns the protected command or the original command when the host has no wrapper.
pub fn command(agent: Agent, command: Command, inherit_env: bool) -> io::Result<Command> {
    if let Some(wrap) = WRAP.get() {
        match wrap(agent, &command, inherit_env) {
            Ok(Some(protected)) => return Ok(protected),
            Ok(None) => {}
            Err(error) => {
                static REPORTED: LazyLock<Mutex<HashSet<Agent>>> = LazyLock::new(Mutex::default);
                let first = REPORTED.lock().unwrap_or_else(|held| held.into_inner()).insert(agent);
                if first {
                    log::warn!(
                        "Nexus could not prepare the sandbox for {}. {error}",
                        agent.entry().identity.name
                    );
                }
                return Err(error);
            }
        }
    }
    Ok(command)
}
