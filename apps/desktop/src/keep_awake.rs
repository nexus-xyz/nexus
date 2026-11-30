//! One OS inhibitor for the app, independent of windows, focus and the selected organization.
//! Each activity that holds the computer awake ([`awake::Hold`]) is read here: turns, background tasks, owed parent
//! turns, linked sessions and wake-ups. Settings › Keep awake chooses which count and for how long ([`gate`]). An
//! unknown service state never declares work finished.

use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use nexus_desktop_core::keep_awake::KeepAwake;
use nexus_desktop_core::settings::Settings;
use nexus_remote::engine::Engine;
use nexus_workbench::awake::{self, Activity, Hold};
use nexus_workbench::event::ThreadSummary;

mod gate;
pub(crate) use gate::Kept;

const POLL: Duration = Duration::from_secs(2);
const GRACE: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_secs(30);

static WORKER: OnceLock<mpsc::Sender<Command>> = OnceLock::new();
static STATUS: Mutex<Status> = Mutex::new(Status {
    on: false,
    kept: Vec::new(),
    error: None,
});
static REQUESTS: AtomicUsize = AtomicUsize::new(0);

enum Command {
    Check,
    Configure(bool, KeepAwake),
    Runner(Engine),
    Sleep,
    Quit,
}

/// What the worker last decided, for Settings › Keep awake and the sidebar.
#[derive(Debug, Clone, Default)]
pub(crate) struct Status {
    /// The master switch is on.
    pub on: bool,
    /// The holds that keep the computer awake now: empty while it may sleep.
    pub kept: Vec<Kept>,
    /// Why the operating system refused the last time.
    pub error: Option<String>,
}

pub(crate) fn status() -> Status {
    STATUS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Let it sleep: what holds the computer now holds it no more. New work holds again.
pub(crate) fn let_it_sleep() {
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(Command::Sleep);
    }
}

/// A chat or agent API request, including queued startup. Cancellation drops it with its future.
pub struct Request;

impl Request {
    pub fn start() -> Self {
        REQUESTS.fetch_add(1, Ordering::SeqCst);
        wake();
        Self
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        REQUESTS.fetch_sub(1, Ordering::SeqCst);
        wake();
    }
}

fn wake() {
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(Command::Check);
    }
}

pub fn configure(settings: &Settings) {
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(Command::Configure(
            settings.keeps_awake(),
            settings.keep_awake_options(),
        ));
    }
}

pub fn runner(engine: Engine) {
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(Command::Runner(engine));
    }
}

/// Why the operating system refused to keep the computer awake, for the page; None while nothing went wrong.
pub fn problem() -> Option<String> {
    status()
        .error
        .map(|error| format!("Could not keep this computer awake: {error}. Retrying automatically."))
}

pub fn start(cx: &mut crate::gpui::App) {
    let (tx, rx) = mpsc::channel();
    if WORKER.set(tx).is_err() {
        return;
    }
    let settings = crate::desktop_settings::load();
    let (enabled, options) = (settings.keeps_awake(), settings.keep_awake_options());
    // Keep creation and destruction on this thread: Windows execution state belongs to its calling thread.
    std::thread::Builder::new()
        .name("nexus-keep-awake".into())
        .spawn(move || run(rx, enabled, options))
        .expect("the keep-awake worker starts");
    cx.on_app_quit(|_| {
        if let Some(worker) = WORKER.get() {
            let _ = worker.send(Command::Quit);
        }
        async {}
    })
    .detach();
}

/// A server session's holds: a turn, an approval, anything its agent left running (background sub-agents and commands,
/// an owed turn), linked sessions it waits on, and a wake-up it set.
pub(crate) fn summary_holds(summary: &ThreadSummary) -> Vec<Hold> {
    awake::of_summary(summary, nexus_workbench::now_ms(), awake::default_grace())
}

/// Work no session owns, or work whose kind an older service does not say.
fn unattributed(title: &str) -> Hold {
    Hold {
        thread: String::new(),
        session: String::new(),
        activity: Activity::Turn,
        title: title.into(),
        since: None,
        until: None,
    }
}

/// The background service's holds. Older services send only activeWork, and older still only their running sessions:
/// they still give a conservative answer.
fn service_holds(value: &serde_json::Value) -> Option<Vec<Hold>> {
    if let Some(holds) = value.get("holds").cloned() {
        return serde_json::from_value(holds).ok();
    }
    let active = value
        .get("activeWork")
        .and_then(serde_json::Value::as_bool)
        .or_else(|| {
            value
                .get("sessions")
                .and_then(serde_json::Value::as_array)
                .map(|sessions| !sessions.is_empty())
        })?;
    Some(if active {
        vec![unattributed("Agents are working")]
    } else {
        Vec::new()
    })
}

/// Everything that holds the computer awake now, before Settings › Keep awake. None: the background service did not
/// answer, and nothing else holds.
fn holds(engine: Option<&Engine>) -> Option<Vec<gate::Read>> {
    let remote = |hold| gate::Read { hold, remote: true };
    let here = |hold| gate::Read { hold, remote: false };
    let mut holds: Vec<gate::Read> = crate::machines::get().holds().into_iter().map(remote).collect();
    if REQUESTS.load(Ordering::SeqCst) > 0 {
        holds.push(here(unattributed("A chat request")));
    }
    let Some(engine) = engine else { return Some(holds) };
    let Some(remote) = engine.remote() else {
        holds.extend(engine.workbench().holds().into_iter().map(here));
        return Some(holds);
    };
    let service = crate::code_run::runtime().block_on(async {
        tokio::time::timeout(
            Duration::from_secs(3),
            remote.call("host_status", serde_json::Value::Null),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .as_ref()
        .and_then(service_holds)
    });
    match service {
        Some(service) => holds.extend(service.into_iter().map(here)),
        // Unknown: work seen elsewhere still holds, and an unknown state never declares work finished.
        None if holds.is_empty() => return None,
        None => {}
    }
    Some(holds)
}

fn run(rx: mpsc::Receiver<Command>, mut enabled: bool, mut options: KeepAwake) {
    let mut engine = None;
    let mut controller = Controller::default();
    let mut gate = gate::Gate::default();
    let mut kept: Vec<Kept> = Vec::new();
    loop {
        let command = rx.recv_timeout(POLL);
        match command {
            Ok(Command::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Command::Check) => {}
            Ok(Command::Configure(on, next)) => {
                // The display choice is part of the inhibitor: take a new one with it.
                if next.display != options.display {
                    controller.guard = None;
                }
                (enabled, options) = (on, next);
            }
            Ok(Command::Runner(runner)) => engine = Some(runner),
            Ok(Command::Sleep) => gate.sleep(&kept),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let busy = if enabled {
            holds(engine.as_ref()).map(|reads| {
                kept = gate.apply(reads, &options, nexus_workbench::now_ms());
                !kept.is_empty()
            })
        } else {
            kept.clear();
            Some(false)
        };
        let display = options.display;
        let result = controller.update(Instant::now(), enabled, busy, || NativeGuard::acquire(display));
        let mut status = STATUS.lock().unwrap_or_else(|p| p.into_inner());
        status.on = enabled;
        status.kept = if controller.guard.is_some() {
            kept.clone()
        } else {
            Vec::new()
        };
        if let Err(error) = result {
            log::warn!("keep awake: {error}");
            status.error = Some(error);
        } else if controller.guard.is_some() || !enabled || busy == Some(false) {
            status.error = None;
        }
    }
    // Dropping the controller releases the OS inhibitor on the thread that acquired it.
}

/// keepawake's Linux destructor unwraps the D-Bus release. A desktop bus restart must not kill our worker.
struct NativeGuard(Option<keepawake::KeepAwake>);

impl NativeGuard {
    fn acquire(display: bool) -> Result<Self, String> {
        std::panic::catch_unwind(|| {
            keepawake::Builder::default()
                .display(display)
                .idle(true)
                .app_name("Nexus")
                .app_reverse_domain("xyz.nexus.desktop")
                .reason("Agents are working in Nexus")
                .create()
                .map(|guard| Self(Some(guard)))
                .map_err(|error| error.to_string())
        })
        .unwrap_or_else(|_| Err("The operating system's inhibition service failed".into()))
    }
}

impl Drop for NativeGuard {
    fn drop(&mut self) {
        if let Some(guard) = self.0.take() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(guard)));
        }
    }
}

struct Controller<G> {
    guard: Option<G>,
    idle_since: Option<Instant>,
    retry_at: Option<Instant>,
}

impl<G> Default for Controller<G> {
    fn default() -> Self {
        Self {
            guard: None,
            idle_since: None,
            retry_at: None,
        }
    }
}

impl<G> Controller<G> {
    fn update(
        &mut self,
        now: Instant,
        enabled: bool,
        busy: Option<bool>,
        acquire: impl FnOnce() -> Result<G, String>,
    ) -> Result<(), String> {
        if !enabled {
            self.guard = None;
            self.idle_since = None;
            self.retry_at = None;
            return Ok(());
        }
        match busy {
            None => {
                // No confirmed idle period spans a disconnect.
                self.idle_since = None;
                return Ok(());
            }
            Some(false) => {
                if now.duration_since(*self.idle_since.get_or_insert(now)) >= GRACE {
                    self.guard = None;
                    self.retry_at = None;
                }
                return Ok(());
            }
            Some(true) => self.idle_since = None,
        }
        if self.guard.is_none() && self.retry_at.is_none_or(|retry| now >= retry) {
            match acquire() {
                Ok(guard) => {
                    self.guard = Some(guard);
                    self.retry_at = None;
                }
                Err(error) => {
                    self.retry_at = Some(now + RETRY);
                    return Err(error);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct Guard(Arc<AtomicUsize>);
    impl Drop for Guard {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn overlapping_work_disconnect_and_parent_handoff_keep_one_guard() {
        let count = Arc::new(AtomicUsize::new(0));
        let acquire = || {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(Guard(count.clone()))
        };
        let mut controller = Controller::default();
        let now = Instant::now();
        for (seconds, busy) in [
            (0, Some(true)),
            (1, Some(true)),
            (2, Some(false)),
            (4, Some(true)),
            (5, None),
        ] {
            controller
                .update(now + Duration::from_secs(seconds), true, busy, acquire)
                .unwrap();
            assert_eq!(count.load(Ordering::SeqCst), 1);
        }
        controller
            .update(now + Duration::from_secs(30), true, Some(false), acquire)
            .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 1);
        controller
            .update(now + Duration::from_secs(35), true, Some(false), acquire)
            .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
        controller
            .update(now + Duration::from_secs(36), true, Some(true), acquire)
            .unwrap();
        controller
            .update(now + Duration::from_secs(36), false, None, acquire)
            .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn failed_acquisition_retries_and_quit_releases() {
        let mut controller = Controller::<()>::default();
        let now = Instant::now();
        assert!(
            controller
                .update(now, true, Some(true), || Err("unavailable".into()))
                .is_err()
        );
        controller
            .update(now + POLL, true, Some(true), || panic!("must back off"))
            .unwrap();
        controller.update(now + RETRY, true, Some(true), || Ok(())).unwrap();
        assert!(controller.guard.is_some());
        let count = Arc::new(AtomicUsize::new(1));
        let controller = Controller {
            guard: Some(Guard(count.clone())),
            idle_since: None,
            retry_at: None,
        };
        drop(controller);
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn idle_parent_background_tasks_hidden_children_and_wake_ups_count_as_work() {
        use nexus_workbench::event::{ThreadStatus, Wake};
        use serde_json::json;
        let active = |summary: &ThreadSummary| !summary_holds(summary).is_empty();
        let mut summary: ThreadSummary = serde_json::from_value(json!({
            "id": "child", "projectId": "project", "title": "child", "agent": "claude", "model": null,
            "permissionMode": "default", "via": "nexus", "status": "idle", "costUsd": 0.0,
            "nexusSessions": [], "contextTokens": null, "contextWindow": null,
            "createdAt": 0, "updatedAt": 0, "archived": false
        }))
        .unwrap();
        assert!(!active(&summary));
        summary.in_background = true;
        assert!(active(&summary));
        summary.in_background = false;
        summary.waits_on.push("hidden-child".into());
        assert!(active(&summary));
        summary.waits_on.clear();
        // A server session whose only work is a background command keeps the computer awake.
        summary.background = vec![nexus_workbench::event::BackgroundWork {
            kind: nexus_workbench::event::BackgroundKind::Shell,
            title: "cargo test".into(),
            started_at: None,
        }];
        assert!(active(&summary));
        summary.background.clear();
        // So does an idle session waiting on the wake-up its agent set, until its grace past its time.
        let now = nexus_workbench::now_ms();
        summary.wake = Some(Wake {
            at: now + 600_000,
            set_at: now,
            reason: "watching CI run".into(),
        });
        assert_eq!(
            summary_holds(&summary)
                .iter()
                .map(|hold| hold.activity)
                .collect::<Vec<_>>(),
            vec![Activity::Wakeup]
        );
        summary.wake = Some(Wake {
            at: now - 600_000,
            set_at: now - 1_200_000,
            reason: String::new(),
        });
        assert!(!active(&summary), "a missed wake-up holds no more");
        summary.wake = None;
        summary.parent_thread_id = Some("idle-parent".into());
        summary.archived = true;
        summary.status = ThreadStatus::Running;
        assert!(active(&summary));
        summary.status = ThreadStatus::Idle;
        assert!(!active(&summary));
    }

    #[test]
    fn service_reports_its_holds_and_supports_older_hosts() {
        use serde_json::json;
        let count = |value: serde_json::Value| service_holds(&value).map(|holds| holds.len());
        assert_eq!(
            count(json!({"activeWork": true, "holds": [{"thread": "t", "activity": "wakeup", "until": 9}]})),
            Some(1)
        );
        assert_eq!(count(json!({"activeWork": false, "holds": []})), Some(0));
        // Older hosts: activeWork, then their running sessions.
        assert_eq!(count(json!({"activeWork": true, "sessions": []})), Some(1));
        assert_eq!(
            count(json!({"activeWork": false, "sessions": [{"id": "idle"}]})),
            Some(0)
        );
        assert_eq!(count(json!({"sessions": [{"id": "working"}]})), Some(1));
        assert_eq!(count(json!({"sessions": []})), Some(0));
        assert_eq!(count(json!({})), None);
    }
}
