//! The hook an app uses to start a session's agent inside a sandbox of its own: [`install`] gives a function that
//! turns the agent's [`Spawn`] into the command that runs it sandboxed. The workbench calls it only for the agent's
//! own start, after every probe of the program (version, login, plan) ran on the plain [`Spawn`]. Without one,
//! agents start as before. A hook error stops the launch.

use std::borrow::Cow;
use std::io;
use std::sync::OnceLock;

use crate::event::SessionAgent;
use crate::process::Spawn;

/// The sandboxed command for an agent and session, or `None` to start the command as it is.
pub type Wrap = fn(&Spawn, SessionAgent, &str) -> io::Result<Option<Spawn>>;

static WRAP: OnceLock<Wrap> = OnceLock::new();

/// Sets the hook for this process. Only the first call counts.
pub fn install(wrap: Wrap) {
    let _ = WRAP.set(wrap);
}

/// The command that starts `spawn` for `agent`: the hook's, or `spawn` itself.
pub(crate) fn wrapped<'a>(spawn: &'a Spawn, agent: SessionAgent, thread: &str) -> io::Result<Cow<'a, Spawn>> {
    let Some(wrap) = WRAP.get() else {
        return Ok(Cow::Borrowed(spawn));
    };
    Ok(wrap(spawn, agent, thread)?.map_or(Cow::Borrowed(spawn), Cow::Owned))
}
