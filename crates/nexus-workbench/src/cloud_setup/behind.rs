//! The setup script while an agent works already: the machine is `ready` once its code and the script's own copies are
//! there, and the script goes on behind the session.
//!
//! Off unless Gateway asks for it ([`Setup::set_early`]). The machine keeps the old order, setup first, when the script
//! has the line [`WAIT_MARK`], or when the script cannot have copies of its own ([`crate::clone`]).
//!
//! The saved state stays `setup` until the script ends, so the machine's preparation over SSH holds the person's
//! sign-ins back as before. A host that restarts meanwhile runs the script again, once, and apart from the agent as
//! before: its copies are the repositories as the first run found them, so they hold nothing the agent made since.
//! Where that cannot be had, the setup counts as cut off, and the agent installs what its task needs.
//!
//! The agent hears it with its first message, with one command that waits for the end ([`WAIT`]). A session shows the
//! setup's row while it runs and how it ended.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::changes::fenced;
use super::{Changes, Inner, Phase, Setup, save, script_lives};
use crate::clone::Began;
use crate::cloud_start::StepKind;
use crate::event::{SetupStatus, WbEvent};
use crate::now_ms;

/// The line of a setup script that keeps the agent waiting for its end.
pub const WAIT_MARK: &str = "# nexus: wait";

/// Under the home folder: the command that waits for the setup's end and prints how it went.
const WAIT: &str = ".nexus/wait-setup";

/// Under the home folder: how the setup ended. Not there while it runs.
const RESULT: &str = ".nexus/setup-result";

/// Why a setup that ran while the host stopped has no result.
pub(super) const CUT_OFF: &str = "Nexus restarted while the setup ran, so the setup was cut off.";

/// How much of the script, and of its output, is told.
const TOLD: usize = 4 * 1024;

/// A setup that runs behind its sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Behind {
    /// The sessions that were told it runs.
    pub(super) sessions: Vec<String>,
    /// When it began, in Unix milliseconds.
    pub(super) since: i64,
}

/// How a setup that ran behind its sessions ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct End {
    /// Why it failed.
    pub(crate) failure: Option<String>,
    /// The end of what it printed, with no secret.
    pub(crate) output: String,
    pub(crate) took_ms: u64,
    /// What it changed that the repositories did not get.
    pub(crate) changes: Option<Changes>,
}

/// Whether `script` asks that the agent waits for its end.
fn waits(script: &str) -> bool {
    script.lines().any(|line| line.trim() == WAIT_MARK)
}

impl Setup {
    /// Whether the agent may start while the setup script runs. Set before [`Setup::claim`].
    pub fn set_early(&self, early: bool) {
        self.inner().early = early;
    }

    /// Whether this run may go on behind the agent.
    pub(crate) fn early(&self) -> bool {
        let inner = self.inner();
        inner.early && !inner.script.as_deref().is_some_and(waits)
    }

    /// Whether the setup script runs behind the machine's sessions now.
    pub fn runs_behind(&self) -> bool {
        self.inner().behind.is_some()
    }

    /// The code is there and the script goes on in its copies: the machine is ready with project `project_id`.
    pub(crate) fn ready_early(&self, project_id: String) {
        let mut inner = self.inner();
        inner.phase = Some(Phase::Ready { project_id });
        inner.end = None;
        inner.behind = Some(Behind {
            sessions: Vec::new(),
            since: now_ms(),
        });
        inner.start.begin(StepKind::Agent, now_ms());
        save(&inner, "ready");
    }

    /// The script begins with `repos`. Before [`Setup::ready_early`], which saves them.
    pub(super) fn began_with(&self, repos: Vec<Began>) {
        self.inner().began = repos;
    }

    /// The sessions that follow a setup that was cut off and may run again: none when it does not.
    pub(crate) fn runs_again_for(&self) -> Vec<String> {
        let inner = self.inner();
        let behind = inner.behind.as_ref().filter(|_| !inner.began.is_empty());
        behind.map(|behind| behind.sessions.clone()).unwrap_or_default()
    }

    /// What the script that was cut off began with. Nothing when it may not run again.
    pub(super) fn began(&self) -> Vec<Began> {
        self.inner().began.clone()
    }

    /// The script begins again: from here on it does not once more. False when that cannot be saved: it must not begin
    /// then. A host that stops before this finds the setup as it was.
    pub(super) fn begins_again(&self) -> bool {
        let mut inner = self.inner();
        inner.began = Vec::new();
        save(&inner, "ready")
    }

    /// Session `thread_id` was told the setup runs. False when the setup ended meanwhile.
    pub(crate) fn follow(&self, thread_id: &str) -> bool {
        let mut inner = self.inner();
        let Some(behind) = &mut inner.behind else {
            return false;
        };
        if !behind.sessions.iter().any(|id| id == thread_id) {
            behind.sessions.push(thread_id.to_string());
            save(&inner, "ready");
        }
        true
    }

    /// Whether session `thread_id` was told already (its creation asked again).
    pub(crate) fn follows(&self, thread_id: &str) -> bool {
        let inner = self.inner();
        let sessions = inner.behind.as_ref().map(|behind| &behind.sessions);
        sessions.is_some_and(|sessions| sessions.iter().any(|id| id == thread_id))
    }

    /// The setup that ran behind the sessions ended. Answers how, and the sessions to tell. With none, the first
    /// session tells it ([`Setup::end`]).
    /// While a process of the script may live, the person's sign-ins still wait.
    pub(crate) fn ended_behind(&self, failure: Option<String>, output: String) -> Option<(End, Vec<String>)> {
        let held = failure.is_some() && script_lives();
        let ended = self.ended_behind_held(failure, output, held);
        if held && ended.is_some() {
            self.end_the_rest();
        }
        ended
    }

    /// [`Setup::ended_behind`], while a process of the script may live when `held`.
    pub(super) fn ended_behind_held(
        &self,
        failure: Option<String>,
        output: String,
        held: bool,
    ) -> Option<(End, Vec<String>)> {
        let mut inner = self.inner();
        let behind = inner.behind.take()?;
        inner.held = held;
        // It ended: a host that starts while its last process is held back does not run it again.
        inner.began = Vec::new();
        let end = End {
            // The log is an earlier run's then.
            output: if failure.as_deref() == Some(CUT_OFF) {
                String::new()
            } else {
                tail(&output)
            },
            failure,
            took_ms: u64::try_from(now_ms() - behind.since).unwrap_or(0),
            changes: inner.changes.clone(),
        };
        inner.changes_told = !behind.sessions.is_empty();
        inner.end = Some(end.clone());
        save(&inner, "ready");
        Some((end, behind.sessions))
    }

    /// How the setup that ran behind the sessions ended, for a session that starts or started as it did.
    pub(crate) fn end(&self) -> Option<End> {
        self.inner().end.clone()
    }

    /// How a setup that ran behind no session failed, until the first one told it.
    pub(crate) fn untold_failure(&self) -> Option<End> {
        let inner = self.inner();
        let end = inner.end.clone().filter(|end| end.failure.is_some());
        end.filter(|_| !inner.changes_told)
    }

    /// What the agent hears with its first message while the setup runs.
    pub(crate) fn running_for_agent(&self, home: &Path) -> String {
        let script = self.inner().script.clone();
        let what = match script {
            Some(script) => format!("Its script:\n{}", head(script.trim())),
            None => {
                "The project has no script of its own, so Nexus installs the dependencies its lock files name.".into()
            }
        };
        format!(
            "The project's setup still runs in the background. The code is here, and you can read, search and edit it \
             now. What the setup installs (dependencies, tools, built files) is not here yet. Do not install it \
             yourself meanwhile.\nA local server that answers before the setup ended may be one the setup started, not \
             yours. Use the address that your own command printed.\nBefore you build, test or run the project, wait for the setup with this command:\nsh \
             {}\nIt ends when the setup ends, and prints how it went. If a time limit stops the command, run it \
             again.\n{what}",
            home.join(WAIT).display()
        )
    }
}

impl End {
    /// What the agent hears: how it ended, and what is not in the folder.
    pub(crate) fn for_agent(&self) -> String {
        let mut text = match &self.failure {
            None => "The project's setup ended. What it installed is in the folder now.".to_string(),
            Some(why) if why == CUT_OFF => format!(
                "{why} It did not finish, and Nexus does not run it again. What it should install may not be in the \
                 folder. Install what the task needs yourself."
            ),
            // The reason holds the script's last line.
            Some(why) => format!(
                "The project's setup failed. What it made before that may be in the folder only in part. Install what \
                 the task needs yourself.\n{}",
                fenced(&format!("{why}\n\nThe end of its output:\n{}", self.output.trim_end()))
            ),
        };
        if let Some(changes) = &self.changes {
            text.push('\n');
            text.push_str(&changes.for_agent());
        }
        text
    }

    /// Whether the agent must hear it even when it does nothing now.
    pub(crate) fn matters(&self) -> bool {
        self.failure.is_some() || self.changes.as_ref().is_some_and(|changes| !changes.files.is_empty())
    }

    /// Session `thread_id`'s setup row at the end, and what the person hears of its changes.
    pub(crate) fn for_person(&self, thread_id: &str) -> Vec<WbEvent> {
        let status = match self.failure {
            None => SetupStatus::Done,
            Some(_) => SetupStatus::Failed,
        };
        // The reason first: a script that never started printed nothing.
        let output = match &self.failure {
            None => self.output.clone(),
            Some(why) => format!("{why}\n{}", self.output),
        };
        let mut events = vec![row(thread_id, status, output, Some(self.took_ms))];
        if let Some(changes) = &self.changes {
            events.extend(changes.for_person(thread_id));
        }
        events
    }
}

/// Session `thread_id`'s setup row while the setup runs.
pub(crate) fn running_row(thread_id: &str) -> WbEvent {
    row(thread_id, SetupStatus::Running, String::new(), None)
}

fn row(thread_id: &str, status: SetupStatus, output: String, duration_ms: Option<u64>) -> WbEvent {
    WbEvent::Setup {
        id: format!("setup_{thread_id}"),
        command: "The project's setup".into(),
        status,
        output,
        exit_code: None,
        duration_ms,
    }
}

/// Puts the command that waits for the setup in the home folder, before anybody hears of it.
pub(crate) fn open_wait(home: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(home.join(RESULT)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    crate::private_fs::create_dir_all(&home.join(".nexus"))?;
    let result = home.join(RESULT).to_string_lossy().replace('\'', r"'\''");
    let script = format!("#!/bin/sh\nuntil [ -s '{result}' ]; do sleep 1; done\ncat '{result}'\n");
    crate::private_fs::write(&home.join(WAIT), script.as_bytes())
}

/// Ends the wait with `text`.
pub(crate) fn close_wait(home: &Path, text: &str) -> std::io::Result<()> {
    crate::private_fs::create_dir_all(&home.join(".nexus"))?;
    // Written whole under its name, so the command never prints half of it.
    crate::private_fs::write(&home.join(RESULT), format!("{}\n", text.trim_end()).as_bytes())
}

/// The state to save for `state`: a machine that is ready while its setup runs still holds the sign-ins back, and says
/// after a restart that it was cut off.
pub(super) fn saved_as<'a>(inner: &Inner, state: &'a str) -> &'a str {
    if inner.behind.is_some() && state == "ready" {
        "setup"
    } else {
        state
    }
}

fn head(text: &str) -> String {
    match text.char_indices().nth(TOLD) {
        Some((at, _)) => format!("{}\n[cut]", &text[..at]),
        None => text.to_string(),
    }
}

fn tail(text: &str) -> String {
    let mut at = text.len().saturating_sub(TOLD);
    while !text.is_char_boundary(at) {
        at += 1;
    }
    text[at..].to_string()
}

#[cfg(test)]
#[path = "behind_tests.rs"]
mod tests;
