//! For whom work goes on by itself on a person's own computer: only the person who ran it. A cut turn, a message or a
//! result that waited, "Continue at reset", a wake-up and a timed schedule all ask here before they start an agent,
//! because the agent runs on the account signed in now. For another person the work stays as it is, and waits for them
//! to come back or for somebody to press.
//!
//! Each sign-in makes a new account fingerprint, so two of them can be one person: Gateway names each sign-in once
//! ([`crate::deleted_copies`]). Until it has, work of an earlier sign-in waits too, and goes on when the name arrives
//! ([`Workbench::person_named`]).

use crate::session_scope::SessionScope;
use crate::{Result, Workbench};

/// Whether the work of session `id` does not go on by itself now. False without an account, and on a host that signs in
/// no person ([`crate::Host::signs_in_a_person`]).
pub(crate) fn waits(workbench: &Workbench, id: &str) -> bool {
    waiting(workbench, id).unwrap_or_else(|error| {
        eprintln!("nexus-workbench: {id}: {error}");
        true
    })
}

fn waiting(workbench: &Workbench, id: &str) -> Result<bool> {
    let host = &workbench.inner.host;
    if !host.signs_in_a_person() {
        return Ok(false);
    }
    let mut id = id.to_owned();
    while let Some(record) = workbench.reader().thread(&id)? {
        if SessionScope::decode(&record.scope).is_local() {
            return Ok(false);
        }
        // An organization the person switched away from goes on under its own sign-in while the host keeps it.
        if !crate::sign_ins::in_run_scope(workbench, &record.scope) {
            return Ok(true);
        }
        let Some(active) = crate::sign_ins::identity_for_scope(workbench, record.scope.scope()) else {
            return Ok(true);
        };
        if ran_by(workbench, &id, &record.scope, &active)? {
            return Ok(false);
        }
        // A subsession that never ran is work of its parent's person.
        let never_ran = workbench.reader().owner_identity(&id, &record.scope)?.is_none();
        match record.summary.parent_thread_id.filter(|_| never_ran) {
            Some(parent) => id = parent,
            None => return Ok(true),
        }
    }
    Ok(false)
}

/// Whether the person signed in as `active` is the one of session `id`'s last signed-in run in `scope`, or the person an
/// earlier version synced it for when that run says no person. One with neither is nobody's.
pub(crate) fn ran_by(workbench: &Workbench, id: &str, scope: &str, active: &str) -> Result<bool> {
    let reader = workbench.reader();
    let owner = reader.owner_identity(id, scope)?;
    if owner.as_deref() == Some(active) {
        return Ok(true);
    }
    // Only a person Gateway named on both sides counts.
    let Some(active) = reader.sign_in_person(active)?.flatten() else {
        return Ok(false);
    };
    let person = match owner {
        Some(identity) => match reader.sign_in_person(&identity)? {
            Some(person) => person,
            // An earlier version's sign-in, which Gateway can no longer name.
            None if reader.earlier_sign_in(&identity)? => reader.synced_owner(id, scope)?,
            None => None,
        },
        None => reader.synced_owner(id, scope)?,
    };
    Ok(person == Some(active))
}

/// Whether a run of a schedule that nobody presses waits: the schedule is `kept_by` another sign-in's person, or a
/// person not named yet. One saved before Nexus kept that goes by its `last_run`'s session. With neither, it runs while
/// this computer knows no second person.
pub(crate) fn schedule_waits(workbench: &Workbench, kept_by: Option<&str>, last_run: Option<&str>) -> bool {
    let host = &workbench.inner.host;
    let scope = workbench.config().scope;
    if !host.signs_in_a_person() || SessionScope::decode(&scope).is_local() {
        return false;
    }
    let answer = || -> Result<bool> {
        let Some(active) = host.session_choice_identity() else {
            return Ok(true);
        };
        let reader = workbench.reader();
        if let Some(keeper) = kept_by {
            if keeper == active {
                return Ok(false);
            }
            let named = |identity: &str| reader.sign_in_person(identity).map(Option::flatten);
            let active = named(&active)?;
            return Ok(active.is_none() || named(keeper)? != active);
        }
        if let Some(id) = last_run
            && reader.owner_identity(id, &scope)?.is_some()
        {
            return Ok(!ran_by(workbench, id, &scope, &active)?);
        }
        reader.several_people()
    };
    answer().unwrap_or_else(|error| {
        eprintln!("nexus-workbench: schedules: {error}");
        true
    })
}
