//! The sign-ins a run acts under. The person sees one organization at a time: the current sign-in's. When they switch
//! to another organization, the host keeps the sign-in they switched away from while runs started under it go on
//! ([`crate::Host::background_sign_ins`]). Those runs keep their tools, their terminals and their queued work, each in
//! its own organization and with its own sign-in, never the one shown now.
//!
//! The host drops a background sign-in when its last run ends ([`Workbench::release_sign_ins`]), when the person signs
//! out, and when someone else signs in. Then this module answers as before: only the current sign-in counts.

use std::collections::BTreeMap;
use std::time::Duration;

use nexus_task::SpawnBoxed;

use crate::Workbench;
use crate::event::ThreadStatus;
use crate::session_owner::{Maker, SessionOwner};

/// How long a background sign-in outlives its last run: what the run started meanwhile, such as its parent's next
/// turn, holds it again.
const RELEASE_GRACE: Duration = Duration::from_secs(30);

impl Workbench {
    /// The identity of a background sign-in for `scope`, when `scope` is not the one shown. The newest wins.
    fn background_identity(&self, scope: &str) -> Option<String> {
        if self.in_org(scope) {
            return None;
        }
        let kept = self.inner.host.background_sign_ins();
        kept.into_iter()
            .rev()
            .find(|(of, _)| of == scope)
            .map(|(_, identity)| identity)
    }

    /// The identity a run in `scope` acts as: the background sign-in's for an organization the person switched away
    /// from, else the current one's.
    pub(crate) fn identity_for_scope(&self, scope: &str) -> Option<String> {
        self.background_identity(scope)
            .or_else(|| self.inner.host.session_choice_identity())
    }

    /// Whether runs in `scope` act now: it is the organization shown, or one with a background sign-in.
    pub(crate) fn holds_scope(&self, scope: &str) -> bool {
        self.in_org(scope) || self.background_identity(scope).is_some()
    }

    /// Whether the sign-in `identity` still holds in `scope`: the current one there, or a background one.
    pub(crate) fn holds_sign_in(&self, scope: &str, identity: Option<&str>) -> bool {
        if self.in_org(scope) && self.inner.host.session_choice_identity().as_deref() == identity {
            return true;
        }
        identity.is_some_and(|identity| {
            let kept = self.inner.host.background_sign_ins();
            kept.iter().any(|(of, held)| of == scope && held == identity)
        })
    }

    /// Whether the sign-in `identity` of a grant to session `thread`'s run still holds, in the run's own organization.
    /// With no run, only the current sign-in does.
    pub(crate) fn caller_signed_in(&self, thread: &str, identity: Option<&str>) -> bool {
        if self.inner.host.session_choice_identity().as_deref() == identity {
            return true;
        }
        let Some(identity) = identity else {
            return false;
        };
        self.live(thread).is_some_and(|live| {
            let kept = self.inner.host.background_sign_ins();
            kept.iter()
                .any(|(scope, held)| held == identity && scope == live.scope.scope())
        })
    }

    /// [`Workbench::in_scope`] for a run's own calls: a session of the organization shown, or of one with a background
    /// sign-in, whose person is that sign-in's.
    pub(crate) fn in_run_scope(&self, owner: &SessionOwner) -> bool {
        if self.in_scope(owner) {
            return true;
        }
        let Some(identity) = self.background_identity(owner.scope()) else {
            return false;
        };
        *owner.maker() == Maker::Anyone || self.sees(&self.reader().viewer(Some(&identity)), owner)
    }

    /// Gateway's session routes for a cloud child of a run of `scope`: with that organization's own sign-in, the
    /// current one or the one kept for it, never the one of the organization shown ([`crate::Host::cloud_sessions_for`]).
    pub(crate) fn cloud_sessions_in(
        &self,
        scope: &str,
    ) -> Option<std::sync::Arc<dyn crate::linked::cloud::CloudSessions>> {
        self.inner.host.cloud_sessions_for(scope, self.in_org(scope))
    }

    /// Gateway for the calls of session `thread`'s run, with its organization's own sign-in, as
    /// [`Workbench::cloud_sessions_in`] picks it. None for a session of no organization signed in here.
    pub(crate) fn gateway_of(&self, thread: &str) -> Option<nexus_client::Client> {
        let record = self.reader().thread(thread).ok()??;
        let scope = record.scope.scope();
        self.inner.host.bots_gateway_for(scope, self.in_org(scope))
    }

    /// The scope and identity of each run that goes on now. A local ACP run holds every sign-in of its organization: the
    /// host keeps the one it goes on under, which this engine does not know.
    fn live_sign_ins(&self) -> Vec<(String, String)> {
        let mut held: Vec<(String, String)> = self
            .all_live()
            .into_iter()
            .filter_map(|(_, live)| Some((live.scope.scope().to_owned(), live.identity.clone()?)))
            .collect();
        let local = self.inner.custom_processes.scopes();
        if !local.is_empty() {
            let current = self.inner.host.session_choice_identity();
            let current = current.map(|identity| (self.config().scope, identity));
            let kept = self.inner.host.background_sign_ins().into_iter().chain(current);
            held.extend(kept.filter(|(scope, _)| local.contains(scope)));
        }
        held.sort();
        held.dedup();
        held
    }

    /// Lets the host drop each background sign-in that no run holds any more.
    pub fn release_sign_ins(&self) {
        let held = self.live_sign_ins();
        self.inner.host.runs_hold(&held);
        // Their commands stop with them.
        self.terminal_context();
    }

    /// [`Workbench::release_sign_ins`] after [`RELEASE_GRACE`]: a run that ends often starts the next one, as its
    /// result resumes its parent. Without a runtime, at once.
    pub(crate) fn release_sign_ins_soon(&self) {
        if self.inner.host.background_sign_ins().is_empty() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            self.release_sign_ins();
            return;
        };
        let this = self.clone();
        runtime.spawn_boxed(async move {
            tokio::time::sleep(RELEASE_GRACE).await;
            this.release_sign_ins();
        });
    }

    /// How many agents work now in each organization the person holds: the one shown, and each one with a background
    /// sign-in. An agent that waits for its next message does not count, nor one of an organization whose sign-in went,
    /// such as the one before another person's sign-in, while it stops. Local ACP agents count too.
    pub fn live_runs_by_scope(&self) -> BTreeMap<String, usize> {
        let mut runs = BTreeMap::new();
        for (thread, live) in self.all_live() {
            let scope = live.scope.scope();
            let working = matches!(
                self.store().thread(&thread),
                Ok(Some(record)) if matches!(
                    record.summary.status,
                    ThreadStatus::Starting | ThreadStatus::Running | ThreadStatus::Approval
                )
            );
            if working && self.holds_scope(scope) {
                *runs.entry(scope.to_owned()).or_insert(0) += 1;
            }
        }
        for scope in self.inner.custom_processes.working_scopes() {
            if self.holds_scope(&scope) {
                *runs.entry(scope).or_insert(0) += 1;
            }
        }
        runs
    }
}

#[cfg(test)]
#[path = "sign_ins_tests.rs"]
mod tests;
