//! Cloud machines: one Linux VM per Code session, which Nexus Gateway starts at its
//! provider. This build runs them through `nexus_cloud::desktop`: Gateway's list,
//! create, wake, sleep and delete, the relay to each one's host, the setup on every connect, and the Claude and GitHub
//! sign-ins it gets from this computer. Here: [`GpuiEnv`], what the cloud machines need from this build (the Nexus
//! app's settings.json and keychain, the sign-in, and `machines.rs` for their relays and events), and two steps the
//! screens take: a new cloud session ([`start_session`], `startCloudSession`) and its end ([`end_session`],
//! `endCloudSessions`). The words the screens show are the Nexus app's (`words`, from its `cloud-state.ts`).
//!
//! The cloud machines run only while this build owns the store ([`start`]): they write
//! settings.json. While the Nexus app runs, it runs them, and they are listed here as it saved them.

pub mod project_start;
pub mod setup_line;
pub mod waiting;
pub mod words;

mod start_signal;

pub use start_signal::StartClock;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use nexus_client::Client;
use nexus_desktop_core::secrets::Vault;
use nexus_desktop_core::settings::Settings;
use nexus_remote::install::{Fetch, Source};
use nexus_remote::machine::{Sink, Status};
use nexus_workbench::api::CreateArgs;
use nexus_workbench::event::{Project, ThreadStatus, ThreadSummary};
use serde_json::{Value, json};

pub use nexus_cloud::desktop::{
    Cloud, CloudAccount, CloudEnv, CloudInfo, CloudPort, CloudProgress, CloudRepo, CloudState, CloudStep,
    GITHUB_NOT_CONNECTED, Options,
};

use crate::code_run::NewSession;
use crate::machines::Machines;
use waiting::{Message, Waiting};

/// Where a new cloud session's repository is cloned on its machine (`clone.ts`'s `DEFAULT_PARENT`).
const CLONE_PARENT: &str = "~";

/// How often a session's start looks at its machine while it comes up.
const LOOK: Duration = Duration::from_millis(200);

/// How long a machine may take from leaving Gateway's queue to running Nexus. Past it, the start fails.
const STUCK: Duration = Duration::from_secs(180);

/// Why a start that took longer than [`STUCK`] failed.
pub const STUCK_ERROR: &str = "The machine did not start within 3 minutes.";

/// Why a start stops after the person ended its session.
const ENDED: &str = "The session was ended.";

/// What the cloud machines need from this build: the Nexus app's settings.json (written only while this build owns
/// the store) and keychain, the Gateway sign-in, and `machines.rs`, where their relays' events and their own go.
pub struct GpuiEnv {
    machines: Arc<Machines>,
    client: Mutex<Option<Client>>,
}

impl GpuiEnv {
    fn new(machines: Arc<Machines>, client: Client) -> GpuiEnv {
        GpuiEnv {
            machines,
            client: Mutex::new(Some(client)),
        }
    }
}

impl CloudEnv for GpuiEnv {
    fn settings(&self) -> Settings {
        crate::desktop_settings::load()
    }

    fn update_settings(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<(), String> {
        crate::desktop_settings::update(|settings| {
            change(settings);
            Ok(())
        })
        .map(drop)
    }

    fn vault(&self) -> Vault {
        crate::keychain::vault()
    }

    fn gateway(&self) -> Option<Client> {
        self.client.lock().ok()?.clone()
    }

    fn emit(&self, event: &str, payload: Value) {
        self.machines.cloud_event(event, &payload, &self.settings());
    }

    fn sink(&self, machine: &str) -> Arc<dyn Sink> {
        self.machines.sink(machine)
    }

    fn source(&self) -> Source {
        crate::machines::host_source()
    }

    fn fetch(&self) -> Option<Fetch> {
        Some(crate::machines::host_fetch())
    }

    /// The Nexus app's data folder, so either app reaches a machine with the key the other made.
    fn data_dir(&self) -> PathBuf {
        crate::paths::data_dir().unwrap_or_else(|| std::env::temp_dir().join("nexus-desktop"))
    }
}

static RUNNING: OnceLock<(Cloud, Arc<GpuiEnv>)> = OnceLock::new();

/// Run the cloud machines here, once this build owns the store: their saved relays start (a sleeping one stays
/// asleep), and Gateway's list is asked for now and every 30 seconds. Once for the app's life.
pub fn start(client: Client) {
    if RUNNING.get().is_some() {
        return;
    }
    let machines = crate::machines::get();
    let env = Arc::new(GpuiEnv::new(machines.clone(), client));
    let runtime = crate::code_run::runtime();
    let _inside = runtime.enter();
    let cloud = Cloud::new(env.clone(), Options::default());
    if RUNNING.set((cloud.clone(), env)).is_ok() {
        machines.set_cloud(cloud.clone());
        cloud.start();
    }
}

/// The cloud machines, while they run here.
pub fn get() -> Option<Cloud> {
    RUNNING.get().map(|(cloud, _)| cloud.clone())
}

/// The sign-in changed (signed in or out, another organization or Gateway): the previous one's cloud machines end
/// here before this returns, and the new one's are asked for.
pub fn session_changed(client: Option<Client>) {
    if let Some((cloud, env)) = RUNNING.get() {
        if let Ok(mut current) = env.client.lock() {
            *current = client;
        }
        cloud.session_changed();
    }
}

/// A new cloud session (`startCloudSession`): its first message and choices, the repository to clone, and the request
/// id its session and machine are named from (`t_<request id>`), the same on a retry. `waiting` holds the messages
/// sent after the first while the machine starts; a clone shares them. `cloning` is where the repository's clone
/// stands while it runs, for the start's line; a clone shares it too.
#[derive(Debug, Clone)]
pub struct CloudStart {
    pub request_id: String,
    /// The repository to clone; empty for a session with no project, which starts on an empty workspace.
    pub repo: String,
    pub new: NewSession,
    pub waiting: Waiting,
    pub cloning: CloneProgress,
    /// A start from a Gateway project (`project_start.rs`): Gateway starts it with every repository of the project.
    /// None: a start from `repo` alone, as before.
    pub project: Option<project_start::ProjectRun>,
    /// The read-only copy of this computer's notes that the session gets ([`send_memory`]), read as the start begins
    /// (`workspace/cloud_memory.rs`). None: no note goes, as while shared memory or the project's Memory is off, and an
    /// empty copy clears what an earlier attempt left on the machine.
    pub memory: Option<nexus_agent_memory::CloudNotes>,
}

impl CloudStart {
    /// The repository to clone, if the session has a project.
    pub fn repo_url(&self) -> Option<&str> {
        Some(self.repo.as_str()).filter(|repo| !repo.trim().is_empty())
    }

    /// The session's id: a repository start's names its machine at Gateway too. A project start's is the one Gateway
    /// gave it on its machine, once known.
    pub fn session_id(&self) -> String {
        self.project
            .as_ref()
            .and_then(project_start::ProjectRun::thread)
            .unwrap_or_else(|| format!("t_{}", self.request_id))
    }

    /// The `sessionId` its machine carries at Gateway: a project start's Gateway session (`cs_…`), once it answered.
    pub fn machine_session(&self) -> String {
        match &self.project {
            Some(run) => run.session().unwrap_or_else(|| self.session_id()),
            None => self.session_id(),
        }
    }
}

/// Where a new cloud session's clone stands while it runs, as git last said it: its stage and percent. None before
/// the clone starts and after it ends. It also holds whether the machine's own setup failed and the start said so, so
/// Try again runs it again ([`attach_setup`]). Cloned, it is the same slot.
/// The clone's last line and its percent, if it said one.
type CloneLine = Option<(String, Option<u8>)>;

#[derive(Debug, Clone, Default)]
pub struct CloneProgress {
    progress: Arc<Mutex<CloneLine>>,
    setup_failed: Arc<AtomicBool>,
}

impl CloneProgress {
    pub fn get(&self) -> Option<(String, Option<u8>)> {
        self.progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn set(&self, progress: Option<(String, Option<u8>)>) {
        *self.progress.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = progress;
    }
}

/// What a cloud machine's own setup says (`wb_cloud_setup`, contract.ts `CloudSetup`).
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetupView {
    state: String,
    repo: Option<String>,
    stage: Option<String>,
    percent: Option<u8>,
    project: Option<Project>,
    reason: Option<String>,
    /// Every repository the setup checks out, with its folder and base. An older host leaves it out.
    #[serde(default)]
    repos: Vec<SetupRepo>,
}

/// One repository a machine's setup checks out (contract.ts `CloudSetupRepo`).
#[derive(Debug, Clone, serde::Deserialize)]
struct SetupRepo {
    folder: String,
    branch: Option<String>,
}

/// The progress line while a machine clones: git's stage for one repository; for several, how many, each folder at its
/// branch, then the stage ("Cloning 2 repositories: web (main), acme-api (develop) · Receiving objects").
fn cloning_line(stage: String, repos: &[SetupRepo]) -> String {
    if repos.len() < 2 {
        return stage;
    }
    let each: Vec<String> = repos
        .iter()
        .map(|repo| {
            format!(
                "{} ({})",
                repo.folder,
                repo.branch.as_deref().unwrap_or("default branch")
            )
        })
        .collect();
    format!("Cloning {} repositories: {} · {stage}", repos.len(), each.join(", "))
}

/// Waits for `machine`'s own setup of `start`'s repository (`wb_cloud_setup`), with its progress in
/// `start.cloning`, and answers its project. None when the machine has none (an older host, the setup off, another
/// repository) or its answer was lost: the app then clones as before, and the host joins that clone to a running
/// setup. A failure fails the start with its reason, once; Try again runs the setup again.
async fn attach_setup(machines: &Machines, machine: &str, start: &CloudStart) -> Result<Option<Project>, String> {
    if start.cloning.setup_failed.swap(false, Ordering::SeqCst)
        && answer(machines, machine, "wb_cloud_setup_retry", json!({}))
            .await
            .is_err()
    {
        return Ok(None);
    }
    let attached = loop {
        if start.waiting.ended() {
            break Err(ENDED.to_string());
        }
        let Some(view) = answer(machines, machine, "wb_cloud_setup", json!({}))
            .await
            .ok()
            .and_then(|view| serde_json::from_value::<SetupView>(view).ok())
        else {
            break Ok(None);
        };
        if !view.repo.as_deref().is_some_and(|repo| same_repo(repo, &start.repo)) {
            break Ok(None);
        }
        match view.state.as_str() {
            "ready" => break Ok(view.project),
            "failed" => {
                start.cloning.setup_failed.store(true, Ordering::SeqCst);
                let reason = view.reason.unwrap_or_else(|| "no reason given".into());
                break Err(format!("Setting up {} failed: {reason}", view.repo.unwrap_or_default()));
            }
            "setup" => start.cloning.set(Some((words::RUNNING_SETUP.into(), None))),
            "cloning" => start.cloning.set(Some((
                cloning_line(view.stage.unwrap_or_else(|| "Starting".into()), &view.repos),
                view.percent,
            ))),
            _ => break Ok(None),
        }
        tokio::time::sleep(CLONE_POLL).await;
    };
    start.cloning.set(None);
    attached
}

/// Whether `a` and `b` (a GitHub URL or `owner/name`) are the same repository.
fn same_repo(a: &str, b: &str) -> bool {
    fn key(text: &str) -> String {
        let text = text.trim().to_ascii_lowercase();
        let text = ["https://github.com/", "http://github.com/", "git@github.com:"]
            .iter()
            .find_map(|prefix| text.strip_prefix(prefix))
            .unwrap_or(&text);
        let text = text.trim_end_matches('/');
        text.strip_suffix(".git").unwrap_or(text).to_string()
    }
    key(a) == key(b)
}

/// How often a new session's clone is asked where it stands.
const CLONE_POLL: Duration = Duration::from_millis(500);

/// Reads where clone `request` on `machine` stands every [`CLONE_POLL`] into `cloning`, until it is dropped.
async fn watch_clone(
    machines: &Machines,
    machine: &str,
    request: &str,
    cloning: &CloneProgress,
) -> std::convert::Infallible {
    loop {
        tokio::time::sleep(CLONE_POLL).await;
        if let Some(progress) = machines.clone_progress(machine, request).await {
            cloning.set(Some(progress));
        }
    }
}

/// Starts a cloud session: Gateway gives session `t_<request id>`
/// its own machine (`Cloud::create`: the same machine on a retry, queued while Nexus has no room), and this waits
/// until it runs and its host was read. Then the repository is cloned there (once, and through a lost connection:
/// [`clone_repo`]), and the session starts there with the first message. A machine that sets the repository up itself
/// at boot is waited for instead ([`attach_setup`]). The messages sent while it started follow, in order ([`Waiting`]). A retry after a failed step resumes the machine from it; a session already made gets the
/// message again only when it stopped. `settings` reads what the cloud machines saved. Answers the session's id.
pub async fn start_session(
    machines: &Machines,
    cloud: &Cloud,
    settings: &(dyn Fn() -> Settings + Sync),
    start: &CloudStart,
) -> Result<String, String> {
    if let Some(run) = &start.project {
        return project_start::start(machines, cloud, settings, start, run).await;
    }
    let id = start.session_id();
    let mut clock = StartClock::new();
    let title = words::session_title(&start.new.text);
    // A session with no project asks for a machine with no repository: Gateway starts it from its base image and sets
    // nothing up at boot (`repo` is only a hint there), and the project step below makes the empty workspace.
    let repo = start.repo_url();
    let machine = match clock.step_gateway("create", cloud.create_for(&id, &title, repo).await, |error| {
        error.code()
    }) {
        Ok(made) => made.machine.id,
        Err(error) => return Err(words::refused(&error)),
    };
    machines.sync(&settings());
    // Try again after a failed step: the machine resumes from it, and that step's error no longer counts.
    let failed = cloud.progress(&machine).filter(|step| step.error.is_some());
    if failed.is_some() {
        clock.step("retry", cloud.retry(&machine))?;
    }
    clock.step("running", running(machines, &machine, failed, &start.waiting).await)?;
    send_memory(cloud, &machine, start).await;
    let new = &start.new;
    if let Some(previous) = machines.thread(&machine, &id) {
        if matches!(previous.status, ThreadStatus::Error | ThreadStatus::Interrupted) {
            clock.step(
                "session",
                send(machines, &machine, &id, &new.text, &new.attachments).await,
            )?;
        }
        clock.step("message", send_waiting(machines, &machine, &id, &start.waiting).await)?;
        clock.report();
        return Ok(id);
    }
    let project = match machines.projects_on(&machine).into_iter().next() {
        Some(project) => {
            clock.lap("project-there");
            project.id
        }
        // No project: an empty workspace (`~/nexus`), nothing cloned.
        None if repo.is_none() => clock.step("project-empty", empty_project(machines, &machine).await)?,
        None => match clock.step("project-setup", attach_setup(machines, &machine, start).await)? {
            Some(project) => project.id,
            None => clock.step("project-clone", clone_repo(machines, &machine, start).await)?,
        },
    };
    // Ended while it cloned: the session is not made.
    if start.waiting.ended() {
        return Err(ENDED.into());
    }
    let thread = clock.step("session-id", nexus_workbench::creation_thread_id(&start.request_id))?;
    let files = clock.step("files", machines.upload(&machine, &thread, &new.attachments).await)?;
    let args = CreateArgs {
        request_id: Some(start.request_id.clone()),
        project_id: project,
        agent: new.agent.as_str().to_string(),
        model: new.model.clone(),
        permission_mode: new.permission_mode.clone(),
        effort: new.effort.map(|effort| effort.as_str().to_string()),
        via: new.via.as_str().to_string(),
        provider: None,
        images: crate::attachments::session_images(&new.attachments),
        text: new.text.clone(),
        worktree: None,
        orchestration: None,
        name: None,
        files,
    };
    let call = if args.files.is_empty() {
        "wb_thread_create"
    } else {
        "wb_thread_create_files"
    };
    let made = clock.step("session", made_thread(machines, &machine, call, args).await)?;
    clock.step("message", send_waiting(machines, &machine, &made, &start.waiting).await)?;
    clock.report();
    Ok(made)
}

/// The empty workspace on `machine` (`wb_project_default`): its project's id.
async fn empty_project(machines: &Machines, machine: &str) -> Result<String, String> {
    let made = answer(machines, machine, "wb_project_default", json!({})).await?;
    serde_json::from_value::<Project>(made)
        .map(|project| project.id)
        .map_err(|error| format!("The machine's answer to wb_project_default: {error}"))
}

/// The session `call` made on `machine`: its id.
async fn made_thread(machines: &Machines, machine: &str, call: &str, args: CreateArgs) -> Result<String, String> {
    let made = answer(machines, machine, call, json!(args)).await?;
    serde_json::from_value::<ThreadSummary>(made)
        .map(|thread| thread.id)
        .map_err(|error| format!("The machine's answer to {call}: {error}"))
}

/// Sends the messages that waited for session `id`, in order, each answered before the next: the host queues them
/// behind the running turn. A failed one goes back first, and the start fails with why; Try again sends it then.
/// Only an error that proves the message did not arrive puts it back. A lost answer does not: the host may have the
/// message, and sending it again would send it twice, so the error says to look in the session.
async fn send_waiting(machines: &Machines, machine: &str, id: &str, waiting: &Waiting) -> Result<(), String> {
    send_each(waiting, |message| async move {
        send(machines, machine, id, &message.text, &message.attachments).await
    })
    .await
}

/// `send_waiting`'s rule, with the one send given: each message once, in order; a failure that proves the message did
/// not arrive puts it back, a lost answer does not.
async fn send_each<F, Fut>(waiting: &Waiting, mut send: F) -> Result<(), String>
where
    F: FnMut(Message) -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    while let Some(message) = waiting.next() {
        if let Err(error) = send(message.clone()).await {
            if error == LOST {
                return Err(format!(
                    "{error} Your last message may have reached the session, so it is not sent again: check the session."
                ));
            }
            waiting.put_back(message);
            return Err(error);
        }
    }
    Ok(())
}

/// One message to session `id`, with its files (`wb_send`, or `wb_send_files` when it has some).
async fn send(
    machines: &Machines,
    machine: &str,
    id: &str,
    text: &str,
    attachments: &crate::attachments::Draft,
) -> Result<(), String> {
    let files = machines.upload(machine, id, attachments).await?;
    let images = crate::attachments::session_images(attachments);
    let call = if files.is_empty() { "wb_send" } else { "wb_send_files" };
    let args = json!({ "threadId": id, "text": text, "images": images, "files": files });
    answer(machines, machine, call, args).await.map(drop)
}

/// What a call says when the machine's answer never came: the call may or may not have been done.
const LOST: &str = "The machine's answer was lost.";

/// A call on machine `machine`, awaited.
async fn answer(machines: &Machines, machine: &str, call: &str, args: Value) -> Result<Value, String> {
    machines.call(machine, call, args).await.map_err(|_| LOST.to_string())?
}

/// Sends `start`'s machine the read-only copy of this computer's notes (`host_memory`), once it is connected and before
/// the session takes its first message. It goes through Gateway's relay as the connect's `host_provision` does, not as
/// a `wb_*` call ([`Machines::call`] takes only those), so only a cloud machine gets it. A machine that can't keep it
/// (an older host) leaves the session without notes, and the start goes on.
///
/// A start with no copy sends an empty one. A retry runs on the same machine, and an earlier attempt may have left its
/// copy there: the host removes the store for an empty copy, so the notes do not outlive the setting that sent them.
async fn send_memory(cloud: &Cloud, machine: &str, start: &CloudStart) {
    let empty = nexus_agent_memory::CloudNotes::default();
    let copy = start.memory.as_ref().unwrap_or(&empty);
    if let Err(error) = cloud
        .call(machine, nexus_workbench::provision::MEMORY_CALL, json!(copy))
        .await
    {
        eprintln!("nexus-desktop: the cloud session's notes did not reach its machine: {error}");
    }
}

/// Whether a call's error says its answer was lost on the way, not that the call failed: the host may still be doing
/// it (nexus-host's server.rs runs each call on its own, and a dropped connection does not stop it).
fn lost(error: &str) -> bool {
    error == LOST || error == nexus_remote::client::LOST
}

/// How long a start waits for its machine's connection to come back after it dropped during the clone.
const RECONNECT: Duration = Duration::from_secs(120);

/// What a start says when the connection dropped during the clone and did not come back in [`RECONNECT`].
const NOT_BACK: &str = "It did not come back within 2 minutes.";

/// What a start says when the clone ended on the machine and made no project.
const CLONE_FAILED: &str = "The repository could not be cloned on the machine.";

/// Clones `repo` on machine `machine` (`wb_project_clone`) and answers its project's id. A lost answer is not a failed
/// clone: the host clones on. The start then waits for the connection to come back and asks the host how the clone
/// went ([`after_lost`]).
async fn clone_repo(machines: &Machines, machine: &str, start: &CloudStart) -> Result<String, String> {
    let request = uuid::Uuid::new_v4().to_string();
    let args = json!({ "source": start.repo, "parent": CLONE_PARENT, "requestId": request });
    // Git's progress is in `start.cloning` until the clone ends or its answer is lost.
    start.cloning.set(Some(("Starting".into(), None)));
    let clone = answer(machines, machine, "wb_project_clone", args);
    let watch = watch_clone(machines, machine, &request, &start.cloning);
    let cloned = match futures::future::select(Box::pin(clone), Box::pin(watch)).await {
        futures::future::Either::Left((cloned, _)) => cloned,
        futures::future::Either::Right((never, _)) => match never {},
    };
    start.cloning.set(None);
    match cloned {
        Ok(cloned) => serde_json::from_value::<Project>(cloned)
            .map(|project| project.id)
            .map_err(|error| format!("The machine's answer to wb_project_clone: {error}")),
        Err(error) if lost(&error) => {
            after_lost(&start.waiting, Patience::START, || look(machines, machine, &request)).await
        }
        Err(error) => Err(error),
    }
}

/// Where a clone whose answer was lost stands, as its machine says.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Cloning {
    /// The machine is not connected, or did not answer.
    Away,
    /// The host still clones.
    Running,
    /// The clone ended: the machine's project, or none when the clone failed.
    Ended(Option<String>),
}

/// How [`after_lost`] waits: at most `reconnect` with no answer from the machine, looking again after `first`, then
/// twice as long each time up to `most`.
#[derive(Debug, Clone, Copy)]
struct Patience {
    reconnect: Duration,
    first: Duration,
    most: Duration,
    /// How long a clone that ended with no project waits for its project before it counts as failed.
    grace: Duration,
}

impl Patience {
    const START: Patience = Patience {
        reconnect: RECONNECT,
        first: Duration::from_millis(500),
        most: Duration::from_secs(5),
        grace: Duration::from_secs(5),
    };
}

/// Asks machine `machine` how clone `request` stands, once it is connected again: still running
/// (`wb_project_clone_progress`), or ended with the machine's project, if any (`wb_overview`).
async fn look(machines: &Machines, machine: &str, request: &str) -> Cloning {
    let connected = machines
        .cloud()
        .into_iter()
        .any(|view| view.id == machine && matches!(view.status, Status::Connected { .. }));
    if !connected {
        return Cloning::Away;
    }
    match answer(
        machines,
        machine,
        "wb_project_clone_progress",
        json!({ "requestId": request }),
    )
    .await
    {
        Ok(Value::Null) => {}
        Ok(_) => return Cloning::Running,
        Err(_) => return Cloning::Away,
    }
    match answer(machines, machine, "wb_overview", json!({})).await {
        Ok(overview) => {
            let projects = serde_json::from_value::<Vec<Project>>(overview["projects"].clone()).unwrap_or_default();
            Cloning::Ended(projects.into_iter().next().map(|project| project.id))
        }
        Err(_) => Cloning::Away,
    }
}

/// Follows a clone whose answer was lost until it ends: answers its project's id. It fails when the machine does not
/// answer for [`Patience::reconnect`], when the clone ended with no project (for [`Patience::grace`]: the host adds the
/// project just after the clone ends), or when the session was ended.
async fn after_lost<F, Fut>(waiting: &Waiting, patience: Patience, mut look: F) -> Result<String, String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Cloning>,
{
    let mut answered = Instant::now();
    let mut backoff = patience.first;
    let mut ended_at: Option<Instant> = None;
    loop {
        if waiting.ended() {
            return Err(ENDED.into());
        }
        let pause = match look().await {
            Cloning::Ended(Some(project)) => return Ok(project),
            Cloning::Ended(None) if ended_at.is_some_and(|since| since.elapsed() >= patience.grace) => {
                return Err(CLONE_FAILED.into());
            }
            Cloning::Away => {
                if answered.elapsed() >= patience.reconnect {
                    return Err(format!("{} {NOT_BACK}", nexus_remote::client::LOST));
                }
                let pause = backoff;
                backoff = (backoff * 2).min(patience.most);
                pause
            }
            // Running, or ended with no project yet.
            seen => {
                ended_at = if seen == Cloning::Ended(None) {
                    ended_at.or_else(|| Some(Instant::now()))
                } else {
                    None
                };
                answered = Instant::now();
                backoff = patience.first;
                patience.first
            }
        };
        tokio::time::sleep(pause).await;
    }
}

/// The clock of a start that may get stuck: it runs from when the machine left Gateway's queue (a queued machine
/// waits as long as Nexus has no room), and starts over when it is queued again.
#[derive(Debug, Default)]
struct Deadline {
    since: Option<Instant>,
}

impl Deadline {
    /// Whether the start is past `limit`, with the machine `queued` or not at `now`.
    fn passed(&mut self, queued: bool, now: Instant, limit: Duration) -> bool {
        if queued {
            self.since = None;
            return false;
        }
        now.duration_since(*self.since.get_or_insert(now)) >= limit
    }
}

/// Resolves once cloud machine `id` runs and its host was read; fails when it fails or goes (`machineRunning`), when
/// it does not run [`STUCK`] after it left the queue, or when the session was ended. `retried` is the failed step a
/// retry started from: it stays the machine's last step until the next one.
async fn running(
    machines: &Machines,
    id: &str,
    retried: Option<CloudProgress>,
    waiting: &Waiting,
) -> Result<(), String> {
    let mut stale = retried;
    let mut deadline = Deadline::default();
    loop {
        if waiting.ended() {
            return Err(ENDED.into());
        }
        let machine = machines.cloud().into_iter().find(|machine| machine.id == id);
        // Once another step shows, the retry is on its way: a failure from then on counts, the same one too.
        if machine.as_ref().is_some_and(|machine| machine.progress != stale) {
            stale = None;
        }
        let failure = match &machine {
            None => Some("The machine for this session was deleted.".to_string()),
            Some(machine) if machine.info.state == CloudState::Gone => {
                Some("The machine for this session was deleted.".to_string())
            }
            Some(machine) if machine.info.state == CloudState::Failed => Some(
                machine
                    .info
                    .error
                    .clone()
                    .unwrap_or_else(|| "The machine for this session broke.".into()),
            ),
            Some(machine) => machine
                .progress
                .as_ref()
                .filter(|step| Some(*step) != stale.as_ref())
                .and_then(|step| step.error.clone()),
        };
        if let Some(failure) = failure {
            return Err(failure);
        }
        let queued = machine
            .as_ref()
            .is_some_and(|machine| machine.info.state == CloudState::Queued);
        if machine.is_some_and(|machine| matches!(machine.status, Status::Connected { .. }) && machine.read) {
            return Ok(());
        }
        if deadline.passed(queued, Instant::now(), STUCK) {
            return Err(STUCK_ERROR.into());
        }
        tokio::time::sleep(LOOK).await;
    }
}

/// How ending a cloud session went (`endCloudSessions`): its machine is deleted, or it holds commits that are on no
/// remote and waits for the person's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Gone,
    /// The worktrees holding commits on no remote: nothing was deleted.
    Unpushed(Vec<String>),
}

/// Ends a cloud session (archive or delete) by deleting its machine: unless `force`,
/// a machine holding commits that are on no remote stays. A deleted one leaves this computer's list at once.
pub async fn end_session(machines: &Machines, cloud: &Cloud, machine: &str, force: bool) -> Result<Ended, String> {
    // A session Gateway started from a project (`cs_…`) ends there too, so it is not left starting.
    let project_session = machines
        .cloud()
        .into_iter()
        .find(|view| view.id == machine)
        .and_then(|view| view.info.session_id)
        .filter(|session| session.starts_with("cs_"));
    let unpushed = cloud.delete(machine, force).await?;
    if !unpushed.is_empty() {
        return Ok(Ended::Unpushed(unpushed));
    }
    if let Some(session) = project_session
        && let Err(error) = cloud.stop_project_session(&session).await
    {
        eprintln!("nexus-desktop-gpui: cloud: stop {session}: {error}");
    }
    machines.forget(machine);
    Ok(Ended::Gone)
}

#[cfg(test)]
mod tests;
