//! A new cloud session in a Gateway project (`workspace/cloud_default.rs`): Gateway starts it (`POST /v1/sessions`
//! with the project), on a machine of its own with every repository of the project the person can read and the
//! project's setup. The app then follows that machine as any of its cloud machines: it waits until the relay reaches
//! it, waits for the session Gateway made there, and sends the messages that waited meanwhile.
//!
//! A refused start (any answer but a session, offline too) is said in the person's words and goes back to New session
//! on this computer with the message kept: there is no queue for later.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nexus_cloud::Error;
use nexus_cloud::desktop::sessions::ProjectStart;
use nexus_desktop_core::settings::Settings;
use nexus_workbench::event::Via;

use super::{Cloud, CloudStart, ENDED, Machines, StartClock, running, send_waiting, words};

/// How a start waits for the session on its machine: it asks Gateway every `look`, for at most `most` once the relay
/// reaches the machine.
#[derive(Debug, Clone, Copy)]
pub(super) struct Patience {
    pub look: Duration,
    pub most: Duration,
}

impl Patience {
    pub const START: Patience = Patience {
        look: Duration::from_secs(1),
        most: Duration::from_secs(300),
    };
}

/// Why a start that waited [`Patience::most`] failed.
pub const NOT_STARTED: &str = "The project's machine did not start the session within 5 minutes.";

/// Why a first message with files does not start in the cloud from a project: Gateway's start takes text only.
pub const FILES_FIRST: &str = "A cloud project session starts from text. Send the files in your next message.";

/// The Gateway project a cloud start runs in, and what its start learned. Clones share it.
#[derive(Debug, Clone, Default)]
pub struct ProjectRun {
    /// The Gateway project, `prj_…`.
    pub id: String,
    pub name: String,
    state: Arc<Mutex<RunState>>,
    /// Bumped when Gateway's session ended, so Try again starts a new one.
    attempt: Arc<AtomicU32>,
}

#[derive(Debug, Default)]
struct RunState {
    /// Gateway's session, `cs_…`, once it answered.
    session: Option<String>,
    /// Its machine, `cm_…`, once known: the sidebar places it in the project by this.
    machine: Option<String>,
    /// The session on its machine, once the host started it.
    thread: Option<String>,
    /// Why Gateway refused the start, in the person's words.
    refused: Option<String>,
}

impl ProjectRun {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> ProjectRun {
        ProjectRun {
            id: id.into(),
            name: name.into(),
            ..ProjectRun::default()
        }
    }

    fn with<T>(&self, read: impl FnOnce(&mut RunState) -> T) -> T {
        read(&mut self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// Gateway's session, once it answered: its machine's `sessionId`.
    pub fn session(&self) -> Option<String> {
        self.with(|state| state.session.clone())
    }

    /// Its machine, once known.
    pub fn machine(&self) -> Option<String> {
        self.with(|state| state.machine.clone())
    }

    /// The session on its machine, once the host started it.
    pub fn thread(&self) -> Option<String> {
        self.with(|state| state.thread.clone())
    }

    /// Why Gateway refused the start. Read once: Try again starts clean.
    pub fn take_refused(&self) -> Option<String> {
        self.with(|state| state.refused.take())
    }

    /// The start's idempotency key: the same on a retry, a new one after Gateway's session ended.
    fn key(&self, request_id: &str) -> String {
        match self.attempt.load(Ordering::SeqCst) {
            0 => request_id.to_string(),
            attempt => format!("{request_id}-{attempt}"),
        }
    }
}

/// Who pays, as the model chip says: the person's own plan, else Nexus credits.
pub fn payer(via: Via) -> &'static str {
    match via {
        Via::Subscription => "plan",
        Via::Nexus => "nexus",
    }
}

/// The start as Gateway reads it.
pub fn ask(start: &CloudStart, run: &ProjectRun) -> ProjectStart {
    ProjectStart {
        project: run.id.clone(),
        agent: start.new.agent.as_str().to_string(),
        model: start.new.model.clone(),
        prompt: start.new.text.clone(),
        title: words::session_title(&start.new.text),
        key: run.key(&start.request_id),
        payer: payer(start.new.via),
    }
}

/// Starts `start` in project `run` (see the module): answers the session's id on its machine.
pub async fn start(
    machines: &Machines,
    cloud: &Cloud,
    settings: &(dyn Fn() -> Settings + Sync),
    start: &CloudStart,
    run: &ProjectRun,
) -> Result<String, String> {
    if !start.new.attachments.images.is_empty() || !start.new.attachments.files.is_empty() {
        return Err(refuse(run, FILES_FIRST.to_string()));
    }
    let mut clock = StartClock::new(&format!("{} in {}", start.session_id(), run.name));
    let started = match cloud.start_project(&ask(start, run)).await {
        Ok(started) => started,
        Err(error) => return Err(refuse(run, refusal(&error))),
    };
    let session = started.session.id.clone();
    run.with(|state| state.session = Some(session.clone()));
    clock.lap("create");
    if started.session.ended() {
        run.attempt.fetch_add(1, Ordering::SeqCst);
        return Err(ended_line(started.session.error));
    }
    let machine = match started.machine {
        Some(machine) => machine.machine.id,
        None => machine_of(machines, cloud, &session).await?,
    };
    run.with(|state| state.machine = Some(machine.clone()));
    machines.sync(&settings());
    running(machines, &machine, None, &start.waiting).await?;
    clock.lap("machine");
    let thread = match started.session.thread_id {
        Some(thread) => thread,
        None => thread_of(start, run, Patience::START, || cloud.project_session(&session)).await?,
    };
    run.with(|state| state.thread = Some(thread.clone()));
    clock.lap("session");
    clock.report();
    send_waiting(machines, &machine, &thread, &start.waiting).await?;
    Ok(thread)
}

fn refuse(run: &ProjectRun, line: String) -> String {
    run.with(|state| state.refused = Some(line.clone()));
    line
}

/// The machine Gateway made for session `session`, from the list, when its answer named none yet.
async fn machine_of(machines: &Machines, cloud: &Cloud, session: &str) -> Result<String, String> {
    cloud.sync().await?;
    machines
        .cloud()
        .into_iter()
        .find(|machine| machine.info.session_id.as_deref() == Some(session))
        .map(|machine| machine.id)
        .ok_or_else(|| "Nexus started the session but named no machine for it.".to_string())
}

/// Waits until Gateway says the session runs on its machine: answers its id there. Fails when the session ended,
/// when the person ended it, or after [`Patience::most`].
pub(super) async fn thread_of<F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    patience: Patience,
    mut read: F,
) -> Result<String, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<nexus_cloud::desktop::sessions::CloudSession, Error>>,
{
    let since = Instant::now();
    loop {
        if start.waiting.ended() {
            return Err(ENDED.into());
        }
        // A read that fails (a blip) is asked again; the deadline still holds.
        if let Ok(session) = read().await {
            if let Some(thread) = session.thread_id {
                return Ok(thread);
            }
            if session.ended() {
                run.attempt.fetch_add(1, Ordering::SeqCst);
                return Err(ended_line(session.error));
            }
        }
        if since.elapsed() >= patience.most {
            return Err(NOT_STARTED.into());
        }
        tokio::time::sleep(patience.look).await;
    }
}

fn ended_line(error: Option<String>) -> String {
    match error {
        Some(error) => format!("The project's session ended before it started: {error}"),
        None => "The project's session ended before it started.".into(),
    }
}

/// What a refused project start says (Gateway's codes, `handlers/sessions.rs` and the cloud's limits).
pub fn refusal(error: &Error) -> String {
    let Error::Api { status, code, .. } = error else {
        return match error {
            Error::NotFound => "This project is gone, or cloud sessions are off on this Nexus.".into(),
            Error::Network(_) => "Nexus can't be reached, so the session can't start in the cloud.".into(),
            other => other.to_string(),
        };
    };
    let line = match (status, code.as_str()) {
        (409, "github_connection_required") => "Connect GitHub in Nexus first, so the cloud can clone the project.",
        (409, "project_archived") => "This project is archived, so it can't start cloud sessions.",
        (409, "project_has_no_repos") => "This project has no repositories yet. Add one on its page first.",
        (409, "repo_setup_unavailable") => "This project's setup can't run in the cloud yet.",
        (400, "payer_unsupported") => {
            "This Nexus runs cloud sessions on Nexus credits only. Pick them in the model menu."
        }
        (400, "project_id_unsupported") => "Projects are off on this Nexus, so the session can't start from one.",
        (400, "invalid_agent") | (400, "model_required") | (400, "invalid_model") => {
            "This agent or model can't run in the cloud. Pick another in the model menu."
        }
        (429, "cloud_daily_starts") => "You reached today's limit of cloud starts.",
        (429, "cloud_machine_limit") => "You have as many cloud machines as your plan allows. End one first.",
        (429, "cloud_trial_limit") => "Your trial's cloud time is used up.",
        (429, "cloud_trial_busy") => "Your trial's cloud machine is in use. End that session first.",
        (402, "payment_past_due") => "Your organization's payment is past due, so cloud sessions are paused.",
        (403, "cloud_not_enabled") => "Cloud machines are not turned on for this organization.",
        (403, _) => "Your role in this organization can't use cloud machines.",
        (503, _) => "Cloud machines are having trouble right now.",
        _ => return error.to_string(),
    };
    line.to_string()
}

#[cfg(test)]
#[path = "project_start_tests.rs"]
mod tests;
