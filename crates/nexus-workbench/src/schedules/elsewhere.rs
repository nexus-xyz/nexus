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
use crate::store::{OwnedSchedule, Store};

/// How long the page waits before it checks that a change held.
pub const SETTLE: Duration = Duration::from_millis(1500);

/// Who looks at the store: the organization's scope, and the fingerprint of the sign-in
/// ([`crate::session_choice::sign_in_identity`]). None: nobody is signed in.
#[derive(Debug, Clone, Copy)]
pub struct Who<'a> {
    pub scope: &'a str,
    pub sign_in: Option<&'a str>,
}

impl Who<'_> {
    /// Keeps the schedules that this person sees, by the rule of the app that owns the store.
    fn sees(self, store: &Store, schedules: impl IntoIterator<Item = OwnedSchedule>) -> Vec<Schedule> {
        let reader = store.reader();
        let viewer = reader.viewer(self.sign_in);
        schedules
            .into_iter()
            .filter(|(owner, _)| owner.scope() == self.scope && reader.sees(&viewer, owner))
            .map(|(_, schedule)| schedule)
            .collect()
    }
}

/// The schedules that `who` sees, oldest first: also the ones a newer Nexus wrote ([`super::newer`]).
pub fn list(store: &Store, who: Who) -> Result<Vec<Schedule>> {
    Ok(who.sees(store, store.listed_schedules(who.scope)?))
}

/// Schedule `id`, when `who` sees it.
fn find(store: &Store, who: Who, id: &str) -> Result<Option<Schedule>> {
    Ok(who.sees(store, store.listed_schedule(id)?).pop())
}

/// Turns it off when it is on: Ok(false) when it was off already, an error when it is gone. Only `enabled` and the
/// next run change in the stored JSON, so the fields this build does not know stay.
fn pause_once(store: &Store, who: Who, id: &str) -> Result<bool> {
    let Some(schedule) = find(store, who, id)? else {
        return Err("That schedule no longer exists.".into());
    };
    if !schedule.enabled {
        return Ok(false);
    }
    store.pause_schedule(id)?;
    Ok(true)
}

/// Turns schedule `id` off in `store`, then checks after [`SETTLE`] that it stayed off.
pub fn pause(store: &Store, who: Who, id: &str) -> Result<()> {
    pause_then(store, who, id, || std::thread::sleep(SETTLE))
}

/// [`pause`], with `wait` between the change and its check.
pub(crate) fn pause_then(store: &Store, who: Who, id: &str, wait: impl FnOnce()) -> Result<()> {
    if !pause_once(store, who, id)? {
        return Ok(());
    }
    wait();
    match pause_once(store, who, id) {
        Ok(_) => Ok(()),
        // Deleted meanwhile: it runs no more either.
        Err(_) if find(store, who, id)?.is_none() => Ok(()),
        Err(error) => Err(error),
    }
}

/// Deletes schedule `id` from `store`, then checks after [`SETTLE`] that it stayed gone.
pub fn delete(store: &Store, who: Who, id: &str) -> Result<()> {
    delete_then(store, who, id, || std::thread::sleep(SETTLE))
}

/// [`delete`], with `wait` between the change and its check.
pub(crate) fn delete_then(store: &Store, who: Who, id: &str, wait: impl FnOnce()) -> Result<()> {
    match find(store, who, id)? {
        None => return Err("That schedule no longer exists.".into()),
        Some(schedule) if schedule.moved.is_some() => return Err(super::MOVED.into()),
        Some(_) => {}
    }
    store.delete_schedule(id)?;
    wait();
    if find(store, who, id)?.is_some() {
        store.delete_schedule(id)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "elsewhere_tests.rs"]
mod tests;
