//! Turn off or delete a schedule from a build that does not own the Code sessions store (Settings › Schedules while
//! the Nexus app or the background service runs the sessions). The person may always stop a schedule, so the read-only
//! page still offers Turn off and Delete.
//!
//! No call reaches the owning app, so the change is written to the shared store file. The owner reads its schedules
//! from the store at every tick ([`crate::Workbench::run_schedules`]), so it takes the change at its next minute. The
//! owner's own write may land in the same instant and put the old row back, so each change is checked again after
//! [`SETTLE`] and written once more when it did not hold.
//!
//! Only turning off and deleting are offered here: turning on, editing and Run now stay with the owner.

use std::time::Duration;

use super::Schedule;
use crate::Result;
use crate::store::Store;

/// How long the page waits before it checks that a change held.
pub const SETTLE: Duration = Duration::from_millis(1500);

/// Schedule `id` of `scope`, also one a newer Nexus wrote ([`super::newer`]).
fn find(store: &Store, scope: &str, id: &str) -> Result<Option<Schedule>> {
    Ok(store
        .listed_schedule(id)?
        .filter(|(at, _)| at == scope)
        .map(|(_, schedule)| schedule))
}

/// Turns it off when it is on: Ok(false) when it was off already, an error when it is gone. Only `enabled` and the
/// next run change in the stored JSON, so the fields this build does not know stay.
fn pause_once(store: &Store, scope: &str, id: &str) -> Result<bool> {
    let Some(schedule) = find(store, scope, id)? else {
        return Err("That schedule no longer exists.".into());
    };
    if !schedule.enabled {
        return Ok(false);
    }
    store.pause_schedule(id)?;
    Ok(true)
}

/// Turns schedule `id` of `scope` off in `store`, then checks after [`SETTLE`] that it stayed off.
pub fn pause(store: &Store, scope: &str, id: &str) -> Result<()> {
    pause_then(store, scope, id, || std::thread::sleep(SETTLE))
}

/// [`pause`], with `wait` between the change and its check.
pub(crate) fn pause_then(store: &Store, scope: &str, id: &str, wait: impl FnOnce()) -> Result<()> {
    if !pause_once(store, scope, id)? {
        return Ok(());
    }
    wait();
    match pause_once(store, scope, id) {
        Ok(_) => Ok(()),
        // Deleted meanwhile: it runs no more either.
        Err(_) if find(store, scope, id)?.is_none() => Ok(()),
        Err(error) => Err(error),
    }
}

/// Deletes schedule `id` of `scope` from `store`, then checks after [`SETTLE`] that it stayed gone.
pub fn delete(store: &Store, scope: &str, id: &str) -> Result<()> {
    delete_then(store, scope, id, || std::thread::sleep(SETTLE))
}

/// [`delete`], with `wait` between the change and its check.
pub(crate) fn delete_then(store: &Store, scope: &str, id: &str, wait: impl FnOnce()) -> Result<()> {
    match find(store, scope, id)? {
        None => return Err("That schedule no longer exists.".into()),
        Some(schedule) if schedule.moved.is_some() => return Err(super::MOVED.into()),
        Some(_) => {}
    }
    store.delete_schedule(id)?;
    wait();
    if find(store, scope, id)?.is_some() {
        store.delete_schedule(id)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "elsewhere_tests.rs"]
mod tests;
