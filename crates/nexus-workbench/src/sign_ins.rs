//! The sign-ins a run acts under. The person sees one organization at a time: the current sign-in's. When they switch
//! to another organization, the host keeps the sign-in they switched away from while runs started under it go on
//! ([`KeptSignIns::background_sign_ins`]). Those runs keep their tools, their terminals and their queued work, each in
//! its own organization and with its own sign-in, never the one shown now.
//!
//! The host drops a background sign-in when its last run ends ([`release`]), when the person signs out, and when
//! someone else signs in. Then this module answers as before: only the current sign-in counts.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use nexus_task::SpawnBoxed;

use crate::event::ThreadStatus;
use crate::linked::cloud::CloudSessions;
use crate::session_owner::{Maker, SessionOwner};
use crate::{Host, Result, Workbench, acp_profile, local_acp, terminal};

/// How long a background sign-in outlives its last run: what the run started meanwhile, such as its parent's next
/// turn, holds it again.
const RELEASE_GRACE: Duration = Duration::from_secs(30);

/// A host that keeps the sign-ins its person switched away from while runs started under them go on
/// ([`Host::kept_sign_ins`]). Each default answers as a host that keeps none: only the current sign-in counts.
pub trait KeptSignIns: Host {
    /// The earlier sign-ins of the person signed in now that the host keeps: each one's scope (`<gateway>|<org>`) and
    /// identity.
    fn background_sign_ins(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    /// The runs that go on now, by scope and identity: the host lets go of each background sign-in no run holds.
    fn runs_hold(&self, _live: &[(String, String)]) {}
    /// [`Host::with_local_acp_owner`] for a run of `scope` that goes on under a background sign-in: run once with that
    /// sign-in's owner. The default, and with no such sign-in: refused, so only the current account counts.
    fn with_kept_local_acp_owner(&self, _scope: &str, _f: &mut dyn FnMut(acp_profile::LocalScope)) -> Result<()> {
        Err(local_acp::LOCAL_ONLY.into())
    }
    /// [`Host::bots_gateway`] with the sign-in of `scope`, for a run of that organization: the current sign-in when it
    /// is `scope`'s, else the one kept for it, else None. Never another organization's. `shown`: `scope` is the
    /// organization the workbench shows. The default: the current client, and only for the organization shown.
    fn bots_gateway_for(&self, _scope: &str, shown: bool) -> Option<nexus_client::Client> {
        shown.then(|| self.bots_gateway()).flatten()
    }
    /// [`Host::cloud_sessions`] with the sign-in of `scope`, for a cloud child of a run of that organization, as
    /// [`KeptSignIns::bots_gateway_for`] picks it: never another organization's.
    fn cloud_sessions_for(&self, _scope: &str, shown: bool) -> Option<Arc<dyn CloudSessions>> {
        shown.then(|| self.cloud_sessions()).flatten()
    }
}

/// [`KeptSignIns::background_sign_ins`] of `host`: none for a host that keeps none.
pub(crate) fn background(host: &dyn Host) -> Vec<(String, String)> {
    host.kept_sign_ins()
        .map(|kept| kept.background_sign_ins())
        .unwrap_or_default()
}

/// [`KeptSignIns::with_kept_local_acp_owner`] of `host`: refused for a host that keeps no sign-in.
pub(crate) fn with_kept_local_acp_owner(
    host: &dyn Host,
    scope: &str,
    f: &mut dyn FnMut(acp_profile::LocalScope),
) -> Result<()> {
    match host.kept_sign_ins() {
        Some(kept) => kept.with_kept_local_acp_owner(scope, f),
        None => Err(local_acp::LOCAL_ONLY.into()),
    }
}

/// Points `terminals` at `scope` and the current sign-in: the commands of an organization the person switched away from
/// go on while its runs do.
pub(crate) fn terminal_context(terminals: &terminal::Terminals, scope: &str, host: &dyn Host) {
    terminals.context_with(scope, host.session_choice_identity(), background(host));
}

/// The identity of a background sign-in for `scope`, when `scope` is not the one shown. The newest wins.
fn background_identity(wb: &Workbench, scope: &str) -> Option<String> {
    if wb.in_org(scope) {
        return None;
    }
    let kept = background(&*wb.inner.host);
    kept.into_iter()
        .rev()
        .find(|(of, _)| of == scope)
        .map(|(_, identity)| identity)
}

/// The identity a run in `scope` acts as: the background sign-in's for an organization the person switched away from,
/// else the current one's.
pub(crate) fn identity_for_scope(wb: &Workbench, scope: &str) -> Option<String> {
    background_identity(wb, scope).or_else(|| wb.inner.host.session_choice_identity())
}

/// Whether runs in `scope` act now: it is the organization shown, or one with a background sign-in.
pub(crate) fn holds_scope(wb: &Workbench, scope: &str) -> bool {
    wb.in_org(scope) || background_identity(wb, scope).is_some()
}

/// Whether the sign-in `identity` still holds in `scope`: the current one there, or a background one.
pub(crate) fn holds_sign_in(wb: &Workbench, scope: &str, identity: Option<&str>) -> bool {
    if wb.in_org(scope) && wb.inner.host.session_choice_identity().as_deref() == identity {
        return true;
    }
    identity.is_some_and(|identity| {
        let kept = background(&*wb.inner.host);
        kept.iter().any(|(of, held)| of == scope && held == identity)
    })
}

/// Whether the sign-in `identity` of a grant to session `thread`'s run still holds, in the run's own organization.
/// With no run, only the current sign-in does.
pub(crate) fn caller_signed_in(wb: &Workbench, thread: &str, identity: Option<&str>) -> bool {
    if wb.inner.host.session_choice_identity().as_deref() == identity {
        return true;
    }
    let Some(identity) = identity else {
        return false;
    };
    wb.live(thread).is_some_and(|live| {
        let kept = background(&*wb.inner.host);
        kept.iter()
            .any(|(scope, held)| held == identity && scope == live.scope.scope())
    })
}

/// [`Workbench::in_scope`] for a run's own calls: a session of the organization shown, or of one with a background
/// sign-in, whose person is that sign-in's.
pub(crate) fn in_run_scope(wb: &Workbench, owner: &SessionOwner) -> bool {
    if wb.in_scope(owner) {
        return true;
    }
    let Some(identity) = background_identity(wb, owner.scope()) else {
        return false;
    };
    *owner.maker() == Maker::Anyone || wb.sees(&wb.reader().viewer(Some(&identity)), owner)
}

/// Gateway's session routes for a cloud child of a run of `scope`: with that organization's own sign-in, the current
/// one or the one kept for it, never the one of the organization shown ([`KeptSignIns::cloud_sessions_for`]).
pub(crate) fn cloud_sessions_in(wb: &Workbench, scope: &str) -> Option<Arc<dyn CloudSessions>> {
    let host = &*wb.inner.host;
    let shown = wb.in_org(scope);
    match host.kept_sign_ins() {
        Some(kept) => kept.cloud_sessions_for(scope, shown),
        None => shown.then(|| host.cloud_sessions()).flatten(),
    }
}

/// Gateway for the calls of session `thread`'s run, with its organization's own sign-in, as [`cloud_sessions_in`]
/// picks it. None for a session of no organization signed in here.
pub(crate) fn gateway_of(wb: &Workbench, thread: &str) -> Option<nexus_client::Client> {
    let record = wb.reader().thread(thread).ok()??;
    let scope = record.scope.scope();
    let host = &*wb.inner.host;
    let shown = wb.in_org(scope);
    match host.kept_sign_ins() {
        Some(kept) => kept.bots_gateway_for(scope, shown),
        None => shown.then(|| host.bots_gateway()).flatten(),
    }
}

/// The scope and identity of each run that goes on now. A local ACP run holds every sign-in of its organization: the
/// host keeps the one it goes on under, which this engine does not know.
fn live_sign_ins(wb: &Workbench) -> Vec<(String, String)> {
    let mut held: Vec<(String, String)> = wb
        .all_live()
        .into_iter()
        .filter_map(|(_, live)| Some((live.scope.scope().to_owned(), live.identity.clone()?)))
        .collect();
    let local = wb.inner.custom_processes.scopes();
    if !local.is_empty() {
        let current = wb.inner.host.session_choice_identity();
        let current = current.map(|identity| (wb.config().scope, identity));
        let kept = background(&*wb.inner.host).into_iter().chain(current);
        held.extend(kept.filter(|(scope, _)| local.contains(scope)));
    }
    held.sort();
    held.dedup();
    held
}

/// Lets the host drop each background sign-in that no run holds any more.
pub fn release(wb: &Workbench) {
    let held = live_sign_ins(wb);
    if let Some(kept) = wb.inner.host.kept_sign_ins() {
        kept.runs_hold(&held);
    }
    // Their commands stop with them.
    wb.terminal_context();
}

/// [`release`] after [`RELEASE_GRACE`]: a run that ends often starts the next one, as its result resumes its parent.
/// Without a runtime, at once.
pub(crate) fn release_soon(wb: &Workbench) {
    if background(&*wb.inner.host).is_empty() {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        release(wb);
        return;
    };
    let wb = wb.clone();
    runtime.spawn_boxed(async move {
        tokio::time::sleep(RELEASE_GRACE).await;
        release(&wb);
    });
}

/// How many agents work now in each organization the person holds: the one shown, and each one with a background
/// sign-in. An agent that waits for its next message does not count, nor one of an organization whose sign-in went,
/// such as the one before another person's sign-in, while it stops. Local ACP agents count too.
pub fn live_runs_by_scope(wb: &Workbench) -> BTreeMap<String, usize> {
    let mut runs = BTreeMap::new();
    for (thread, live) in wb.all_live() {
        let scope = live.scope.scope();
        let working = matches!(
            wb.store().thread(&thread),
            Ok(Some(record)) if matches!(
                record.summary.status,
                ThreadStatus::Starting | ThreadStatus::Running | ThreadStatus::Approval
            )
        );
        if working && holds_scope(wb, scope) {
            *runs.entry(scope.to_owned()).or_insert(0) += 1;
        }
    }
    for scope in wb.inner.custom_processes.working_scopes() {
        if holds_scope(wb, &scope) {
            *runs.entry(scope).or_insert(0) += 1;
        }
    }
    runs
}

#[cfg(test)]
#[path = "sign_ins_tests.rs"]
mod tests;
