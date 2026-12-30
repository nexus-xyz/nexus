use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use nexus_task::SpawnBoxed;
use nexus_workbench::acp_profile::{Profile, ProfileId, Profiles};
use nexus_workbench::{
    Workbench,
    acp_profile::LocalScope,
    app_actions::acp_setup::{Authority, RevokeTarget},
    local_acp::{LOCAL_ONLY, UNAVAILABLE},
    store::custom::CustomThread,
};
use uuid::Uuid;

use super::{Access, AccountBinding, Adapter, Control};
use crate::custom_agents::acp_runs::Runs;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    Pending,
    Ready,
    Updating,
    Closed,
}

#[derive(Default)]
pub(super) struct Owner {
    in_flight: RwLock<()>,
    profile_work: RwLock<()>,
    #[cfg(feature = "test-support")]
    draining: tokio::sync::Notify,
    #[cfg(feature = "test-support")]
    activated: tokio::sync::Notify,
    drain: tokio::sync::Mutex<()>,
    sidebar: std::sync::Mutex<SidebarAdmission>,
    sidebar_check: std::sync::Mutex<()>,
}

#[derive(Default)]
struct SidebarAdmission {
    watching: bool,
    epoch: Option<Uuid>,
    rows: Option<SidebarRows>,
}

struct SidebarRows {
    epoch: Uuid,
    revision: u64,
    rows: Vec<CustomThread>,
}

struct Admitted {
    epoch: Uuid,
    scope: String,
    owner: LocalScope,
}

impl Owner {
    fn wait_for_admissions(&self) {
        // Profile callbacks can enter Workbench launch and history.
        let _profiles = self
            .profile_work
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _launch = self.in_flight.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    }
}

impl<A: Access> Control<A> {
    fn check_revocation_authority(&self, authority: &Authority) -> Result<(), &'static str> {
        self.current()
            .is_some_and(|(current, _)| current.same_epoch(authority))
            .then_some(())
            .ok_or(LOCAL_ONLY)
    }

    fn account_at(&self, epoch: Uuid) -> Result<&AccountBinding<A>, String> {
        self.account
            .as_ref()
            .filter(|account| self.epoch == epoch && account.current())
            .ok_or_else(|| LOCAL_ONLY.into())
    }

    fn ready(&self) -> Result<(&str, LocalScope), String> {
        if self.runtime != Admission::Ready {
            return Err(LOCAL_ONLY.into());
        }
        let account = self.account_at(self.epoch)?;
        Ok((&account.scope, account.local_scope().ok_or(LOCAL_ONLY)?))
    }
}

impl<A: Access> Adapter<A> {
    async fn drain_runs(self: &Arc<Self>, wb: &Workbench) -> Result<(), String> {
        #[cfg(feature = "test-support")]
        self.runtime_owner.draining.notify_one();
        let adapter = self.clone();
        nexus_task::spawn_blocking(move || adapter.runtime_owner.wait_for_admissions())
            .await
            .map_err(|_| UNAVAILABLE)?;
        // The agents of the same person that go on under a sign-in it keeps stay ([`Access::held`]).
        let live = {
            let mut control = self.control.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let live = control.live_sessions();
            control.runs.retain(|id, _| live.contains(id));
            live
        };
        wb.drain_local_acp_but(&live).await;
        Ok(())
    }

    /// End the agents of the account before, then let the one that `epoch` binds run its own.
    pub async fn transition(self: Arc<Self>, wb: Workbench, epoch: Uuid) -> Result<(), String> {
        let _transition = self.runtime_owner.drain.lock().await;
        {
            let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
            if control.epoch != epoch {
                return Err(LOCAL_ONLY.into());
            }
            if control.runtime == Admission::Ready {
                return Ok(());
            }
        }
        self.drain_runs(&wb).await?;
        if self
            .control
            .lock()
            .is_ok_and(|control| control.account_at(epoch).is_ok())
        {
            let adapter = self.clone();
            nexus_task::spawn_blocking(move || {
                let result = adapter.activate(&wb, epoch);
                if let Err(error) = &result
                    && adapter
                        .control
                        .lock()
                        .is_ok_and(|control| control.account_at(epoch).is_ok())
                {
                    log::warn!("local ACP activation: {error}");
                }
                result
            })
            .await
            .map_err(|_| UNAVAILABLE)??;
        }
        Ok(())
    }

    fn activate(&self, wb: &Workbench, epoch: Uuid) -> Result<(), String> {
        let needs_installation = self
            .control
            .lock()
            .map_err(|_| LOCAL_ONLY)?
            .account_at(epoch)?
            .installation
            .is_none();
        if needs_installation {
            self.prepare_installation(epoch)?;
        }
        let (scope, organization, owner) = {
            let _authority = self.setup.account_switch.read().map_err(|_| LOCAL_ONLY)?;
            let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
            let account = control.account_at(epoch)?;
            (
                account.scope.clone(),
                account.organization.clone(),
                account.local_scope().ok_or(LOCAL_ONLY)?,
            )
        };
        if self.checked_installation()? != owner.installation {
            return Err(LOCAL_ONLY.into());
        }
        let path = self.setup.registry.profile_database()?;
        wb.restore_local_acp_scope(&path, &scope, owner, &organization)?;
        let installation = self.checked_installation()?;
        let _authority = self.setup.account_switch.read().map_err(|_| LOCAL_ONLY)?;
        let mut control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        let account = control.account_at(epoch)?;
        if account.local_scope() != Some(owner) || installation != owner.installation {
            return Err(LOCAL_ONLY.into());
        }
        control.runtime = Admission::Ready;
        #[cfg(feature = "test-support")]
        self.runtime_owner.activated.notify_one();
        Ok(())
    }

    pub(super) fn checked_installation(&self) -> Result<Uuid, String> {
        if !(self.setup.allowed)() {
            return Err(LOCAL_ONLY.into());
        }
        self.setup.registry.current_installation(&self.setup.data)
    }

    fn admission(&self, installation: Uuid) -> Result<Admitted, String> {
        let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        let (scope, owner) = control.ready()?;
        if owner.installation != installation {
            return Err(LOCAL_ONLY.into());
        }
        Ok(Admitted {
            epoch: control.epoch,
            scope: scope.to_owned(),
            owner,
        })
    }

    fn require_epoch(&self, epoch: Uuid, installation: Uuid) -> Result<Admitted, String> {
        let admitted = self.admission(installation)?;
        (admitted.epoch == epoch)
            .then_some(admitted)
            .ok_or_else(|| LOCAL_ONLY.into())
    }

    /// Open the current account's list for one operation. A switch of accounts waits for it, and refuses its answer.
    pub async fn use_profiles<T: Send + 'static>(
        self: &Arc<Self>,
        runtime: &tokio::runtime::Handle,
        values: impl FnMut(ProfileId, &Profile) -> BTreeMap<String, String> + Send + 'static,
        operation: impl FnOnce(&Self, Uuid, LocalScope, &mut Profiles) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        self.run_operation(runtime, |adapter, epoch, installation| {
            let (owner, mut profiles) = adapter.open_profiles(epoch, installation, values)?;
            operation(adapter, epoch, owner, &mut profiles)
        })
        .await
    }

    pub(in crate::custom_agents) fn open_profiles(
        &self,
        epoch: Uuid,
        installation: Uuid,
        values: impl FnMut(ProfileId, &Profile) -> BTreeMap<String, String>,
    ) -> Result<(LocalScope, Profiles), String> {
        let ready = self.require_epoch(epoch, installation)?;
        let path = self.setup.registry.profile_database()?;
        let profiles = Profiles::open(&path, &ready.scope, ready.owner, values)?;
        self.require_epoch(epoch, installation)?;
        Ok((ready.owner, profiles))
    }

    pub(in crate::custom_agents) fn sidebar_rows(&self, epoch: Uuid, revision: u64) -> Option<Vec<CustomThread>> {
        let sidebar = self.runtime_owner.sidebar.lock().ok()?;
        let cached = sidebar.rows.as_ref()?;
        (cached.epoch == epoch && cached.revision == revision).then(|| cached.rows.clone())
    }

    pub(in crate::custom_agents) fn remember_sidebar_rows(&self, epoch: Uuid, revision: u64, rows: &[CustomThread]) {
        if let Ok(mut sidebar) = self.runtime_owner.sidebar.lock()
            && sidebar.epoch == Some(epoch)
        {
            sidebar.rows = Some(SidebarRows {
                epoch,
                revision,
                rows: rows.to_vec(),
            });
        }
    }

    /// The account that a sidebar of `scope` may show the sessions of, or None.
    pub fn sidebar_epoch(&self, scope: &str) -> Option<Uuid> {
        let control = self.control.lock().ok()?;
        let (active, _) = control.ready().ok()?;
        let checked = self.runtime_owner.sidebar.lock().ok()?.epoch;
        checked.filter(|epoch| active == scope && *epoch == control.epoch)
    }

    /// Read again whether a sidebar may show these sessions. True when the answer changed.
    pub fn check_sidebar_admission(&self, keep_running: &dyn Fn() -> bool) -> bool {
        let _check = self
            .runtime_owner
            .sidebar_check
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        let epoch = self.ready_epoch().ok().filter(|epoch| {
            !keep_running()
                && self
                    .checked_installation()
                    .is_ok_and(|installation| self.require_epoch(*epoch, installation).is_ok())
        });
        let mut sidebar = self.runtime_owner.sidebar.lock().unwrap_or_else(|err| err.into_inner());
        let changed = std::mem::replace(&mut sidebar.epoch, epoch) != epoch;
        if changed {
            sidebar.rows = None;
        }
        changed
    }

    fn ready_epoch(&self) -> Result<Uuid, String> {
        let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        control.ready()?;
        Ok(control.epoch)
    }

    /// Run one operation under the current account. A switch of accounts waits for it, and refuses its answer.
    pub async fn run_operation<T: Send + 'static>(
        self: &Arc<Self>,
        runtime: &tokio::runtime::Handle,
        operation: impl FnOnce(&Self, Uuid, Uuid) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let epoch = self.ready_epoch()?;
        let adapter = self.clone();
        let result = runtime
            .spawn_blocking_boxed(move || adapter.with_operation(epoch, operation))
            .await
            .map_err(|_| UNAVAILABLE)?;
        if self.ready_epoch()? != epoch {
            return Err(LOCAL_ONLY.into());
        }
        result
    }

    pub(in crate::custom_agents) fn with_profile_read<T>(
        &self,
        read: impl FnOnce(LocalScope, &Profiles) -> T,
    ) -> Result<T, String> {
        self.with_operation(self.ready_epoch()?, |adapter, epoch, installation| {
            let (owner, profiles) = adapter.read_profiles(epoch, installation)?;
            Ok(read(owner, &profiles))
        })
    }

    pub(in crate::custom_agents) fn read_profiles(
        &self,
        epoch: Uuid,
        installation: Uuid,
    ) -> Result<(LocalScope, Profiles), String> {
        let ready = self.require_epoch(epoch, installation)?;
        let path = self.setup.registry.existing_profile_database()?;
        let profiles = Profiles::open_read_only(&path, &ready.scope, ready.owner)?;
        Ok((ready.owner, profiles))
    }

    pub(super) fn read_revocation_target(
        &self,
        authority: &Authority,
        id: ProfileId,
    ) -> Result<Option<RevokeTarget>, String> {
        self.with_operation(authority.epoch, |adapter, epoch, installation| {
            let (owner, profiles) = adapter.read_profiles(epoch, installation)?;
            let control = adapter.control.lock().map_err(|_| LOCAL_ONLY)?;
            control.check_revocation_authority(authority)?;
            Ok(RevokeTarget::lookup(&profiles, owner, id)?)
        })
    }

    pub(super) fn apply_revocation(
        &self,
        wb: &Workbench,
        authority: &Authority,
        target: &RevokeTarget,
    ) -> Result<(), String> {
        let epoch = authority.epoch;
        let installation = self.checked_installation()?;
        // Starts and resumes hold a read guard until they register the process.
        let _profiles = self.runtime_owner.profile_work.write().map_err(|_| LOCAL_ONLY)?;
        let (owner, mut profiles) = self.open_profiles(epoch, installation, |_, _| BTreeMap::new())?;
        let live_ids = self.with_runs(epoch, |runs| Ok(runs.keys().cloned().collect::<Vec<_>>()))?;
        let history = wb.custom_acp_history();
        let mut matching_ids = Vec::new();
        let mut lookup_errors = Vec::new();
        for id in live_ids {
            match history.thread(&id) {
                Ok(thread) if ProfileId::parse(&thread.profile) == Some(target.id()) => matching_ids.push(id),
                Ok(_) => {}
                Err(error) => lookup_errors.push((id, error)),
            }
        }

        let processes = {
            let _authority = self.setup.account_switch.read().map_err(|_| LOCAL_ONLY)?;
            let mut control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
            control.check_revocation_authority(authority)?;
            target.revoke(&mut profiles, owner)?;
            matching_ids
                .into_iter()
                .filter_map(|id| control.runs.remove(&id))
                .collect::<Vec<_>>()
        };

        for (id, error) in lookup_errors {
            log::warn!("Could not match local ACP session {id} to the revoked profile: {error}");
        }

        // Cleanup publishes history through the account and control locks.
        futures::executor::block_on(futures::future::join_all(processes.iter().map(|process| async {
            if let Err(error) = process.stop().await {
                log::warn!("Could not stop revoked local ACP session {}: {error}", process.id());
            }
        })));
        self.require_epoch(epoch, self.checked_installation()?)?;
        Ok(())
    }

    fn with_operation<T>(
        &self,
        epoch: Uuid,
        operation: impl FnOnce(&Self, Uuid, Uuid) -> Result<T, String>,
    ) -> Result<T, String> {
        let installation = self.checked_installation()?;
        let _profiles = self.runtime_owner.profile_work.read().map_err(|_| LOCAL_ONLY)?;
        self.require_epoch(epoch, installation)?;
        let result = operation(self, epoch, installation);
        self.require_epoch(epoch, self.checked_installation()?)?;
        result
    }

    /// The live processes of the account at `epoch`.
    pub fn with_runs<T>(&self, epoch: Uuid, action: impl FnOnce(&mut Runs) -> Result<T, String>) -> Result<T, String> {
        self.with_owner(|_, _| {
            let mut control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
            control.ready()?;
            if control.epoch != epoch {
                return Err(LOCAL_ONLY.into());
            }
            control.runs.retain(|_, process| !process.is_finished());
            action(&mut control.runs)
        })?
    }

    /// The owner a launch belongs to ([`nexus_workbench::Host::with_local_acp_owner`]).
    pub fn with_owner<T>(&self, action: impl FnOnce(&str, LocalScope) -> T) -> Result<T, String> {
        let installation = self.checked_installation()?;
        let _in_flight = self.runtime_owner.in_flight.try_read().map_err(|_| LOCAL_ONLY)?;
        let _authority = self.setup.account_switch.read().map_err(|_| LOCAL_ONLY)?;
        let admitted = self.admission(installation)?;
        Ok(action(&admitted.scope, admitted.owner))
    }

    /// The owner of an agent of `scope` that goes on under a sign-in its person switched away from, while that sign-in
    /// holds ([`nexus_workbench::sign_ins::KeptSignIns::with_kept_local_acp_owner`]). The account bound now counts too
    /// while it is not current yet, or no longer: a switch binds the next one only after Gateway said whose it is.
    pub fn with_kept_owner<T>(&self, scope: &str, action: impl FnOnce(LocalScope) -> T) -> Result<T, String> {
        let installation = self.checked_installation()?;
        let _authority = self.setup.account_switch.read().map_err(|_| LOCAL_ONLY)?;
        let owner = {
            let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
            let bound = control.account.iter().filter(|account| account.scope == scope);
            let kept = control.kept.get(scope).map(|(binding, _)| binding);
            let mut held = bound.chain(kept).filter(|binding| binding.access.held());
            held.find_map(AccountBinding::local_scope).ok_or(LOCAL_ONLY)?
        };
        if owner.installation != installation {
            return Err(LOCAL_ONLY.into());
        }
        Ok(action(owner))
    }

    /// Publish an event while its owner is still signed in ([`nexus_workbench::Host::with_local_acp_publication`]).
    pub fn with_publication(&self, publish: impl FnOnce(&str, LocalScope)) -> Result<(), String> {
        let _authority = self.setup.account_switch.read().map_err(|_| LOCAL_ONLY)?;
        // Keep the final account check and broadcast in the same epoch.
        let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        let (scope, owner) = control.ready()?;
        publish(scope, owner);
        Ok(())
    }

    fn close(&self, wb: &Workbench, update: bool) {
        let mut control = self.control.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let resume_on_cancel = update && control.runtime != Admission::Closed;
        control.reset_account(None);
        control.runtime = if resume_on_cancel {
            Admission::Updating
        } else {
            Admission::Closed
        };
        self.proposals.set_owner(None);
        control.receipts = Default::default();
        self.control.clear_poison();
        wb.request_stop_local_acp();
    }

    /// Whether the caller is the first to watch these sessions for a sidebar, so it starts the watch.
    pub fn claims_sidebar_watch(&self) -> bool {
        let mut sidebar = self.runtime_owner.sidebar.lock().unwrap_or_else(|err| err.into_inner());
        !std::mem::replace(&mut sidebar.watching, true)
    }

    /// An update that did not happen: the next account that binds may run its agents again.
    pub fn reopen_after_cancelled_update(&self) {
        if let Ok(mut control) = self.control.lock()
            && control.runtime == Admission::Updating
        {
            control.runtime = Admission::Pending;
        }
    }

    /// End every agent and take no more. With `update`, [`Adapter::reopen_after_cancelled_update`] undoes it.
    pub async fn shutdown(self: &Arc<Self>, wb: &Workbench, update: bool) {
        self.close(wb, update);
        let _transition = self.runtime_owner.drain.lock().await;
        if let Err(error) = self.drain_runs(wb).await {
            log::warn!("local ACP shutdown: {error}");
        }
    }
}

/// What a test of a program that uses this waits for and reads.
#[cfg(feature = "test-support")]
impl<A: Access> Adapter<A> {
    /// Wait until an account's agents start to end.
    pub async fn test_draining(&self) {
        self.runtime_owner.draining.notified().await;
    }

    /// Wait until an account may run its agents.
    pub async fn test_activated(&self) {
        self.runtime_owner.activated.notified().await;
    }

    /// Hold back every switch of accounts.
    pub async fn test_hold_transitions(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.runtime_owner.drain.lock().await
    }

    /// The admitted account: its epoch, scope and owner.
    pub fn test_admitted(&self) -> Result<(Uuid, String, LocalScope), String> {
        let admitted = self.admission(self.checked_installation()?)?;
        Ok((admitted.epoch, admitted.scope, admitted.owner))
    }

    /// The bound account's epoch, or None with no account.
    pub fn test_epoch(&self) -> Option<Uuid> {
        let control = self.control.lock().expect("read the binding");
        control.account.is_some().then_some(control.epoch)
    }
}
