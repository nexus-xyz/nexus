//! The loop that keeps one project's cache synced while the app runs: a pass at start, after each wake signal or
//! nudge, and on a slow timer, with the wake signal reconnected while memory syncs.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use futures::{FutureExt, StreamExt};
use gpui_kit::{App, Task};
use nexus_agent_memory::project::ProjectCache;
use nexus_client::Client;
use nexus_task::SpawnBoxed;

use super::{Status, events, sync_once};

/// The pass between wake signals while memory syncs, paced down while no window has the focus.
const POLL: Duration = Duration::from_secs(60);
/// The longest wait after failed passes.
const MOST: Duration = Duration::from_secs(300);

/// Which project to sync, into which cache file.
#[derive(Clone, Debug)]
pub struct Target {
    pub project_id: String,
    pub cache: PathBuf,
}

/// A running sync. Dropping it stops it.
pub struct Engine {
    _task: Task<()>,
    nudge: UnboundedSender<()>,
}

impl Engine {
    /// Sync now: the person changed a note here.
    pub fn nudge(&self) {
        let _ = self.nudge.unbounded_send(());
    }
}

/// Start syncing `target` with the account `current_client` gives (`gateway::current_client`). `on_status` hears
/// each pass's result on the app's thread, with the cache's instance after a synced pass.
pub fn start(
    target: Target,
    current_client: fn() -> Option<Client>,
    on_status: impl Fn(Status, Option<String>, &mut App) + 'static,
    cx: &mut App,
) -> Engine {
    let (nudge, mut nudged) = unbounded::<()>();
    let waker = nudge.clone();
    let task = cx.spawn(async move |cx| {
        let watching = Arc::new(AtomicBool::new(false));
        let mut failures = 0u32;
        loop {
            let (status, instance) = match current_client() {
                Some(client) => {
                    let pass = once(client.clone(), target.clone());
                    let (status, instance) = crate::runtime::runtime()
                        .spawn_boxed(pass)
                        .await
                        .unwrap_or((Status::Retry, None));
                    if status == Status::Synced && !watching.swap(true, Ordering::SeqCst) {
                        watch(client, target.project_id.clone(), waker.clone(), watching.clone());
                    }
                    (status, instance)
                }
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
    Engine { _task: task, nudge }
}

/// One pass on a freshly opened cache, so a removed or replaced file is followed at once. A synced pass also gives
/// the cache's instance, which binds the sessions launched on it.
async fn once(client: Client, target: Target) -> (Status, Option<String>) {
    let mut cache = match ProjectCache::open(&target.cache) {
        Ok(cache) => cache,
        Err(error) => {
            log::warn!("project memory: the cache did not open: {}", error.kind());
            return (Status::Retry, None);
        }
    };
    match sync_once(&mut cache, &client, &target.project_id, now).await {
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

/// Watch the wake signal until it ends; each event nudges the loop. When it ends the loop is nudged too, since a
/// reconnect pulls, and the next synced pass watches again.
fn watch(client: Client, project: String, nudge: UnboundedSender<()>, watching: Arc<AtomicBool>) {
    let wake = nudge.clone();
    crate::runtime::runtime().spawn_boxed(async move {
        let ended = events::watch(client, project, move || {
            let _ = wake.unbounded_send(());
        })
        .await;
        log::debug!("project memory: the wake signal ended: {ended:?}");
        watching.store(false, Ordering::SeqCst);
        let _ = nudge.unbounded_send(());
    });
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
}
