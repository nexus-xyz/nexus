//! The loop that keeps one project's cache synced while the app runs: a pass at start, after each wake signal or
//! nudge, and on a slow timer, with the wake signal reconnected while memory syncs.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};
use gpui_kit::{App, Task};
use nexus_agent_memory::project::{Access, NextRead, ProjectCache};
use nexus_client::Client;
use nexus_task::SpawnBoxed;

use tokio::task::AbortHandle;

use super::{Call, Gateway, Reply, Status, events, sync_once};

/// The pass between wake signals while memory syncs, paced down while no window has the focus.
const POLL: Duration = Duration::from_secs(60);
/// The longest wait after failed passes.
const MOST: Duration = Duration::from_secs(300);

/// Which project to sync, into which cache file, as which sign-in.
#[derive(Clone, Debug)]
pub struct Target {
    pub project_id: String,
    pub cache: PathBuf,
    /// The sign-in the cache belongs to ([`credential`]). A pass runs, and each request goes out, only while the
    /// app's client is still this sign-in.
    pub credential: String,
}

/// A sign-in, as the engine tells one from another: its Gateway and token. Never logged or stored.
pub fn credential(client: &Client) -> String {
    use std::hash::{Hash, Hasher};
    let options = client.options();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (&options.base_url, &options.api_key).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// A running sync. Dropping it stops it, its pass and its wake signal included.
pub struct Engine {
    _task: Task<()>,
    nudge: UnboundedSender<()>,
    running: Arc<Running>,
}

/// The sync's work on the runtime, cancelled with the engine.
#[derive(Default)]
struct Running {
    pass: Mutex<Option<AbortHandle>>,
    watch: Mutex<Option<AbortHandle>>,
}

impl Running {
    fn hold(slot: &Mutex<Option<AbortHandle>>, handle: AbortHandle) {
        *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handle);
    }

    fn abort(slot: &Mutex<Option<AbortHandle>>) {
        if let Some(handle) = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            handle.abort();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        Running::abort(&self.running.pass);
        Running::abort(&self.running.watch);
    }
}

impl Engine {
    /// Sync now: the person changed a note here.
    pub fn nudge(&self) {
        let _ = self.nudge.unbounded_send(());
    }
}

/// The client `current_client` gives, while it is still `target`'s sign-in.
fn client_for(current_client: fn() -> Option<Client>, target: &Target) -> Option<Client> {
    current_client().filter(|client| credential(client) == target.credential)
}

/// Start syncing `target` with the account `current_client` gives (`gateway::current_client`). `on_status` hears
/// each pass's result on the app's thread, with the cache's instance after a synced pass. A cache that finished a sync
/// before, with access kept, is reported synced at once, so sessions use its notes while offline.
pub fn start(
    target: Target,
    current_client: fn() -> Option<Client>,
    on_status: impl Fn(Status, Option<String>, &mut App) + 'static,
    cx: &mut App,
) -> Engine {
    let (nudge, mut nudged) = unbounded::<()>();
    let waker = nudge.clone();
    let running = Arc::new(Running::default());
    let held = running.clone();
    let task = cx.spawn(async move |cx| {
        let cache = target.cache.clone();
        let restore = crate::runtime::runtime().spawn_blocking_boxed(move || restored(&cache));
        Running::hold(&held.pass, restore.abort_handle());
        if let Ok(Some(instance)) = restore.await {
            cx.update(|cx| on_status(Status::Synced, Some(instance), cx));
        }
        let watching = Arc::new(AtomicBool::new(false));
        let stream_failures = Arc::new(AtomicU32::new(0));
        let mut failures = 0u32;
        loop {
            let (status, instance) = match client_for(current_client, &target) {
                Some(client) => {
                    let gateway = Fenced {
                        client: client.clone(),
                        current_client,
                        credential: target.credential.clone(),
                    };
                    let pass = crate::runtime::runtime().spawn_boxed(once(gateway, target.clone()));
                    Running::hold(&held.pass, pass.abort_handle());
                    let (status, instance) = pass.await.unwrap_or((Status::Retry, None));
                    if status == Status::Synced && !watching.swap(true, Ordering::SeqCst) {
                        let stream = Stream {
                            project: target.project_id.clone(),
                            nudge: waker.clone(),
                            watching: watching.clone(),
                            failures: stream_failures.clone(),
                        };
                        Running::hold(&held.watch, watch(client, stream));
                    }
                    (status, instance)
                }
                // Signed out, or signed in as someone else: this cache's edits never go out under that sign-in.
                None => (Status::Retry, None),
            };
            failures = if status == Status::Retry { failures + 1 } else { 0 };
            cx.update(|cx| on_status(status, instance, cx));
            let wait = crate::wakeups::pace(next_wait(status, failures), cx);
            let timer = cx.background_executor().timer(wait).fuse();
            futures::pin_mut!(timer);
            futures::select! {
                _ = timer => {}
                _ = nudged.next() => {}
            }
        }
    });
    Engine {
        _task: task,
        nudge,
        running,
    }
}

/// `target`'s project left the app's list after its sync stopped: ask its own state route once, and remove its notes
/// only if Gateway says it is gone or unreadable for this sign-in (D118). The outbox stays.
pub fn confirm_removal(target: Target, current_client: fn() -> Option<Client>) {
    let Some(client) = client_for(current_client, &target) else {
        return;
    };
    let gateway = Fenced {
        client,
        current_client,
        credential: target.credential.clone(),
    };
    crate::runtime::runtime().spawn_boxed(async move {
        let Ok(Some(mut cache)) = ProjectCache::open_existing(&target.cache) else {
            return;
        };
        match super::confirm_removed(&mut cache, &gateway, &target.project_id).await {
            Ok(true) => log::info!("project memory: a removed project's notes left this computer"),
            Ok(false) => {}
            Err(error) => log::warn!("project memory: a removed project was not checked: {}", error.kind()),
        }
    });
}

/// The instance of a cache that finished a sync, while it keeps read access; None for a first sync.
fn restored(path: &std::path::Path) -> Option<String> {
    let cache = ProjectCache::open_existing(path).ok()??;
    let synced = matches!(cache.next_read().ok()?, NextRead::Changes(_));
    let access = cache.access().ok()? != Access::None;
    (synced && access).then(|| cache.instance().ok().flatten()).flatten()
}

/// The client, refusing each request once the app's client is another sign-in: a pass that began before a switch
/// sends nothing after it.
struct Fenced {
    client: Client,
    current_client: fn() -> Option<Client>,
    credential: String,
}

impl Gateway for Fenced {
    fn call(&self, call: Call) -> BoxFuture<'_, Result<Reply, String>> {
        let current = (self.current_client)().map(|client| credential(&client));
        if current.as_deref() != Some(self.credential.as_str()) {
            return Box::pin(async { Err("the sign-in changed".to_owned()) });
        }
        Gateway::call(&self.client, call)
    }
}

/// One pass on a freshly opened cache, so a removed or replaced file is followed at once. A synced pass also gives
/// the cache's instance, which binds the sessions launched on it.
async fn once(gateway: Fenced, target: Target) -> (Status, Option<String>) {
    let mut cache = match ProjectCache::open(&target.cache) {
        Ok(cache) => cache,
        Err(error) => {
            log::warn!("project memory: the cache did not open: {}", error.kind());
            return (Status::Retry, None);
        }
    };
    match sync_once(&mut cache, &gateway, &target.project_id, now).await {
        Ok(Status::Synced) => match cache.instance() {
            Ok(Some(instance)) => (Status::Synced, Some(instance)),
            _ => (Status::Retry, None),
        },
        Ok(status) => (status, None),
        Err(error) => {
            log::warn!("project memory: a sync pass failed: {}", error.kind());
            (Status::Retry, None)
        }
    }
}

/// A wake signal's state, shared by the watches one engine makes in turn.
struct Stream {
    project: String,
    nudge: UnboundedSender<()>,
    watching: Arc<AtomicBool>,
    /// Watches in a row that ended within [`STREAM_LIVED`].
    failures: Arc<AtomicU32>,
}

/// A watch that lasted this long was working; one that ended sooner backs off before the next.
const STREAM_LIVED: Duration = Duration::from_secs(60);

/// Watch the wake signal until it ends; each event nudges the loop. When it ends the loop is nudged too, since a
/// reconnect pulls, and the next synced pass watches again. A stream that keeps failing waits longer each time first.
fn watch(client: Client, stream: Stream) -> AbortHandle {
    let wake = stream.nudge.clone();
    let task = crate::runtime::runtime().spawn_boxed(async move {
        let began = std::time::Instant::now();
        let ended = events::watch(client, stream.project, move || {
            let _ = wake.unbounded_send(());
        })
        .await;
        log::debug!("project memory: the wake signal ended: {ended:?}");
        let failures = if began.elapsed() >= STREAM_LIVED {
            stream.failures.store(0, Ordering::SeqCst);
            0
        } else {
            stream.failures.fetch_add(1, Ordering::SeqCst) + 1
        };
        if let Some(wait) = stream_wait(failures) {
            tokio::time::sleep(wait).await;
        }
        stream.watching.store(false, Ordering::SeqCst);
        let _ = stream.nudge.unbounded_send(());
    });
    task.abort_handle()
}

/// How long to wait before watching again after `failures` short watches in a row.
fn stream_wait(failures: u32) -> Option<Duration> {
    (failures > 0).then(|| (Duration::from_secs(5) * 2u32.saturating_pow((failures - 1).min(6))).min(MOST))
}

/// How long to wait before the next pass.
fn next_wait(status: Status, failures: u32) -> Duration {
    match status {
        Status::Synced => POLL,
        Status::Off | Status::NoAccess => MOST,
        Status::NotOn => MOST * 6,
        Status::Retry => (Duration::from_secs(5) * 2u32.saturating_pow(failures.saturating_sub(1).min(6))).min(MOST),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_passes_back_off_up_to_five_minutes() {
        assert_eq!(next_wait(Status::Retry, 1), Duration::from_secs(5));
        assert_eq!(next_wait(Status::Retry, 3), Duration::from_secs(20));
        assert_eq!(next_wait(Status::Retry, 40), MOST);
    }

    #[test]
    fn a_failing_wake_signal_backs_off_on_its_own() {
        assert_eq!(stream_wait(0), None);
        assert_eq!(stream_wait(1), Some(Duration::from_secs(5)));
        assert_eq!(stream_wait(3), Some(Duration::from_secs(20)));
        assert_eq!(stream_wait(40), Some(MOST));
    }
}
