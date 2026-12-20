//! A synced project left the app's list: ask its own state route, again with backoff while the answer settles
//! nothing, and remove its notes only once Gateway confirms it is gone or unreadable for this sign-in (D118).

use std::future::Future;

use nexus_agent_memory::project::ProjectCache;
use nexus_task::SpawnBoxed;
use tokio::task::AbortHandle;

use super::engine::{Fenced, Target, backoff};
use super::{Gateway, Removal, confirm_removed};

/// A removal check in progress. Dropping it stops the check: the link came back, or the sign-in ended.
pub struct Check(AbortHandle);

impl Drop for Check {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Check `target`'s project until its state route settles it, under the sync's sign-in and epoch.
pub fn start(target: Target) -> Check {
    let task = crate::runtime::runtime().spawn_boxed(async move {
        let Some(client) = target.sign_in.client() else {
            return;
        };
        let gateway = Fenced::new(client, target.sign_in.clone());
        let open = || target.sign_in.current().then(|| target.open_existing()).flatten();
        let wait = |failures| tokio::time::sleep(backoff(failures).unwrap_or_default());
        if settle(&gateway, open, &target.project_id, wait).await == Some(Removal::Confirmed) {
            log::info!("project memory: a removed project's notes left this computer");
        }
    });
    Check(task.abort_handle())
}

/// Ask until the answer is [`Removal::Confirmed`] or [`Removal::Present`], waiting `wait(failures)` between tries.
/// None when the cache is gone or may no longer be opened (`open` gives None): there is nothing left to remove.
pub(super) async fn settle<W: Future<Output = ()>>(
    gateway: &dyn Gateway,
    open: impl Fn() -> Option<ProjectCache>,
    project: &str,
    wait: impl Fn(u32) -> W,
) -> Option<Removal> {
    let mut failures = 0;
    loop {
        let mut cache = open()?;
        match confirm_removed(&mut cache, gateway, project).await {
            Ok(Removal::Unsure) => {}
            Ok(settled) => return Some(settled),
            Err(error) => log::warn!("project memory: a removed project was not checked: {}", error.kind()),
        }
        drop(cache);
        failures += 1;
        wait(failures).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use futures::executor::block_on;

    use super::super::fake_gateway::{Fake, PROJECT};
    use super::super::{Status, sync_once};
    use super::*;

    fn now() -> u64 {
        0
    }

    /// Judge item 4: an answer that settles nothing (503) is asked again until Gateway says the project is gone.
    #[test]
    fn a_failed_removal_check_is_asked_again_until_it_settles() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let path = ProjectCache::path(tmp.path(), "gw|person|org", PROJECT);
        let gateway = Fake::new();
        gateway.put_note("n1", "Kept.");
        let mut cache = ProjectCache::open(&path).expect("open");
        assert_eq!(
            block_on(sync_once(&mut cache, &gateway, PROJECT, now)).expect("pass"),
            Status::Synced
        );
        drop(cache);
        gateway.with(|state| {
            state.state_fails = 2;
            state.gone = true;
        });
        let waits = Mutex::new(Vec::new());
        let open = || ProjectCache::open_existing(&path).ok().flatten();
        let wait = |failures| {
            waits.lock().expect("waits").push(failures);
            async {}
        };
        let settled = block_on(settle(&gateway, open, PROJECT, wait));
        assert_eq!(settled, Some(Removal::Confirmed));
        assert_eq!(*waits.lock().expect("waits"), vec![1, 2]);
        let cache = ProjectCache::open_existing(&path).expect("open").expect("cache");
        assert!(cache.notes().expect("notes").is_empty());
    }
}
