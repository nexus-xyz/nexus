//! The pull request watch (`nexus_pull_requests::watch`) in the app's own service ([`crate::local`]), while no app is
//! connected. It reads each session's pull request with this computer's `gh` or `glab`, tells the agent what changed,
//! wakes and settles sessions, and answers the agents' pull request tools ([`crate::alone`]).
//!
//! A connected app runs the same watch, and every app does, older ones too. So the service's ends as soon as one
//! connects, and the same news is never told twice. Each time the last app leaves, a new watch starts ([`Shift`]). Its
//! first read is its baseline: what the app told already is not news.
//!
//! An app of the core protocol runs no watch, so this one stays on beside it, and tells it on the [`Board`].
//!
//! It shows no notifications: those are the app's. It does not watch the sessions on the person's servers and cloud
//! machines, which only the app reads.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use nexus_desktop_core::notify::Notifier;
use nexus_desktop_core::settings::Settings;
use nexus_protocol::pull_requests::WatchChange;
use nexus_pull_requests::pull_request::PullRequestStatus;
use nexus_pull_requests::watch::{self, News, PullWatch, Shell, Watches};
use nexus_task::SpawnBoxed;
use nexus_workbench::Emit;
use nexus_workbench::Workbench;
use nexus_workbench::event::WbEvent;
use serde_json::Value;
use tokio::sync::broadcast;

use crate::server::Hub;

/// How long after the last app left the first look at the sessions waits: the app may be restarting, and at the
/// service's start the workbench first ends the sessions the last run left open.
const FIRST_LOOK_AFTER: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 15_000 });

/// The app's settings, as its binary gives them to the service. A change keeps every other value in the file,
/// those of a newer app too.
pub trait WatchSettings: Send + Sync {
    fn load(&self) -> Settings;
    fn update(&self, change: &mut dyn FnMut(&mut Settings)) -> Result<Settings, String>;
}

/// One time with no app connected, and its watches. Over, it stays over: a task of its own that still reads finds no
/// workbench, tells nobody and ends.
struct Shift {
    watches: Watches,
    over: AtomicBool,
}

/// What the watch tells a client that follows it.
#[derive(Clone)]
pub(crate) enum Told {
    /// The session has another state on the [`Board`].
    Changed(String),
    News(Arc<Heard>),
}

/// Something new on one of a session's pull requests.
pub(crate) struct Heard {
    pub session: String,
    pub status: PullRequestStatus,
    pub news: News,
    pub agent_told: bool,
}

/// The last state of each session the watch read, kept from one [`Shift`] to the next.
pub(crate) struct Board {
    last: Mutex<HashMap<String, PullWatch>>,
    told: broadcast::Sender<Told>,
}

impl Board {
    fn new() -> Board {
        Board {
            last: Mutex::default(),
            told: broadcast::channel(256).0,
        }
    }

    pub fn keep(&self, state: &PullWatch) {
        let before = lock(&self.last).insert(state.thread_id.clone(), state.clone());
        if before.as_ref() != Some(state) {
            self.tell(Told::Changed(state.thread_id.clone()));
        }
    }

    pub fn tell(&self, told: Told) {
        // An error: nobody follows it.
        let _ = self.told.send(told);
    }

    pub fn follow(&self) -> broadcast::Receiver<Told> {
        self.told.subscribe()
    }

    pub fn last(&self, session: &str) -> Option<PullWatch> {
        lock(&self.last).get(session).cloned()
    }

    pub fn sessions(&self) -> Vec<String> {
        lock(&self.last).keys().cloned().collect()
    }
}

/// The service's watch.
pub(crate) struct PullRequests {
    pub board: Arc<Board>,
    shell: Mutex<Option<ServiceShell>>,
    hub: Hub,
    settings: Arc<dyn WatchSettings>,
    path: Arc<dyn Fn() -> String + Send + Sync>,
    runtime: tokio::runtime::Handle,
    /// None once the service stops.
    workbench: Mutex<Option<Workbench>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl PullRequests {
    /// Starts watching, now and each time the last app leaves. Called on the service's runtime. `path`: the `PATH`
    /// that finds `gh` and `glab`.
    pub fn start(
        workbench: Workbench,
        hub: Hub,
        settings: Arc<dyn WatchSettings>,
        path: impl Fn() -> String + Send + Sync + 'static,
    ) -> Arc<PullRequests> {
        let pulls = Arc::new(PullRequests {
            board: Arc::new(Board::new()),
            shell: Mutex::default(),
            hub: hub.clone(),
            settings,
            path: Arc::new(path),
            runtime: tokio::runtime::Handle::current(),
            workbench: Mutex::new(Some(workbench)),
        });
        let weak = Arc::downgrade(&pulls);
        let mut apps = hub.apps();
        nexus_task::spawn(async move {
            loop {
                if apps.wait_for(|apps| *apps == 0).await.is_err() {
                    return;
                }
                let Some(pulls) = weak.upgrade() else { return };
                let Some(shell) = pulls.begin() else { return };
                drop(pulls);
                let came = tokio::time::timeout(FIRST_LOOK_AFTER, apps.wait_for(|apps| *apps > 0))
                    .await
                    .is_ok();
                if !came {
                    look(&shell);
                    let _ = apps.wait_for(|apps| *apps > 0).await;
                }
                shell.shift.over.store(true, Ordering::SeqCst);
            }
        });
        pulls
    }

    /// A new shift, in place of the last one. None once the service stops.
    fn begin(&self) -> Option<ServiceShell> {
        let shell = ServiceShell {
            shift: Arc::new(Shift {
                watches: Watches::default(),
                over: AtomicBool::new(false),
            }),
            board: self.board.clone(),
            hub: self.hub.clone(),
            settings: self.settings.clone(),
            path: self.path.clone(),
            runtime: self.runtime.clone(),
            workbench: lock(&self.workbench).clone()?,
        };
        *lock(&self.shell) = Some(shell.clone());
        Some(shell)
    }

    /// The watch, while no app is connected.
    fn now(&self) -> Option<ServiceShell> {
        lock(&self.shell).clone().filter(ServiceShell::on)
    }

    /// The service signed itself in: its organization's sessions show from now on.
    pub fn look(&self) {
        if let Some(shell) = self.now() {
            look(&shell);
        }
    }

    /// What the workbench tells its apps: a turn's end, and a pull request a session saved.
    pub fn heard(&self, emit: &Emit) {
        let Some(shell) = self.now() else { return };
        match emit {
            Emit::Event(event) if matches!(event.event, WbEvent::TurnEnd { .. }) => {
                watch::turn_ended(&shell, &event.thread_id);
            }
            Emit::Thread(thread) => watch::saw_links(&shell, thread),
            _ => {}
        }
    }

    /// The answer to a pull request tool's call; None when an app connected meanwhile. Waits, so never on the runtime.
    pub fn answer(&self, thread: &str, message: &Value) -> Option<Value> {
        let shell = self.now()?;
        Some(self.runtime.block_on(watch::answer(&shell, thread, message)))
    }

    /// The person's change to the watch of one session, and its state after. None while an app that runs its own watch
    /// is connected. Writes the settings' file, so never on the runtime.
    pub fn change(&self, session: &str, change: &WatchChange) -> Option<Result<PullWatch, String>> {
        let shell = self.now()?;
        Some(match change {
            WatchChange::Person { on } => watch::set_person_watch(&shell, session, *on),
            WatchChange::StopAgent => watch::agent_off(&shell, session),
            WatchChange::TellAgent { on } => watch::set_auto(&shell, session, *on),
            WatchChange::Seen => {
                watch::seen(&shell, session);
                Ok(self.board.last(session).unwrap_or_default())
            }
        })
    }

    /// The person wrote on a pull request of the session or merged it: the watch reads it now.
    pub fn read_again(&self, session: &str) {
        if let Some(shell) = self.now() {
            watch::linked(&shell, session);
        }
    }

    /// Whether it watches a pull request an agent or the person asked for: the service stays up for it.
    pub fn armed(&self) -> bool {
        self.now().is_some_and(|shell| watch::armed(&shell))
    }

    /// The service stops: every watch ends, and the workbench is let go.
    pub fn stop(&self) {
        *lock(&self.workbench) = None;
        if let Some(shell) = lock(&self.shell).take() {
            shell.shift.over.store(true, Ordering::SeqCst);
        }
    }
}

fn look(shell: &ServiceShell) {
    shell.spawn(Box::pin(watch::watch_at_launch(shell.clone())));
}

/// The watch's [`Shell`] over the service's own workbench.
#[derive(Clone)]
struct ServiceShell {
    shift: Arc<Shift>,
    board: Arc<Board>,
    hub: Hub,
    settings: Arc<dyn WatchSettings>,
    path: Arc<dyn Fn() -> String + Send + Sync>,
    runtime: tokio::runtime::Handle,
    workbench: Workbench,
}

impl ServiceShell {
    fn on(&self) -> bool {
        !self.shift.over.load(Ordering::SeqCst) && !self.hub.app_here()
    }
}

impl Notifier for ServiceShell {
    fn looking_at(&self, _thread_id: &str) -> bool {
        false
    }

    fn show(&self, _machine: Option<&str>, _thread_id: &str, _title: &str, _body: &str) {}
}

impl Shell for ServiceShell {
    fn watches(&self) -> Option<&Watches> {
        Some(&self.shift.watches)
    }

    fn emit(&self, state: &PullWatch) {
        if self.on() {
            self.board.keep(state);
        }
    }

    fn news(&self, thread_id: &str, status: &PullRequestStatus, news: &News, agent_told: bool) {
        if self.on() {
            self.board.tell(Told::News(Arc::new(Heard {
                session: thread_id.to_owned(),
                status: status.clone(),
                news: news.clone(),
                agent_told,
            })));
        }
    }

    fn settings(&self) -> Settings {
        self.settings.load()
    }

    fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        if !self.on() {
            return Err("The Nexus app is open: it changes its own settings.".into());
        }
        let mut change = Some(change);
        self.settings.update(&mut |settings| {
            if let Some(change) = change.take() {
                change(settings);
            }
        })
    }

    /// None as soon as an app connects: every change to a session goes through it.
    fn workbench(&self) -> Option<Workbench> {
        self.on().then(|| self.workbench.clone())
    }

    fn agent_path(&self) -> String {
        (self.path)()
    }

    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send + 'static>>) {
        self.runtime.spawn_boxed(task);
    }
}

// Its stand-in `gh` is a shell script.
#[cfg(all(test, unix))]
#[path = "pull_watch_tests.rs"]
mod tests;
