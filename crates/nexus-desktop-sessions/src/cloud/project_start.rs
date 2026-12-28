//! A new cloud session that Gateway starts (`workspace/cloud_default.rs`): Gateway starts it with `POST /v1/sessions`,
//! from a Gateway project, from one repository, or from neither (an empty workspace), on a machine of its own, and (for
//! a project) with the project's setup. The app then follows that machine as any of its cloud machines: it waits until
//! the relay reaches it, waits for the session Gateway made there, and sends the messages that waited meanwhile.
//!
//! A refused start (an answer that says no session was made) is said in the person's words and goes back to New session
//! on this computer with the message kept: there is no queue for later. A create with no sure answer (offline, a 408 or
//! 504, a create Gateway is still making) is not a refusal: it stays a failed cloud start, and Try again asks with the
//! same key (`start_signal::unconfirmed`).
//!
//! A start saved before Nexus closed goes on from the session it already has (`reconnect`): it never asks Gateway for
//! another one, so a restart alone never makes a machine.
//!
//! Once the relay reaches the machine, the start sends it the read-only copy of this computer's notes, as a repository
//! start does (`send_memory`).
//!
//! When the app can't reach a machine that runs, the start is not failed yet: Gateway starts the session there once
//! its wait for the app ends, and the start answers that session (`gateway_runs_it`).
//!
//! Once the session runs, a send that fails does not fail the start: the session opens, and the start's files and
//! messages that did not go are its to send, as any message (`CloudStart::take_unsent`). Each keeps the id its sends
//! carry, the files' too across a restart, so a host that keeps message ids tells the agent once.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nexus_cloud::desktop::sessions::{CloudSession, SessionStart, Target};
use nexus_cloud::{Error, LocalHostError};
use nexus_desktop_core::settings::Settings;
use nexus_workbench::event::Via;
use serde::{Deserialize, Serialize};

use super::start_steps::{self, Steps, beside};
use super::waiting::{Message, Unsent, Waiting};
use super::{
    Cloud, CloudStart, CloudState, ENDED, Machines, STUCK, StartClock, running, send, send_each, send_memory,
    send_waiting, words,
};
use crate::attachments::Draft;
use crate::machines::CloudView;

/// How a start waits for the session on its machine: it asks Gateway every `look`, for at most `most` once the relay
/// reaches the machine. The time while the host says that it gets the code or runs the setup does not count: a setup
/// can take longer than `most`, and the host ends it by its own limit.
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

    /// How long a start the app could not attach waits for Gateway to start its session (`gateway_runs_it`): as a
    /// start waits, which is longer than Gateway's own wait for the app. Short in tests, where a fake Gateway that
    /// holds its threads never starts one.
    #[cfg(not(test))]
    const GATEWAY_RUNS: Patience = Patience::START;
    #[cfg(test)]
    const GATEWAY_RUNS: Patience = Patience {
        look: Duration::from_millis(50),
        most: Duration::from_secs(1),
    };
}

/// Why a start that waited [`Patience::most`] failed.
pub const NOT_STARTED: &str = "The machine did not start the session within 5 minutes.";

/// Why a start that Nexus closed on can't go on: its machine is gone, or Gateway never answered it.
pub const STOPPED: &str = "This start stopped when Nexus closed.";

/// What a start with files and nothing typed says: Gateway's start refuses a blank prompt.
const FILES_PROMPT: &str = "See the attached files.";

/// What a start with neither text nor files says: Gateway's start refuses a blank prompt.
const EMPTY_PROMPT: &str = "Start the session.";

/// The run a cloud start waits on: its project, the repository it starts from, or neither, and what its start learned.
/// The copies of a start share it.
#[derive(Debug, Clone)]
pub struct ProjectRun {
    /// What Gateway starts: a project, one repository, or neither.
    target: Target,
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
    /// A local failure before the request, not a refusal from Gateway.
    local_host_error: Option<LocalHostError>,
    /// Gateway's readable reason when it ended the start at its deadline (`start_timed_out`): the start says it as is.
    timed_out: Option<String>,
    /// Why the agent's sign-in on the machine failed, in the person's words (an expired or declined code): the
    /// machine is fine, so the start says this, not a machine failure.
    sign_in: Option<String>,
    /// Gateway's note on the start while it goes on (`startNote`), for its row.
    note: Option<String>,
    /// The start's files as its first message, made once per session: Try again does not send them again, and a
    /// session Gateway started after the last one ended gets them.
    files: Option<Waiting>,
    /// The id every send of the start's files carries, kept across a restart: a host that keeps message ids tells
    /// the agent once, even when Nexus closed before it recorded the send (`crate::send_once`).
    files_id: Option<String>,
    /// The files were on their way when Nexus closed: the machine may have them. Read once.
    files_unsure: bool,
    /// It was saved before Nexus closed, and its machine is not reached again yet.
    reconnecting: bool,
    /// The app could not reach its machine, and it waits for Gateway to start the session there (`gateway_runs_it`).
    gateway_runs: bool,
    /// What the start does and has done, for its row.
    steps: Steps,
}

/// A run as a saved start keeps it ([`ProjectRun::saved`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedRun {
    project: Option<String>,
    repo: Option<String>,
    session: Option<String>,
    machine: Option<String>,
    thread: Option<String>,
    attempt: u32,
    /// The start's files went: they do not go again.
    files_sent: bool,
    /// The start's files were on their way, not answered yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    files_out: bool,
    /// The id their sends carry ([`RunState::files_id`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    files_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    local_host_error: Option<LocalHostError>,
}

impl ProjectRun {
    /// A run Gateway starts from project `id`.
    pub fn new(id: impl Into<String>) -> ProjectRun {
        ProjectRun::of(Target::Project(id.into()))
    }

    /// A run Gateway starts from repository `repo` (`owner/name`) alone: no project, and no setup of one.
    pub fn repo(repo: impl Into<String>) -> ProjectRun {
        ProjectRun::of(Target::Repo(repo.into()))
    }

    /// A run Gateway starts with no repository and no project: an empty workspace.
    pub fn plain() -> ProjectRun {
        ProjectRun::of(Target::Plain)
    }

    fn of(target: Target) -> ProjectRun {
        ProjectRun {
            target,
            state: Arc::default(),
            attempt: Arc::default(),
        }
    }

    /// What the next launch needs to go on with it.
    pub fn saved(&self) -> SavedRun {
        let (project, repo) = match &self.target {
            Target::Project(id) => (Some(id.clone()), None),
            Target::Repo(repo) => (None, Some(repo.clone())),
            Target::Plain => (None, None),
        };
        self.with(|state| {
            let files = state.files.as_ref().map(Waiting::saved);
            SavedRun {
                project,
                repo,
                session: state.session.clone(),
                machine: state.machine.clone(),
                thread: state.thread.clone(),
                attempt: self.attempt.load(Ordering::SeqCst),
                local_host_error: state.local_host_error,
                files_sent: files.as_ref().is_some_and(|files| files.messages.is_empty()),
                // Still unsure after a restart that did not reach the machine: the next restart is unsure too.
                files_out: files.as_ref().is_some_and(|files| files.out) || state.files_unsure,
                files_id: state.files_id.clone(),
            }
        })
    }

    /// The run of a start that Nexus closed on. Its next [`start`] reconnects.
    pub fn restored(saved: SavedRun) -> ProjectRun {
        let run = ProjectRun::of(match (saved.project, saved.repo) {
            (Some(id), _) => Target::Project(id),
            (None, Some(repo)) => Target::Repo(repo),
            (None, None) => Target::Plain,
        });
        run.attempt.store(saved.attempt, Ordering::SeqCst);
        run.with(|state| {
            state.session = saved.session;
            state.machine = saved.machine;
            state.thread = saved.thread;
            state.files = saved.files_sent.then(|| {
                let sent = Waiting::default();
                sent.close_empty();
                sent
            });
            state.files_id = saved.files_id;
            state.files_unsure = saved.files_out && !saved.files_sent;
            state.local_host_error = saved.local_host_error;
            // A local check can stop a start before there is a session to reconnect to.
            state.reconnecting = state.session.is_some() || state.local_host_error.is_none();
        });
        run
    }

    /// Whether it goes on after a restart, and its machine is not reached again yet.
    pub fn reconnecting(&self) -> bool {
        self.with(|state| state.reconnecting)
    }

    /// Whether its message runs on its machine while the app is not reaching that machine: after a restart, or while
    /// Gateway starts the session without the app. Its line says so, never that the machine failed.
    pub fn reaching(&self) -> bool {
        self.with(|state| state.reconnecting || state.gateway_runs)
    }

    /// The Gateway project it starts in, when it starts in one.
    pub fn project_id(&self) -> Option<&str> {
        match &self.target {
            Target::Project(id) => Some(id),
            Target::Repo(_) | Target::Plain => None,
        }
    }

    fn with<T>(&self, read: impl FnOnce(&mut RunState) -> T) -> T {
        read(&mut self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub(super) fn with_steps<T>(&self, read: impl FnOnce(&mut Steps) -> T) -> T {
        self.with(|state| read(&mut state.steps))
    }

    /// Gateway's session, once it answered: its machine's `sessionId`.
    pub fn session(&self) -> Option<String> {
        self.with(|state| state.session.clone())
    }

    /// This run once Gateway answered it with session `session`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn answered(self, session: &str) -> ProjectRun {
        self.with(|state| state.session = Some(session.into()));
        self
    }

    /// This run once Gateway refused it, with `line` in the person's words.
    #[cfg(any(test, feature = "test-support"))]
    pub fn refused_with(self, line: &str) -> ProjectRun {
        refuse(&self, line.into());
        self
    }

    /// Its machine, once known.
    pub fn machine(&self) -> Option<String> {
        self.with(|state| state.machine.clone())
    }

    /// The session on its machine, once the host started it.
    pub fn thread(&self) -> Option<String> {
        self.with(|state| state.thread.clone())
    }

    pub(super) fn local_host_error(&self) -> Option<LocalHostError> {
        self.with(|state| state.local_host_error)
    }

    /// Gateway's reason when it ended the start at its deadline. Start again then needs a new machine.
    pub fn timed_out(&self) -> Option<String> {
        self.with(|state| state.timed_out.clone())
    }

    /// Gateway's note on the start while it goes on, such as a host other than the wanted one.
    pub fn note(&self) -> Option<String> {
        self.with(|state| state.note.clone())
    }

    /// Gateway noted `text` on this start.
    #[cfg(any(test, feature = "test-support"))]
    pub fn noted(&self, text: &str) {
        self.with(|state| state.note = Some(text.into()));
    }

    /// This start's machine is `machine`.
    #[cfg(any(test, feature = "test-support"))]
    pub fn on_machine(&self, machine: &str) {
        self.with(|state| state.machine = Some(machine.into()));
    }

    /// Gateway's start deadline ended this start's session, as `reason` says.
    #[cfg(any(test, feature = "test-support"))]
    pub fn ended_at_deadline(&self, reason: &str) {
        self.with(|state| state.timed_out = Some(reason.into()));
    }

    /// Why the agent's sign-in on the machine failed, when that ended the start.
    pub fn sign_in_failed(&self) -> Option<String> {
        self.with(|state| state.sign_in.clone())
    }

    /// Why Gateway refused the start. Read once: Try again starts clean.
    pub fn take_refused(&self) -> Option<String> {
        self.with(|state| state.refused.take())
    }

    /// Gateway ended the session: Try again starts a new one, and that one gets the start's files again. The ended
    /// session's thread goes, so a message typed while the new one starts waits for its thread instead of going to the
    /// one that is gone. Gateway's session and its machine stay until the next start names new ones: End names the
    /// start by them until then (`CloudStart::is_session`).
    fn next_session(&self, waiting: &Waiting) {
        self.attempt.fetch_add(1, Ordering::SeqCst);
        self.with(|state| {
            state.thread = None;
            state.files = None;
            state.files_id = None;
            state.files_unsure = false;
        });
        waiting.reopen();
    }

    /// The start's files as its first message, queued once for this session: Try again sends them only if they did
    /// not go.
    fn files(&self, attachments: &Draft) -> Waiting {
        self.with(|state| {
            let id = state.files_id.get_or_insert_with(crate::send_once::new_id).clone();
            state
                .files
                .get_or_insert_with(|| {
                    let files = Waiting::default();
                    if let Some(message) = first_message(attachments) {
                        let _ = files.push_as(message, Some(id));
                    }
                    files
                })
                .clone()
        })
    }

    /// The start's files that did not go when its session opened ([`CloudStart::take_unsent`]).
    pub(super) fn take_unsent_files(&self) -> Unsent {
        self.with(|state| state.files.as_ref().map(Waiting::take_unsent).unwrap_or_default())
    }

    /// How many sessions Gateway ended for this start ([`Self::next_session`]).
    fn attempt(&self) -> u32 {
        self.attempt.load(Ordering::SeqCst)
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
pub fn ask(start: &CloudStart, run: &ProjectRun) -> SessionStart {
    SessionStart {
        target: run.target.clone(),
        agent: start.new.agent.as_str().to_string(),
        model: start.new.model.clone(),
        permission_mode: start.new.permission_mode.clone(),
        effort: start.new.effort,
        prompt: first_prompt(&start.new.text, &start.new.attachments),
        title: words::session_title(&start.new.text),
        key: run.key(&start.request_id),
        payer: payer(start.new.via),
        app_creation_id: super::first_message::creation_id(&start.new.attachments),
        account: start.account.clone(),
    }
}

/// Gateway's start carries the text and refuses a blank prompt: a start with no text says what it has.
fn first_prompt(text: &str, attachments: &Draft) -> String {
    let text = text.trim();
    if !text.is_empty() {
        return text.to_string();
    }
    if attachments.is_empty() {
        EMPTY_PROMPT.into()
    } else {
        FILES_PROMPT.into()
    }
}

/// Starts `start` in its run (see the module): answers the session's id on its machine.
pub async fn start(
    machines: &Machines,
    cloud: &Cloud,
    settings: &(dyn Fn() -> Settings + Sync),
    start: &CloudStart,
) -> Result<String, String> {
    let attempt = start.run.attempt();
    let made = start_run(machines, cloud, settings, start).await;
    // However it ended: a try after this one asks Gateway.
    start.run.with(|state| state.reconnecting = false);
    forget_ended_codex(machines, &start.run, attempt);
    made
}

/// Gateway ended the run's session since `attempt` ([`ProjectRun::next_session`]): the next start makes a new machine,
/// and the code Codex showed on the old one signs nothing in. It goes, so Start again shows no card for it while the
/// new machine is not named yet.
fn forget_ended_codex(machines: &Machines, run: &ProjectRun, attempt: u32) {
    if run.attempt() != attempt
        && let Some(machine) = run.machine()
    {
        machines.forget_codex_login(&machine);
    }
}

async fn start_run(
    machines: &Machines,
    cloud: &Cloud,
    settings: &(dyn Fn() -> Settings + Sync),
    start: &CloudStart,
) -> Result<String, String> {
    let run = &start.run;
    // The person ended it before Gateway made anything: no session, no machine, and nothing sent.
    if start.waiting.ended() {
        return Err(ENDED.into());
    }
    run.with(|state| {
        state.local_host_error = None;
        state.timed_out = None;
        state.sign_in = None;
        state.note = None;
    });
    let mut clock = StartClock::new();
    run.with_steps(|steps| steps.begin(&crate::paths::cloud_start_times(), Instant::now()));
    let reconnecting = run.reconnecting();
    let (session, machine, failed) = if reconnecting {
        let reached = reconnect(
            start,
            RECONNECT,
            || machines.cloud(),
            || {
                session_then_machines(
                    async { cloud.gateway_session(&run.session().ok_or(Error::NotFound)?).await },
                    async { cloud.sync().await.map(drop).map_err(Error::Network) },
                )
            },
        );
        let (session, machine, asleep) = clock.step("reconnect", reached.await)?;
        run.with(|state| state.machine = Some(machine.clone()));
        if asleep {
            // The session was made and nothing waits for it: its machine sleeps on.
            if let Some(thread) = &session.thread_id
                && run.files(&start.new.attachments).close_empty()
                && start.waiting.close_empty()
            {
                cloud.remember_thread(&machine, thread);
                return Ok(thread.clone());
            }
            cloud.wake(&machine)?;
        }
        machines.sync(&settings());
        (session, machine, None)
    } else {
        let started = match clock.step_create(cloud.start_session(&ask(start, run)).await) {
            Ok(started) => started,
            Err(Error::LocalHost(cause)) => {
                log::warn!("Cloud start: {}", cause.message());
                run.with(|state| state.local_host_error = Some(cause));
                return Err(cause.message().into());
            }
            // Gateway may still have made it: no refusal, so the start stays a cloud start and Try again sends the same
            // key, which answers the session if it was made.
            Err(error) if super::start_signal::unconfirmed(&error) => return Err(refusal(&error)),
            Err(error) => return Err(refuse(run, refusal(&error))),
        };
        run.with(|state| state.session = Some(started.session.id.clone()));
        // A create Gateway answers again (the same key) can name a session that has a note, or that already ended.
        keep_note(run, &started.session);
        if started.session.ended() {
            clock.failed("ended", None);
            return Err(ended_why(start, run, &started.session));
        }
        let machine = match started.machine {
            Some(machine) => machine.machine.id,
            None => clock.step("machine", machine_of(machines, cloud, &started.session.id).await)?,
        };
        run.with(|state| state.machine = Some(machine.clone()));
        machines.sync(&settings());
        // Try again after a failed step: the machine resumes from it, and that step's error no longer counts.
        let failed = cloud.progress(&machine).filter(|step| step.error.is_some());
        if failed.is_some() {
            cloud.retry(&machine)?;
        }
        (started.session, machine, failed)
    };
    // A start that went on after a restart or a failed step: its times are not a whole start's.
    let mut resumed = reconnecting || failed.is_some();
    // Gateway can end the session while its machine is still queued or booting: its deadline ends the wait too.
    let comes_up = machine_or_thread(
        start,
        run,
        GATEWAY_LOOK,
        beside(
            running(machines, &machine, failed, &start.waiting),
            start_steps::watch_machine(machines, &machine, run),
        ),
        || cloud.gateway_session(&session.id),
    );
    // The app could not reach the machine: Gateway may still start the session there (`gateway_runs_it`).
    let by_gateway = match comes_up.await {
        Ok(None) => {
            clock.lap("running");
            None
        }
        // Gateway ran the thread, then stopped the session, and its machine sleeps: as a reopened start whose machine
        // sleeps, the start opens that thread, and wakes the machine only for what still waits to go.
        Ok(Some(thread)) => {
            clock.lap("running");
            run.with(|state| state.reconnecting = false);
            if run.files(&start.new.attachments).close_empty() && start.waiting.close_empty() {
                run.with(|state| state.thread = Some(thread.clone()));
                cloud.remember_thread(&machine, &thread);
                return Ok(thread);
            }
            cloud.wake(&machine)?;
            // The machine list says the machine woke: `running` reads it, as for a reopened start.
            machines.sync(&settings());
            let woke = beside(
                running(machines, &machine, None, &start.waiting),
                start_steps::watch_machine(machines, &machine, run),
            );
            clock.step("running", woke.await)?;
            // Its time includes Gateway's run and the machine's sleep: no whole start's time.
            resumed = true;
            // The app reached the machine itself, so its copy of the notes goes, as on any start it reaches.
            send_memory(cloud, &machine, start).await;
            Some(thread)
        }
        Err(failure) => {
            let up = machine_up(machines, &machine);
            let ran = gateway_runs_it(start, run, failure, up, Patience::GATEWAY_RUNS, || {
                cloud.gateway_session(&session.id)
            });
            Some(clock.step("running", ran.await)?)
        }
    };
    run.with(|state| state.reconnecting = false);
    let prompt = first_prompt(&start.new.text, &start.new.attachments);
    let creation = session.app_creation_id.as_deref();
    if by_gateway.is_none() {
        run.with_steps(|steps| steps.nexus_ready(Instant::now()));
        // Gateway may have started the agent already: its `recall` reads the copy once it lands.
        send_memory(cloud, &machine, start).await;
        // Codex on the ChatGPT plan signs in on its new machine first, with the code the start card shows: the first
        // message waits for it (`codex_sign_in`). A machine that keeps its sign-in answers at once.
        if nexus_workbench::cloud_agent::signs_in_on_machine(start.new.agent, start.new.via) {
            let waiting = start.waiting.clone();
            let ended = move || waiting.ended();
            // The sign-in can wait long for the person: Gateway's deadline still ends it.
            let signed_in =
                unless_gateway_ends(start, run, GATEWAY_LOOK, cloud.codex_sign_in(&machine, &ended), || {
                    cloud.gateway_session(&session.id)
                });
            let signed_in = clock.step("codex", signed_in.await);
            if let Err(error) = &signed_in
                && sign_in_said(machines.codex_login(&machine).as_ref(), error)
            {
                run.with(|state| state.sign_in = Some(error.clone()));
            }
            signed_in?;
        }
        // Gateway waits for the app's first message, with its attachments: the app starts the thread itself.
        if let (Some(creation), None) = (creation, &session.thread_id) {
            let made = beside(
                super::first_message::start_thread(
                    machines,
                    &machine,
                    start,
                    &run.target,
                    &prompt,
                    (&session.id, creation),
                ),
                start_steps::watch_host(machines, &machine, run),
            );
            let read = || cloud.gateway_session(&session.id);
            if let Err(ended) = first_thread(start, run, GATEWAY_LOOK, made, read).await {
                return clock.step("session", Err(ended));
            }
        }
    }
    let thread = match by_gateway.or(session.thread_id.clone()) {
        Some(thread) => {
            clock.lap("session");
            thread
        }
        None => clock.step(
            "session",
            beside(
                thread_of(start, run, Patience::START, machines.session_runs(&session.id), || {
                    cloud.gateway_session(&session.id)
                }),
                start_steps::watch_host(machines, &machine, run),
            )
            .await,
        )?,
    };
    run.with(|state| state.thread = Some(thread.clone()));
    // The machine keeps the thread id too: a session opened by it is still found while the machine sleeps, before its
    // threads are read.
    cloud.remember_thread(&machine, &thread);
    let files = run.files(&start.new.attachments);
    if creation.is_some() && super::first_message::carried(machines, &machine, &thread, start, &prompt).await {
        // They went with the first message: nothing is left to send of them.
        let _ = files.next();
    }
    // The files were on their way when Nexus closed. A host that keeps message ids drops a repeat of their id; an older
    // host may have them already, so they do not go again by themselves. A host whose features are not read yet counts
    // as an older one: a doubt asks the person once, and a second send could tell the agent twice.
    if run.with(|state| std::mem::take(&mut state.files_unsure))
        && !machines.offers(&machine, nexus_workbench::send_once::FEATURE)
        && let Some(message) = files.next()
    {
        files.doubt(message, FILES_UNSURE.into());
    }
    if let Some(message) = start.waiting.take_unsure()
        && super::first_message::arrived(machines, &machine, &thread, &message).await
    {
        start.waiting.take_back(message.id);
    }
    let sent = async {
        send_first(machines, &machine, &thread, &files).await?;
        send_waiting(machines, &machine, &thread, &start.waiting).await
    };
    match clock.step("message", sent.await) {
        Ok(()) => {
            clock.report();
            // One that went on from a failed step says nothing about a whole start.
            if !resumed {
                crate::paths::save_cloud_start_times(&start_steps::with_time(
                    crate::paths::cloud_start_times(),
                    clock.total(),
                ));
            }
        }
        // The session runs, so the start opens it. What did not go is the session's to send now, as any message, and
        // a failure shows on that message (`CloudStart::take_unsent`).
        Err(error) => log::warn!("cloud start: the session runs, and its first messages wait for it: {error}"),
    }
    Ok(thread)
}

/// Why the start's files do not go again by themselves after a restart, to a host that does not keep message ids.
const FILES_UNSURE: &str = "Nexus closed while these files were on their way. They may have reached the session: check it before you send them again.";

/// The start's files as its session's first message: its text is empty, because Gateway's start carries the text.
/// None when the person attached nothing.
fn first_message(attachments: &Draft) -> Option<Message> {
    if attachments.is_empty() {
        return None;
    }
    Some(Message {
        attachments: attachments.clone(),
        ..Message::default()
    })
}

/// Sends the start's files before the messages that waited: Gateway's start takes the text only. Each reaches the
/// session once ([`send_each`]).
async fn send_first(machines: &Machines, machine: &str, id: &str, files: &Waiting) -> Result<(), String> {
    send_each(
        files,
        |message| async move { send(machines, machine, id, &message).await },
    )
    .await
}

/// How a saved start looks for its session again: as often as `look`, for as long as Gateway can't be reached. A
/// session with no machine gets `most` to name one.
const RECONNECT: Patience = Patience {
    look: Duration::from_secs(2),
    most: STUCK,
};

/// Finds the session and the machine of a start that Nexus closed on: Gateway's session, its machine, and whether the
/// machine sleeps. `read` reads the session, then the machines that `list` answers. Fails with [`STOPPED`] when either is gone; the next
/// start is then a new one. A session Gateway's start deadline ended fails with Gateway's reason instead
/// ([`ended_why`]), and a note Gateway made is kept.
async fn reconnect<F, Fut>(
    start: &CloudStart,
    patience: Patience,
    list: impl Fn() -> Vec<CloudView>,
    mut read: F,
) -> Result<(CloudSession, String, bool), String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    let run = &start.run;
    if run.session().is_none() {
        // Gateway never answered: Start again asks with the same key, so a session it did make is that one.
        return Err(STOPPED.into());
    }
    let stopped = || {
        run.next_session(&start.waiting);
        Err(STOPPED.into())
    };
    let mut unnamed: Option<Instant> = None;
    loop {
        if start.waiting.ended() {
            return Err(ENDED.into());
        }
        match read().await {
            // Gateway's start deadline ended it while Nexus was closed: its reason says where the start stood.
            Ok(session) if session.ended() && session.timed_out().is_some() => {
                return Err(ended_why(start, run, &session));
            }
            Ok(session) if session.ended() => return stopped(),
            Ok(session) => {
                keep_note(run, &session);
                let known = run.machine();
                let machine = list().into_iter().find(|machine| {
                    known.as_deref() == Some(&machine.id) || machine.info.session_id.as_deref() == Some(&session.id)
                });
                match machine {
                    Some(machine) if machine.info.state == CloudState::Gone => return stopped(),
                    Some(machine) => {
                        let asleep = words::is_asleep(&machine.info);
                        return Ok((session, machine.id, asleep));
                    }
                    None if known.is_some() => return stopped(),
                    None if unnamed.get_or_insert_with(Instant::now).elapsed() >= patience.most => return stopped(),
                    None => {}
                }
            }
            Err(Error::NotFound) => return stopped(),
            // Offline, or Gateway is restarting: the session is there once it answers.
            Err(_) => {}
        }
        tokio::time::sleep(patience.look).await;
    }
}

/// A reopened start's read: Gateway's `session`, then the `machines` list that names its machine. A session Gateway
/// ended needs no machine, so a failed list read never hides why it ended.
async fn session_then_machines(
    session: impl Future<Output = Result<CloudSession, Error>>,
    machines: impl Future<Output = Result<(), Error>>,
) -> Result<CloudSession, Error> {
    let session = session.await?;
    if !session.ended() {
        machines.await?;
    }
    Ok(session)
}

/// Whether the sign-in on the machine itself said `error` (`cloud:codex`'s last word, `login`): an expired or declined
/// code, in the person's words. A failure to reach the machine says nothing there, and stays a machine failure.
pub(super) fn sign_in_said(login: Option<&serde_json::Value>, error: &str) -> bool {
    login.is_some_and(|login| login["state"] == "failed" && login["error"] == error)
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
/// when the person ended it, or after [`Patience::most`]. Once `runs` ends, it asks at once rather than at the next
/// `look`: Gateway told the app that the session runs.
pub(super) async fn thread_of<F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    patience: Patience,
    runs: impl Future<Output = ()>,
    mut read: F,
) -> Result<String, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    let mut since = Instant::now();
    let mut runs = std::pin::pin!(runs);
    let mut told = false;
    loop {
        if start.waiting.ended() {
            return Err(ENDED.into());
        }
        // A read that fails (a blip) is asked again; the deadline still holds.
        if let Ok(session) = read().await {
            keep_note(run, &session);
            if let Some(thread) = session.thread_id {
                return Ok(thread);
            }
            if session.ended() {
                return Err(ended_why(start, run, &session));
            }
        }
        if run.with_steps(|steps| steps.host_works(Instant::now())) {
            since = Instant::now();
        }
        if since.elapsed() >= patience.most {
            return Err(NOT_STARTED.into());
        }
        tokio::select! {
            () = runs.as_mut(), if !told => told = true,
            () = tokio::time::sleep(patience.look) => {}
        }
    }
}

/// Whether machine `id` runs for Gateway: it can start a session there without the app.
fn machine_up(machines: &Machines, id: &str) -> bool {
    machines
        .cloud_view(id)
        .is_some_and(|machine| machine.info.state == CloudState::Ready)
}

/// The app could not reach a machine that runs (`up`), with `failure`: that alone is no failed start. Gateway starts
/// the session's first turn on the machine's own host once its wait for the app ends, so the start waits for that
/// thread ([`thread_of`]) and answers it, rather than say "could not start" while the session runs (#2170). It fails
/// with `failure` when the machine is not up, and with Gateway's own reason when Gateway ended the session. Any other
/// end of the wait (Gateway still says Starting, or its reads failed) says nothing sure about the session: the start
/// says so ([`UNCONFIRMED`]) instead of a failure. While it waits, the start reads as reaching its machine
/// ([`ProjectRun::reaching`]), not as failed.
pub(super) async fn gateway_runs_it<F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    failure: String,
    up: bool,
    patience: Patience,
    read: F,
) -> Result<String, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    if failure == ENDED || !up || gateway_ended(run, &failure) {
        return Err(failure);
    }
    log::warn!(
        "cloud start: the app could not reach its machine ({failure}); waiting for Gateway to start the session"
    );
    run.with(|state| state.gateway_runs = true);
    let waited = thread_of(start, run, patience, std::future::pending(), read).await;
    run.with(|state| state.gateway_runs = false);
    match waited {
        Ok(thread) => Ok(thread),
        Err(error) if error == ENDED || gateway_ended(run, &error) => Err(error),
        Err(_) => Err(UNCONFIRMED.into()),
    }
}

/// How often the start reads Gateway's session while it waits for its machine ([`unless_gateway_ends`]).
const GATEWAY_LOOK: Duration = Duration::from_secs(10);

/// Reads Gateway's session every `look` until Gateway ends it. Ok names the thread Gateway ran before it ended the
/// session; Err says why it ended with none ([`ended_why`]). A read that fails is asked again, and a note Gateway makes
/// is kept.
async fn gateway_end<F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    look: Duration,
    mut read: F,
) -> Result<String, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    loop {
        tokio::time::sleep(look).await;
        if let Ok(session) = read().await {
            keep_note(run, &session);
            if session.ended() {
                return match session.thread_id {
                    Some(thread) => Ok(thread),
                    None => Err(ended_why(start, run, &session)),
                };
            }
        }
    }
}

/// Runs `work`, unless Gateway ends the session first: then the start fails with Gateway's words ([`ended_why`]), so a
/// Codex sign-in or a first message still waiting at Gateway's start deadline says Gateway's reason rather than wait on.
pub(super) async fn unless_gateway_ends<T, F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    look: Duration,
    work: impl Future<Output = Result<T, String>>,
    read: F,
) -> Result<T, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    tokio::pin!(work);
    tokio::select! {
        done = &mut work => done,
        ended = gateway_end(start, run, look, read) => match ended {
            Err(why) => Err(why),
            // Gateway ran the thread, then ended the session: no failed start. `work` goes on, and the start opens that
            // thread ([`thread_of`]).
            Ok(_) => work.await,
        },
    }
}

/// Waits for the machine to come up (`up`), unless Gateway ends the session first. Gateway can run the session's thread
/// on the machine's own host and then stop it while the app still waits: the machine sleeps then, and its wait would
/// end in a timeout. Ok(Some) names that thread, for the start to open. A session Gateway ended with no thread fails
/// the start with Gateway's words, so a machine still queued at Gateway's start deadline says Gateway's reason.
pub(super) async fn machine_or_thread<F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    look: Duration,
    up: impl Future<Output = Result<(), String>>,
    read: F,
) -> Result<Option<String>, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    tokio::select! {
        done = up => done.map(|()| None),
        ended = gateway_end(start, run, look, read) => ended.map(Some),
    }
}

/// The app starts the session's thread itself, with its attachments (`first_message::start_thread`). Repository setup can
/// take minutes, so Gateway's deadline still ends it ([`unless_gateway_ends`]): the start then fails with Gateway's
/// words. Any other failure is no failed start: Gateway starts the thread with the prompt alone once its wait ends, and
/// the attachments go after it.
pub(super) async fn first_thread<F, Fut>(
    start: &CloudStart,
    run: &ProjectRun,
    look: Duration,
    made: impl Future<Output = Result<(), String>>,
    read: F,
) -> Result<(), String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<CloudSession, Error>>,
{
    match unless_gateway_ends(start, run, look, made, read).await {
        Err(error) if gateway_ended(run, &error) => Err(error),
        Err(error) => {
            eprintln!("nexus-desktop-gpui: the cloud session's first message goes without its attachments: {error}");
            Ok(())
        }
        Ok(()) => Ok(()),
    }
}

/// Keeps the note Gateway made on the session's start (`startNote`, such as `host_not_wanted`) for the start's row.
fn keep_note(run: &ProjectRun, session: &CloudSession) {
    if let Some(note) = session.start_note() {
        run.with(|state| state.note = Some(note.text));
    }
}

/// Why the start failed when Gateway ended its session: Gateway's reason when its start deadline ended it, which says
/// where the start stood, else [`ended_line`]. The next start asks for a new session.
fn ended_why(start: &CloudStart, run: &ProjectRun, session: &CloudSession) -> String {
    run.next_session(&start.waiting);
    if let Some(reason) = session.timed_out() {
        let reason = reason.to_string();
        run.with(|state| state.timed_out = Some(reason.clone()));
        return reason;
    }
    ended_line(session.error.clone())
}

/// Whether `error` is a session Gateway ended ([`ended_why`]): no machine or wait changes that.
fn gateway_ended(run: &ProjectRun, error: &str) -> bool {
    error.starts_with(ENDED_BEFORE) || run.timed_out().as_deref() == Some(error)
}

/// Why a start whose session Gateway may run says nothing surer: Gateway named no thread and did not end the session.
pub const UNCONFIRMED: &str =
    "Nexus could not confirm the start. Check your sessions before you send the message again.";

/// How [`ended_line`] begins.
const ENDED_BEFORE: &str = "The session ended before it started";

fn ended_line(error: Option<String>) -> String {
    match error {
        Some(error) => format!("{ENDED_BEFORE}: {error}"),
        None => format!("{ENDED_BEFORE}."),
    }
}

/// What a refused start says ([`words::refusal`]).
pub fn refusal(error: &Error) -> String {
    match error {
        Error::NotFound => "This repository or project is gone, or cloud sessions are off on this Nexus.".into(),
        Error::Network(_) => "Nexus can't be reached, so the session can't start in the cloud.".into(),
        other => words::refused(other),
    }
}

#[cfg(test)]
#[path = "project_start_tests.rs"]
mod tests;
