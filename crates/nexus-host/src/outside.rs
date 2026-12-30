//! Outside access: the person's other programs, such as `nexus sessions`, reach the desktop app's engine while the
//! person allows it. The switch is Settings › Privacy › "Let other apps control sessions", `outsideAccess` in the
//! settings that `--settings` names.
//!
//! - While it is on, the engine keeps a token of its own for these programs, with where it listens, in
//!   `<data>/outside-access.json`. The file is private, and agents in the sandbox cannot read it
//!   ([`crate::agent_sandbox::desktop_service_files`]).
//! - Turning it off deletes the file and the token, and ends every connection that used the token. Turning it on again
//!   makes a new token.
//! - A connection with that token is a [`Peer::Outside`]. It may list, read, start, message, answer, rename and stop
//!   sessions, and add a project. It cannot sign the engine in or out, stop or update it, or make any other call.

use std::path::{Path, PathBuf};
use std::time::Duration;

use nexus_desktop_core::settings_file::SettingsFile;
use nexus_protocol::ops::{self, Operation};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::Listening;
#[cfg(doc)]
use crate::server::Peer;

/// The file in the engine's data folder.
pub const FILE: &str = "outside-access.json";
/// What a call that outside access does not allow is told.
pub const REFUSED: &str = "Outside access cannot make this call.";
/// How often the engine reads the switch.
const LOOK: Duration = Duration::from_secs(1);

/// The version 1 calls of `nexus sessions`: what version 2 has no operation for yet.
const V1_CALLS: [&str; 3] = ["wb_threads", "wb_overview", "wb_project_add"];

/// The version 2 operations of `nexus sessions`.
const V2_CALLS: [&str; 11] = [
    ops::ListProjects::INFO.name,
    ops::ListSessions::INFO.name,
    ops::GetSession::INFO.name,
    ops::ListSessionEvents::INFO.name,
    ops::WatchSession::INFO.name,
    ops::Unwatch::INFO.name,
    ops::CreateSession::INFO.name,
    ops::UpdateSession::INFO.name,
    ops::SendSessionMessage::INFO.name,
    ops::AnswerSessionPrompt::INFO.name,
    ops::InterruptSession::INFO.name,
];

/// Whether a version 2 call is one that outside access allows.
pub fn allows_v2(call: &str) -> bool {
    V2_CALLS.contains(&call)
}

/// Whether a version 1 call is one that outside access allows.
pub fn allows_v1(call: &str) -> bool {
    V1_CALLS.contains(&call)
}

/// A version 1 call as outside access may make it. A project that another program adds is never the person's own, so
/// its settings wait for a yes in the app. Err: the call is refused.
pub fn narrow(call: &str, args: &mut Value) -> Result<(), &'static str> {
    if !allows_v1(call) {
        return Err(REFUSED);
    }
    if let Some(args) = args.as_object_mut() {
        args.remove("own");
    }
    Ok(())
}

/// The outside token while the switch is on. None: it is off.
#[derive(Clone, Debug)]
pub struct Gate(watch::Sender<Option<String>>);

impl Default for Gate {
    fn default() -> Gate {
        Gate(watch::channel(None).0)
    }
}

impl Gate {
    /// The connection that `token` opens, when it is the outside token now.
    pub fn admits(&self, token: &str) -> Option<Admitted> {
        let now = self.0.borrow().clone()?;
        crate::files::same_token(token, &now).then(|| Admitted {
            token: now,
            gate: self.0.subscribe(),
        })
    }

    pub(crate) fn set(&self, token: Option<String>) {
        self.0.send_replace(token);
    }

    fn is_open(&self) -> bool {
        self.0.borrow().is_some()
    }
}

/// A connection that the outside token opened.
#[derive(Debug)]
pub struct Admitted {
    token: String,
    gate: watch::Receiver<Option<String>>,
}

/// Resolves once the outside access of `admitted` ends. Never, for a connection that is not outside access.
pub async fn ended(admitted: &mut Option<Admitted>) {
    let Some(Admitted { token, gate }) = admitted else {
        return std::future::pending().await;
    };
    let _ = gate.wait_for(|now| now.as_deref() != Some(token.as_str())).await;
}

/// Follows the switch until `stop`: opens the gate and writes its file while the switch is on, else closes both.
pub async fn follow(
    gate: Gate,
    settings: SettingsFile,
    data: PathBuf,
    listening: Listening,
    mut stop: watch::Receiver<bool>,
) {
    let file = data.join(FILE);
    loop {
        let on = nexus_task::spawn_blocking({
            let settings = settings.clone();
            move || settings.load().outside_access == Some(true)
        })
        .await
        .unwrap_or(false);
        if !on {
            // Also a file left by an engine that did not stop.
            close(&gate, &file);
        } else if !gate.is_open() {
            match open(&file, &listening) {
                Ok(token) => gate.set(Some(token)),
                Err(error) => eprintln!("nexus-host: outside access: {error}"),
            }
        }
        tokio::select! {
            () = tokio::time::sleep(LOOK) => {}
            _ = crate::server::stopped(&mut stop) => break,
        }
    }
    close(&gate, &file);
}

fn close(gate: &Gate, file: &Path) {
    gate.set(None);
    let _ = std::fs::remove_file(file);
}

/// Writes a new token, and where the engine listens, to `file`. Its token.
fn open(file: &Path, listening: &Listening) -> Result<String, String> {
    let token = crate::files::new_token();
    let mut text = json!({ "token": token });
    match listening {
        Listening::Socket(socket) => text["socket"] = json!(socket),
        Listening::Port(port) => text["port"] = json!(port),
    }
    let text = format!("{text}\n");
    if cfg!(windows) {
        nexus_desktop_core::atomic_file::write_atomic_closed(file, text.as_bytes())
            .map_err(|e| format!("Could not write {}: {e}", file.display()))?;
    } else {
        crate::files::save_private(file, &text)?;
    }
    Ok(token)
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
