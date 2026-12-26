//! The pull request watch (`nexus_pull_requests::watch`), run by this build while it owns the Code sessions store
//! (`services/owner.rs`). A failed check, a review that asks for
//! changes and a new conflict each show a notification (`notify.rs`). With a session's switch on, the agent is told
//! what to fix.
//!
//! The runner starts it with its workbench ([`start`]) and stops it when it goes ([`stop`]). Each watch then ends at
//! its next read, since the workbench is gone. The agent's own `watch_pull_request` tools reach it over the app's
//! socket (`app_socket.rs`).
//!
//! While the background service runs the sessions (`service.rs`), the runner starts it over the service instead
//! ([`start_over_service`]): it reads the sessions from the store, as the windows do, and settles, wakes and tells a
//! session through the service's commands.
//!
//! Either way, what changes a session's pull requests goes over the core protocol first ([`on_engine`]).
//!
//! With no app connected, the service runs the watch itself (nexus-host's `pull_watch`). It stops as soon as this build
//! connects, so the two never tell the same news.
//!
//! It watches the sessions of the person's own servers and cloud machines too (`machines/pull_sessions.rs`): this
//! computer's `gh` reads their pull requests by the repository's name, and the machine's host takes the watch's
//! changes to them.
//!
//! The windows show what it last read ([`known`]), as the Nexus app's windows keep `wb:pull`: the Workbench's pull
//! request section (`workspace/pull_card.rs`) and the sidebar's dot ([`needs_you`]). Its actions are the Nexus app's
//! `wb_pull_watch*` commands: [`read`], [`send`], [`set_auto`] and [`agent_off`].

use nexus_task::SpawnBoxed;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use nexus_desktop_core::notify::{Moment, Notifier};
use nexus_desktop_core::settings::Settings;
use nexus_pull_requests::aggregate::Aggregate;
use nexus_pull_requests::watch::{Changed, PullWatch, Shell, Watches, on_workbench};
use nexus_workbench::Workbench;
use nexus_workbench::event::ThreadSummary;
use nexus_workbench::pushed_branches::Pushed;
use serde_json::{Value, json};

use crate::code_run::local_workspace::LocalWorkspace;
use crate::code_run::session_logs::SessionLogs;
use crate::notify::GpuiNotifier;

/// How long after the runner starts the first look at the sessions waits: the workbench ends the sessions the last run
/// left open first (the Nexus app's 15 seconds).
const FIRST_LOOK_AFTER: Duration = Duration::from_secs(15);

/// The background service that runs the sessions: `nexus_pull_requests`'s.
pub use nexus_pull_requests::over_service::OverService as Service;

struct Known {
    watch: PullWatch,
    summary: Option<Arc<nexus_pull_requests::summary::Summary>>,
    /// All of the session's pull requests in one mark, worked out when the watch changes, not in a frame.
    aggregate: Option<Arc<Aggregate>>,
}

struct Held {
    watches: Watches,
    /// Each session's watch as the windows last got it, and the windows to tell when one changes.
    known: Mutex<HashMap<String, Known>>,
    listeners: Mutex<Vec<UnboundedSender<()>>>,
    workbench: RwLock<Option<Workbench>>,
    service: RwLock<Option<Service>>,
    /// This computer's engine, which takes the changes over the core protocol.
    engine: RwLock<Option<Arc<SessionLogs>>>,
    runtime: RwLock<Option<tokio::runtime::Handle>>,
}

fn held() -> &'static Held {
    static HELD: OnceLock<Held> = OnceLock::new();
    HELD.get_or_init(|| Held {
        watches: Watches::default(),
        known: Mutex::default(),
        listeners: Mutex::default(),
        workbench: RwLock::new(None),
        service: RwLock::new(None),
        engine: RwLock::new(None),
        runtime: RwLock::new(None),
    })
}

fn service() -> Option<Service> {
    held().service.read().ok()?.clone()
}

/// Session `thread` of this computer, on its engine.
fn engine(thread: &str) -> Option<LocalWorkspace> {
    let logs = held().engine.read().ok()?.clone()?;
    let runtime = held().runtime.read().ok()?.clone()?;
    Some(LocalWorkspace::new(logs, runtime, thread))
}

/// `call` on `engine`, or `older` when there is none or it did not do it.
pub(crate) fn on_engine(
    engine: Option<LocalWorkspace>,
    call: &'static str,
    args: Value,
    older: impl FnOnce() -> Changed + Send + 'static,
) -> Changed {
    Box::pin(async move {
        if let Some(engine) = engine
            && let Some(done) = engine.change::<Value>(call, args).await
        {
            return done.map(drop);
        }
        older().await
    })
}

impl GpuiShell {
    /// Whether the watch runs: this build owns the store, or its background service does.
    pub fn running() -> bool {
        held().workbench.read().is_ok_and(|workbench| workbench.is_some()) || service().is_some()
    }
}

/// The watch's [`Shell`] over this build: the runner's workbench and runtime, the Nexus app's `settings.json`, and
/// [`GpuiNotifier`].
#[derive(Clone, Copy, Default)]
pub struct GpuiShell;

impl Notifier for GpuiShell {
    fn looking_at(&self, thread_id: &str) -> bool {
        GpuiNotifier.looking_at(thread_id)
    }

    fn show(&self, machine: Option<&str>, thread_id: &str, title: &str, body: &str) {
        self.show_as(Moment::PullRequest { taken: false }, machine, thread_id, title, body);
    }

    fn show_as(&self, moment: Moment, machine: Option<&str>, thread_id: &str, title: &str, body: &str) {
        // A click opens the session's pull request page.
        crate::notify::show_pull(moment, machine, thread_id, title, body);
    }
}

impl Shell for GpuiShell {
    fn watches(&self) -> Option<&Watches> {
        Some(&held().watches)
    }

    /// The pull request page reads again when the watch read the pull request ([`watch_read`]).
    /// The windows keep it ([`known`]), and draw again.
    fn emit(&self, state: &PullWatch) {
        watched(&state.thread_id, state.read_at);
        put(state.clone());
    }

    fn settings(&self) -> Settings {
        crate::desktop_settings::load()
    }

    /// The sessions' automatic wakes, written only while this build owns the store (`desktop_settings::update`).
    fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        crate::desktop_settings::update(|settings| {
            change(settings);
            Ok(())
        })
        .map(|(settings, ())| settings)
    }

    fn workbench(&self) -> Option<Workbench> {
        held().workbench.read().ok()?.clone()
    }

    /// This computer's sessions, and the servers' and cloud machines' (`machines/pull_sessions.rs`).
    fn threads(&self) -> Option<Vec<ThreadSummary>> {
        let mut threads = match service() {
            Some(service) => service.threads().ok(),
            None => self.workbench()?.threads().ok(),
        }?;
        threads.extend(crate::machines::get().machine_sessions());
        Some(threads)
    }

    fn folder(&self, thread_id: &str) -> Result<std::path::PathBuf, String> {
        match service() {
            Some(service) => service.folder(thread_id),
            None => self.workbench().ok_or("The workbench is not open.")?.folder(thread_id),
        }
    }

    /// A machine session's repository: the watch reads its pull request by name, with this computer's `gh`.
    fn repository(&self, thread_id: &str) -> Option<nexus_pull_requests::remote::Repository> {
        crate::machines::get()
            .machine_session(thread_id)
            .map(|(_, _, repository)| repository)
    }

    fn settle_merged(&self, thread_id: &str, number: u64, archive: bool) -> Changed {
        let args = json!({ "threadId": thread_id, "number": number, "archive": archive });
        if let Some(machine) = server_of(thread_id) {
            return crate::machines::get().pull_change(&machine, "wb_settle_merged", args);
        }
        let (shell, thread) = (*self, thread_id.to_owned());
        on_engine(engine(thread_id), "wb_settle_merged", args, move || match service() {
            Some(service) => service.settle_merged(&thread, number, archive),
            None => on_workbench::settle_merged(shell.workbench(), &thread, number, archive),
        })
    }

    fn wake(&self, thread_id: &str) -> Changed {
        let machines = crate::machines::get();
        if let Some((machine, thread, _)) = machines.machine_session(thread_id) {
            return machines.pull_wake(&machine, &thread);
        }
        match service() {
            Some(service) => service.wake(thread_id),
            None => on_workbench::wake(self.workbench(), thread_id),
        }
    }

    fn check_failed(&self, thread_id: &str, name: &str, url: Option<&str>) -> Changed {
        if let Some(machine) = server_of(thread_id) {
            // Only the person's hooks want it, and a machine has none: they run here (`machines/hooks.rs`).
            crate::machines::get().check_failed(&machine, thread_id, name, url);
            return Box::pin(async { Ok(()) });
        }
        match service() {
            Some(service) => service.check_failed(thread_id, name, url),
            None => on_workbench::check_failed(self.workbench(), thread_id, name, url),
        }
    }

    fn link_pull_request(&self, thread_id: &str, url: &str) -> Changed {
        let args = json!({ "threadId": thread_id, "url": url });
        if let Some(machine) = server_of(thread_id) {
            return crate::machines::get().pull_change(&machine, "wb_link_pull_request", args);
        }
        let (shell, thread, url) = (*self, thread_id.to_owned(), url.to_owned());
        on_engine(engine(thread_id), "wb_link_pull_request", args, move || {
            match service() {
                Some(service) => service.link_pull_request(&thread, &url),
                None => on_workbench::link_pull_request(shell.workbench(), &thread, &url),
            }
        })
    }

    fn attach_pull_requests(&self, thread_id: &str, urls: &[String]) -> Changed {
        let args = json!({ "threadId": thread_id, "urls": urls });
        if let Some(machine) = server_of(thread_id) {
            return crate::machines::get().pull_change(&machine, "wb_attach_pull_requests", args);
        }
        let (shell, thread, urls) = (*self, thread_id.to_owned(), urls.to_vec());
        on_engine(
            engine(thread_id),
            "wb_attach_pull_requests",
            args,
            move || match service() {
                Some(service) => service.attach_pull_requests(&thread, &urls),
                None => on_workbench::attach_pull_requests(shell.workbench(), &thread, &urls),
            },
        )
    }

    fn detach_pull_requests(&self, thread_id: &str, urls: &[String]) -> Changed {
        let args = json!({ "threadId": thread_id, "urls": urls });
        if let Some(machine) = server_of(thread_id) {
            return crate::machines::get().pull_change(&machine, "wb_detach_pull_requests", args);
        }
        let (shell, thread, urls) = (*self, thread_id.to_owned(), urls.to_vec());
        on_engine(
            engine(thread_id),
            "wb_detach_pull_requests",
            args,
            move || match service() {
                Some(service) => service.detach_pull_requests(&thread, &urls),
                None => on_workbench::detach_pull_requests(shell.workbench(), &thread, &urls),
            },
        )
    }

    fn queue(&self, thread_id: &str, text: &str) -> Changed {
        if let Some(machine) = server_of(thread_id) {
            let args = json!({ "threadId": thread_id, "text": text, "images": [] });
            return crate::machines::get().pull_change(&machine, "wb_send", args);
        }
        match service() {
            Some(service) => service.queue(thread_id, text),
            None => on_workbench::queue(self.workbench(), thread_id, text),
        }
    }

    /// This app sends the news of its own watch and nobody else does, so no key is needed.
    fn queue_once(&self, thread_id: &str, text: &str, _key: &str) -> Changed {
        self.queue(thread_id, text)
    }

    /// A machine session's branches are read on its machine (`wb_pushed_branches`), which a sleeping cloud machine
    /// does not wake for (`machines/pull_sessions.rs`).
    fn pushed_branches(&self, thread_id: &str) -> nexus_pull_requests::watch::Branches {
        let machines = crate::machines::get();
        if let Some((machine, thread, _)) = machines.machine_session(thread_id) {
            return machines.pushed_branches(&machine, &thread.id);
        }
        let (shell, thread) = (*self, thread_id.to_owned());
        Box::pin(async move {
            if let Some(engine) = engine(&thread)
                && let Some(pushed) = engine.read("wb_pushed_branches", json!({})).await
            {
                return Pushed::pairs(pushed);
            }
            let read = match service() {
                Some(service) => service.pushed_branches(&thread),
                None => shell
                    .workbench()
                    .ok_or_else(|| "The workbench is not open.".to_string())
                    .and_then(|workbench| workbench.pushed_branches(&thread)),
            };
            read.unwrap_or_default()
        })
    }

    fn agent_path(&self) -> String {
        crate::code_run::agent_env().remove("PATH").unwrap_or_default()
    }

    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send + 'static>>) {
        if let Some(runtime) = held().runtime.read().ok().and_then(|runtime| runtime.clone()) {
            runtime.spawn_boxed(task);
        }
    }
}

/// The server or cloud machine that holds session `thread_id`; None for this computer's sessions.
fn server_of(thread_id: &str) -> Option<String> {
    crate::machines::get()
        .machine_session(thread_id)
        .map(|(machine, _, _)| machine)
}

/// The runner took the store: watch its sessions, and look at the likely ones after [`FIRST_LOOK_AFTER`].
pub(crate) fn start(workbench: Workbench, engine: Arc<SessionLogs>, runtime: &tokio::runtime::Handle) {
    if let Ok(mut held) = held().workbench.write() {
        *held = Some(workbench);
    }
    look_at_launch(engine, runtime);
}

/// The runner reached the background service that holds the store: watch its sessions through it.
pub(crate) fn start_over_service(service: Service, engine: Arc<SessionLogs>, runtime: &tokio::runtime::Handle) {
    if let Ok(mut held) = held().service.write() {
        *held = Some(service);
    }
    look_at_launch(engine, runtime);
}

fn look_at_launch(engine: Arc<SessionLogs>, runtime: &tokio::runtime::Handle) {
    if let Ok(mut held) = held().engine.write() {
        *held = Some(engine);
    }
    if let Ok(mut held) = held().runtime.write() {
        *held = Some(runtime.clone());
    }
    runtime.spawn_boxed(async {
        tokio::time::sleep(FIRST_LOOK_AFTER).await;
        nexus_pull_requests::watch::watch_at_launch(GpuiShell).await;
    });
}

/// The runner let the store, or the service, go: each watch ends at its next read.
pub fn stop() {
    if let Ok(mut held) = held().workbench.write() {
        *held = None;
    }
    if let Ok(mut held) = held().service.write() {
        *held = None;
    }
    if let Ok(mut held) = held().engine.write() {
        *held = None;
    }
}

/// A turn of a session on this computer ended: the agent may have pushed, or opened a pull request.
pub fn turn_ended(thread_id: &str) {
    if GpuiShell::running() {
        nexus_pull_requests::watch::turn_ended(&GpuiShell, thread_id);
    }
}

/// A session's summary changed: the watch reads a pull request its agent just opened
/// (`nexus_pull_requests::watch::saw_links`).
pub fn saw_links(thread: &ThreadSummary) {
    if GpuiShell::running() {
        nexus_pull_requests::watch::saw_links(&GpuiShell, thread);
    }
}

/// When the watch last read each session's pull request: the page reads again when it moves, as the Nexus app's page
/// does on `wb:pull`.
fn reads() -> &'static Mutex<HashMap<String, i64>> {
    static READS: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();
    READS.get_or_init(Mutex::default)
}

/// The watch read a session's pull request (`emit`).
fn watched(thread_id: &str, read_at: Option<i64>) {
    if let (Some(at), Ok(mut reads)) = (read_at, reads().lock()) {
        reads.insert(thread_id.to_string(), at);
    }
}

/// When the watch last read the session's pull request.
pub fn watch_read(thread_id: &str) -> Option<i64> {
    reads().lock().ok()?.get(thread_id).copied()
}

/// The person looks at the session: its "Needs you" is read.
pub fn seen(thread_id: &str) {
    nexus_pull_requests::watch::seen(&GpuiShell, thread_id);
}

/// Keeps a session's watch for the windows, and tells them when it changed (the Nexus app's `putWatch`). Whether it
/// changed.
fn put(watch: PullWatch) -> bool {
    let summary = watch
        .status
        .as_ref()
        .map(|pull| Arc::new(nexus_pull_requests::summary::Summary::of(pull)));
    let aggregate = Aggregate::of(&nexus_pull_requests::chip::session_pulls(&watch)).map(Arc::new);
    let changed = held().known.lock().is_ok_and(|mut known| {
        if known.get(&watch.thread_id).is_some_and(|known| known.watch == watch) {
            return false;
        }
        known.insert(
            watch.thread_id.clone(),
            Known {
                watch,
                summary,
                aggregate,
            },
        );
        true
    });
    if changed && let Ok(mut listeners) = held().listeners.lock() {
        listeners.retain(|listener| listener.unbounded_send(()).is_ok());
    }
    changed
}

/// A signal each time a session's watch changes; a window draws again on it.
pub fn subscribe() -> UnboundedReceiver<()> {
    let (tx, rx) = unbounded();
    if let Ok(mut listeners) = held().listeners.lock() {
        listeners.push(tx);
    }
    rx
}

/// The session's watch as the windows last got it; None before the watch read its pull request.
pub fn known(thread_id: &str) -> Option<PullWatch> {
    held()
        .known
        .lock()
        .ok()?
        .get(thread_id)
        .map(|known| known.watch.clone())
}

/// The watch and its pre-parsed hover summary from the same update.
pub fn summary(thread_id: &str) -> Option<(PullWatch, Arc<nexus_pull_requests::summary::Summary>)> {
    let known = held().known.lock().ok()?;
    let known = known.get(thread_id)?;
    Some((known.watch.clone(), known.summary.clone()?))
}

/// All of the session's pull requests in one mark (`nexus_pull_requests::aggregate`); None before the watch read one.
pub fn aggregate(thread_id: &str) -> Option<Arc<Aggregate>> {
    held().known.lock().ok()?.get(thread_id)?.aggregate.clone()
}

/// Whether the session's pull request needs the person: a failed check, a review that asks for changes or a conflict
/// since they last looked. The sidebar fills the session's dot for it.
pub fn needs_you(thread_id: &str) -> bool {
    held()
        .known
        .lock()
        .is_ok_and(|known| known.get(thread_id).is_some_and(|known| known.watch.needs_you))
}

const NOT_RUNNING: &str = "The pull request watch runs while this app runs the sessions.";

/// Runs `work` on the watch's runtime, where `gh` and the workbench run: it may be awaited anywhere.
async fn on_runtime<T: Send + 'static>(
    work: impl Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    let runtime = held()
        .runtime
        .read()
        .ok()
        .and_then(|runtime| runtime.clone())
        .filter(|_| GpuiShell::running())
        .ok_or(NOT_RUNNING)?;
    runtime.spawn_boxed(work).await.map_err(|error| error.to_string())?
}

/// The session's pull request: the watch's last read, or a read now (`wb_pull_watch`).
pub async fn read(thread_id: String) -> Result<PullWatch, String> {
    let watch = on_runtime(async move { nexus_pull_requests::watch::pull_watch(&GpuiShell, &thread_id).await }).await?;
    put(watch.clone());
    Ok(watch)
}

/// "Send to agent": queues the agent the message, whether or not its switch is on (`wb_pull_watch_send`).
pub async fn send(thread_id: String) -> Result<PullWatch, String> {
    let watch = on_runtime(async move {
        let text = nexus_pull_requests::watch::message_to_send(&GpuiShell, &thread_id)?;
        GpuiShell.queue(&thread_id, &text).await?;
        Ok(nexus_pull_requests::watch::sent(&GpuiShell, &thread_id))
    })
    .await?;
    put(watch.clone());
    Ok(watch)
}

/// The session's switch: send the agent the message on its own (`wb_pull_watch_auto`).
pub fn set_auto(thread_id: &str, on: bool) -> Result<PullWatch, String> {
    if !GpuiShell::running() {
        return Err(NOT_RUNNING.into());
    }
    let watch = nexus_pull_requests::watch::set_auto(&GpuiShell, thread_id, on)?;
    put(watch.clone());
    Ok(watch)
}

/// The person's "Watch this one": the session's pull request is watched though "Watch pull requests" is off.
pub fn set_person_watch(thread_id: &str, on: bool) -> Result<PullWatch, String> {
    if !GpuiShell::running() {
        return Err(NOT_RUNNING.into());
    }
    let watch = nexus_pull_requests::watch::set_person_watch(&GpuiShell, thread_id, on)?;
    put(watch.clone());
    Ok(watch)
}

/// "Watch pull requests" was saved: the watches follow it now, not at their next read.
pub fn settings_changed() {
    if GpuiShell::running() {
        nexus_pull_requests::watch::settings_changed(&GpuiShell);
    }
}

/// The person turns off the watch the session's agent armed (`wb_pull_watch_agent_off`).
pub fn agent_off(thread_id: &str) -> Result<PullWatch, String> {
    if !GpuiShell::running() {
        return Err(NOT_RUNNING.into());
    }
    let watch = nexus_pull_requests::watch::agent_off(&GpuiShell, thread_id)?;
    put(watch.clone());
    Ok(watch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watch_keeps_when_it_last_read_a_pull_request_for_the_page() {
        assert_eq!(watch_read("t-watch-read"), None);
        watched("t-watch-read", None);
        assert_eq!(watch_read("t-watch-read"), None, "a read with no time keeps nothing");
        watched("t-watch-read", Some(1_700));
        watched("t-watch-read", Some(1_800));
        assert_eq!(watch_read("t-watch-read"), Some(1_800));
        assert_eq!(
            crate::pull_page::watch_read("t-watch-read"),
            Some(1_800),
            "the page reads the same time"
        );
        watched("t-watch-read", None);
        assert_eq!(
            watch_read("t-watch-read"),
            Some(1_800),
            "a read with no time keeps the last one"
        );
    }

    #[test]
    fn the_watch_keeps_its_pull_requests_in_one_mark() {
        use nexus_pull_requests::badge::Badge;
        let pull = |number: u64, state: &str| {
            nexus_pull_requests::pull_request::parse(json!({
                "number": number, "title": "Sample", "state": state, "isDraft": false,
                "url": format!("https://github.com/example/repo/pull/{number}"), "mergeable": "MERGEABLE"
            }))
            .unwrap()
        };
        assert!(aggregate("pr-watch-aggregate").is_none());
        put(PullWatch {
            thread_id: "pr-watch-aggregate".into(),
            status: Some(pull(3, "MERGED")),
            pulls: vec![pull(3, "MERGED"), pull(2, "OPEN")],
            ..PullWatch::default()
        });
        let all = aggregate("pr-watch-aggregate").unwrap();
        assert_eq!(all.badge, Badge::Open, "one still open: not merged");
        assert_eq!(all.count().as_deref(), Some("1/2"));
    }

    #[test]
    fn the_windows_hear_of_a_watch_only_when_it_changed() {
        let mut changes = subscribe();
        let watch = PullWatch {
            thread_id: "pr-watch-known".into(),
            needs_you: true,
            ..PullWatch::default()
        };
        assert!(put(watch.clone()));
        assert_eq!(known("pr-watch-known").as_ref(), Some(&watch));
        assert!(needs_you("pr-watch-known"));
        assert!(!needs_you("pr-watch-unknown"));
        assert!(changes.try_recv().is_ok());
        // The same watch again is nothing new.
        assert!(!put(watch.clone()));
        assert!(put(PullWatch {
            needs_you: false,
            ..watch
        }));
        assert!(!needs_you("pr-watch-known"));
    }
}
