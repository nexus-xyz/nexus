use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
};

use nexus_workbench::{
    Workbench,
    acp_profile::{LocalScope, Profile, ProfileId, Profiles},
    local_acp::{LOCAL_ONLY, UNAVAILABLE},
};
use uuid::Uuid;

use super::{AccountBinding, Adapter, Control, SESSION_AUTH_TRANSITION, local_acp};
use crate::code_run::{CodeRunner, GpuiHost};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    Pending,
    Ready,
    Closed,
}

#[derive(Default)]
pub(super) struct Owner {
    in_flight: Mutex<()>,
    profile_work: Mutex<()>,
    drain: tokio::sync::Mutex<()>,
    #[cfg(test)]
    test_policy: Option<std::sync::atomic::AtomicBool>,
}

struct Ready {
    epoch: Uuid,
    scope: String,
    owner: LocalScope,
}

fn unit_gate(gate: &Mutex<()>) -> MutexGuard<'_, ()> {
    // The gate carries no state that a panicking callback could leave inconsistent.
    gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Owner {
    pub(super) fn allowed_policy(&self) -> bool {
        #[cfg(test)]
        if let Some(policy) = &self.test_policy {
            return policy.load(std::sync::atomic::Ordering::SeqCst);
        }
        local_acp::allowed_policy()
    }

    fn wait_for_admissions(&self) {
        // Profile callbacks can enter Workbench launch and history.
        let _profiles = unit_gate(&self.profile_work);
        let _launch = unit_gate(&self.in_flight);
    }
}

impl Control {
    fn account_at(&self, epoch: Uuid) -> Result<&AccountBinding, String> {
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

impl Adapter {
    async fn drain_runs(self: &Arc<Self>, wb: &Workbench) -> Result<(), String> {
        let adapter = self.clone();
        tokio::task::spawn_blocking(move || adapter.runtime_owner.wait_for_admissions())
            .await
            .map_err(|_| UNAVAILABLE)?;
        wb.drain_local_acp().await;
        Ok(())
    }

    async fn transition(self: Arc<Self>, wb: Workbench, epoch: Uuid) -> Result<(), String> {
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
            tokio::task::spawn_blocking(move || adapter.activate(&wb, epoch))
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
        let _authority = SESSION_AUTH_TRANSITION.read().map_err(|_| LOCAL_ONLY)?;
        let mut control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        let account = control.account_at(epoch)?;
        let owner = account.local_scope().ok_or(LOCAL_ONLY)?;
        self.check_runtime_access(owner)?;
        let path = local_acp::profile_database(&self.dir)?;
        wb.restore_local_acp_scope(&path, &account.scope, owner, &account.organization)?;
        control.runtime = Admission::Ready;
        Ok(())
    }

    fn check_runtime_access(&self, owner: LocalScope) -> Result<(), String> {
        if !self.runtime_owner.allowed_policy() || local_acp::current_installation(&self.dir)? != owner.installation {
            return Err(LOCAL_ONLY.into());
        }
        Ok(())
    }

    fn admission(&self) -> Result<Ready, String> {
        let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        let (scope, owner) = control.ready()?;
        Ok(Ready {
            epoch: control.epoch,
            scope: scope.to_owned(),
            owner,
        })
    }

    fn require_epoch(&self, epoch: Uuid) -> Result<Ready, String> {
        let ready = self.admission()?;
        (ready.epoch == epoch).then_some(ready).ok_or_else(|| LOCAL_ONLY.into())
    }

    async fn use_profiles<T: Send + 'static>(
        self: &Arc<Self>,
        runtime: &tokio::runtime::Handle,
        values: impl FnMut(ProfileId, &Profile) -> BTreeMap<String, String> + Send + 'static,
        operation: impl FnOnce(LocalScope, &mut Profiles) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let epoch = self.admission()?.epoch;
        let adapter = self.clone();
        let result = runtime
            .spawn_blocking(move || {
                let _profiles = unit_gate(&adapter.runtime_owner.profile_work);
                let ready = adapter.require_epoch(epoch)?;
                adapter.check_runtime_access(ready.owner)?;
                let path = local_acp::profile_database(&adapter.dir)?;
                let mut profiles = Profiles::open(&path, &ready.scope, ready.owner, values)?;
                adapter.require_epoch(epoch)?;
                operation(ready.owner, &mut profiles)
            })
            .await
            .map_err(|_| "Could not open local ACP profiles.")?;
        self.require_epoch(epoch)?;
        result
    }

    fn with_owner<T>(&self, action: impl FnOnce(&str, LocalScope) -> T) -> Result<T, String> {
        let _in_flight = unit_gate(&self.runtime_owner.in_flight);
        let _authority = SESSION_AUTH_TRANSITION.read().map_err(|_| LOCAL_ONLY)?;
        let ready = self.admission()?;
        self.check_runtime_access(ready.owner)?;
        self.require_epoch(ready.epoch)?;
        Ok(action(&ready.scope, ready.owner))
    }

    fn with_publication(&self, publish: impl FnOnce(&str, LocalScope)) -> Result<(), String> {
        let _authority = SESSION_AUTH_TRANSITION.read().map_err(|_| LOCAL_ONLY)?;
        // Keep the final account check and broadcast in the same epoch.
        let control = self.control.lock().map_err(|_| LOCAL_ONLY)?;
        let (scope, owner) = control.ready()?;
        publish(scope, owner);
        Ok(())
    }

    fn close(&self, wb: &Workbench) {
        let mut control = self.control.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        control.replace_account(None);
        control.runtime = Admission::Closed;
        self.proposals.set_owner(None);
        control.receipts = Default::default();
        wb.request_stop_local_acp();
    }
}

impl CodeRunner {
    pub(super) fn update_acp_account(&self, adapter: &Arc<Adapter>, account: Option<AccountBinding>) {
        let wb = self.api.workbench();
        let Some(epoch) = adapter.set_account(account, || wb.request_stop_local_acp()) else {
            return;
        };
        let (wb, adapter) = (wb.clone(), adapter.clone());
        self.runtime.spawn(async move {
            if let Err(error) = adapter.transition(wb, epoch).await {
                log::debug!("local ACP account transition: {error}");
            }
        });
    }

    pub(in crate::code_run) fn drain_local_acp_at_shutdown(&self) {
        if let Some(adapter) = &self.host.acp_proposals {
            let wb = self.api.workbench();
            adapter.close(wb);
            self.runtime.block_on(async {
                let _transition = adapter.runtime_owner.drain.lock().await;
                if let Err(error) = adapter.drain_runs(wb).await {
                    log::warn!("local ACP shutdown: {error}");
                }
            });
        }
    }

    /// Use the current account's profile registry on the blocking executor.
    pub async fn with_local_acp_profiles<T: Send + 'static>(
        &self,
        values: impl FnMut(ProfileId, &Profile) -> BTreeMap<String, String> + Send + 'static,
        operation: impl FnOnce(&Workbench, LocalScope, &mut Profiles) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let adapter = self.host.acp_proposals.as_ref().ok_or(UNAVAILABLE)?;
        let wb = self.api.workbench().clone();
        adapter
            .use_profiles(&self.runtime, values, move |owner, profiles| {
                operation(&wb, owner, profiles)
            })
            .await
    }
}

impl GpuiHost {
    pub(in crate::code_run) fn local_acp_owner<T>(
        &self,
        action: impl FnOnce(&str, LocalScope) -> T,
    ) -> Result<T, String> {
        self.acp_proposals.as_ref().ok_or(UNAVAILABLE)?.with_owner(action)
    }

    pub(in crate::code_run) fn local_acp_publication(
        &self,
        publish: impl FnOnce(&str, LocalScope),
    ) -> Result<(), String> {
        self.acp_proposals
            .as_ref()
            .ok_or(UNAVAILABLE)?
            .with_publication(publish)
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "local_acp/tests.rs"]
mod tests;
