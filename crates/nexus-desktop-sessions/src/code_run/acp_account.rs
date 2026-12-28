//! This app's side of the engine's custom agents ([`nexus_host::custom_agents`]): its account, its message box, and the
//! windows that hear of a change.

use std::{path::Path, sync::Arc};

use futures::channel::mpsc;
use nexus_desktop_gateway::{Account, account::AccountGateway, backend::ExecutionAuthority};
use nexus_host::custom_agents::{self, Access, Setup, startup_blocker};
use nexus_task::SpawnBoxed;
use nexus_workbench::{
    Workbench, acp_profile::LocalScope, app_actions::acp_setup::Unavailable, local_acp::UNAVAILABLE,
};

use super::{CodeEvent, CodeRunner, GpuiHost, mcp_setup};
use crate::backend::SESSION_AUTH_TRANSITION;
use crate::services::{config, local_acp};

pub use nexus_host::custom_agents::{
    AcpProposalDecline, AcpProposalOrigin, AcpProposalReview, AcpProposalSave, AcpProposalSaveError,
    AcpProposalSavePreview,
};

#[cfg(all(feature = "test-support", target_os = "linux"))]
mod picker_fixture;
#[cfg(all(feature = "test-support", target_os = "linux"))]
pub use picker_fixture::PickerFixture;

pub(super) type Adapter = custom_agents::Adapter<DesktopAccess>;
pub(super) type AccountBinding = custom_agents::AccountBinding<DesktopAccess>;
pub type AcpProposalSurface = custom_agents::AcpProposalSurface<DesktopAccess>;

/// The account this app signed in with, and its message box.
pub struct DesktopAccess {
    pub(super) composer: mcp_setup::Slot,
    pub(super) composer_account: AccountGateway,
    pub(super) execution: ExecutionAuthority,
}

impl Access for DesktopAccess {
    fn current(&self) -> bool {
        self.execution.current() && self.composer_account.current()
    }

    fn renew(&mut self, next: &Self) -> bool {
        let same = self.execution.current()
            && next.execution.current()
            && self.composer_account.same_sign_in(&next.composer_account);
        if same {
            self.execution = next.execution.clone();
        }
        same
    }

    fn with_composer_authority<T>(&self, scope: &str, action: impl FnOnce(&str) -> T) -> Option<T> {
        self.composer
            .with_composer_authority(&self.composer_account, scope, action)
    }
}

fn desktop_setup_blocker(service: bool) -> Option<Unavailable> {
    startup_blocker(config::LOCAL_ACP_SUPPORTED, config::local_acp_enabled(), service)
}

pub(crate) fn desktop_service_blocker() -> Unavailable {
    desktop_setup_blocker(true).unwrap_or(Unavailable::ServiceMode)
}

fn setup(data: &Path, allowed: Arc<dyn Fn() -> bool + Send + Sync>) -> Setup {
    Setup {
        data: data.to_path_buf(),
        registry: local_acp::registry(),
        allowed,
        account_switch: &SESSION_AUTH_TRANSITION,
    }
}

/// The adapter for the store in `data`, or why this app has none.
pub(super) fn enabled(data: &Path, disk: bool) -> Result<Arc<Adapter>, Unavailable> {
    if let Some(reason) = desktop_setup_blocker(false) {
        return Err(reason);
    }
    if !disk {
        return Err(if local_acp::allowed_policy() {
            Unavailable::LocalStorage
        } else {
            Unavailable::ManagedInstall
        });
    }
    Ok(Arc::new(Adapter::new(setup(data, Arc::new(local_acp::allowed_policy)))))
}

impl CodeRunner {
    pub fn install_acp_proposal_review(&self) -> Option<(AcpProposalSurface, mpsc::Receiver<()>)> {
        let adapter = self.host.acp_proposals.as_ref().ok()?;
        AcpProposalSurface::mount(adapter, &self.runtime, self.api.workbench())
    }

    /// Accept the trusted account read for the runner's current Gateway and scope.
    pub fn set_acp_proposal_account(
        &self,
        account: &Account,
        gateway: &str,
        accepted: Option<(ExecutionAuthority, AccountGateway)>,
    ) {
        let Ok(adapter) = &self.host.acp_proposals else {
            return;
        };
        // Verify the execution epoch against the backend that owns this account handle.
        let accepted = accepted.filter(|(execution, account)| account.execution_window(execution).is_some());
        {
            let Ok(sign_in) = self.host.sign_in.read() else { return };
            let Ok(scope) = self.host.scope.read() else { return };
            let binding = || {
                let expected = format!("{gateway}|{}", account.org);
                let (execution, composer_account) = accepted.filter(|(execution, composer_account)| {
                    execution.current()
                        && composer_account.current()
                        && composer_account.url() == gateway
                        && sign_in.gateway == gateway
                        && scope.as_str() == expected
                })?;
                let person = account.person_id.as_ref().filter(|id| !id.is_empty())?;
                let organization = account.org_id.clone().filter(|id| !id.is_empty())?;
                let access = DesktopAccess {
                    composer: self.host.mcp_setup.clone(),
                    composer_account,
                    execution,
                };
                Some(AccountBinding::new(
                    expected,
                    local_acp::person_id(person),
                    organization,
                    access,
                ))
            };
            self.update_acp_account(adapter, binding());
        }
        adapter.prepare(&self.runtime);
    }

    pub fn clear_acp_proposal_account(&self) {
        if let Ok(adapter) = &self.host.acp_proposals {
            self.update_acp_account(adapter, None);
        }
    }
}

impl CodeRunner {
    fn watch_acp_sidebar(&self, adapter: &Arc<Adapter>) {
        if !adapter.claims_sidebar_watch() {
            return;
        }
        let adapter = Arc::downgrade(adapter);
        let keep_running = self.keep_running.clone();
        let events = self.host.events();
        let mut history = self.api.workbench().local_acp_history_changes();
        self.runtime.spawn_boxed(async move {
            use futures::StreamExt as _;

            let watch = nexus_task::spawn_blocking(crate::services::wakeups::local_acp_admission_changes)
                .await
                .ok()
                .flatten();
            let (_watcher, mut settings) = watch.unzip();
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
            let mut profile_watcher = None;
            let mut profile_changes = None;
            loop {
                tokio::select! {
                    changed = history.changed() => {
                        if changed.is_err() || events.unbounded_send(CodeEvent::LocalAcpHistoryChanged).is_err() {
                            break;
                        }
                        continue;
                    }
                    _ = interval.tick() => {}
                    change = async {
                        match profile_changes.as_mut() {
                            Some(changes) => futures::StreamExt::next(changes).await,
                            None => std::future::pending().await,
                        }
                    } => {
                        if change.is_none() {
                            profile_changes = None;
                            profile_watcher = None;
                        } else if events.unbounded_send(CodeEvent::LocalAcpHistoryChanged).is_err() {
                            break;
                        }
                        continue;
                    }
                    change = async {
                        match settings.as_mut() {
                            Some(settings) => settings.next().await,
                            None => std::future::pending().await,
                        }
                    } => {
                        if change.is_none() {
                            settings = None;
                        }
                    }
                }
                let Some(adapter) = adapter.upgrade() else { break };
                let keep_running = keep_running.clone();
                let needs_profile_watch = profile_watcher.is_none();
                if let Ok((admission_changed, watch)) = nexus_task::spawn_blocking(move || {
                    let changed = adapter.check_sidebar_admission(keep_running.as_ref());
                    let watch = needs_profile_watch
                        .then(crate::services::wakeups::local_acp_profile_changes)
                        .flatten();
                    (changed, watch)
                })
                .await
                {
                    let watch_started = watch.is_some();
                    if let Some((watcher, changes)) = watch {
                        profile_watcher = Some(watcher);
                        profile_changes = Some(changes);
                    }
                    let event = if admission_changed {
                        Some(CodeEvent::LocalAcpAdmissionChanged)
                    } else {
                        watch_started.then_some(CodeEvent::LocalAcpHistoryChanged)
                    };
                    if let Some(event) = event
                        && events.unbounded_send(event).is_err()
                    {
                        break;
                    }
                }
            }
        });
    }

    pub fn refresh_acp_sidebar_admission(&self) {
        let Ok(adapter) = self.host.acp_proposals.clone() else {
            return;
        };
        let keep_running = self.keep_running.clone();
        let events = self.host.events();
        self.runtime.spawn_blocking_boxed(move || {
            if adapter.check_sidebar_admission(keep_running.as_ref()) {
                let _ = events.unbounded_send(CodeEvent::LocalAcpAdmissionChanged);
            }
        });
    }

    pub(super) fn update_acp_account(&self, adapter: &Arc<Adapter>, account: Option<AccountBinding>) {
        let wb = self.api.workbench();
        let Some(epoch) = adapter.set_account(account, || wb.request_stop_local_acp()) else {
            return;
        };
        self.watch_acp_sidebar(adapter);
        let (wb, adapter, events) = (wb.clone(), adapter.clone(), self.host.events());
        let keep_running = self.keep_running.clone();
        let _ = events.unbounded_send(CodeEvent::LocalAcpAdmissionChanged);
        self.runtime.spawn_boxed(async move {
            if let Err(error) = adapter.clone().transition(wb, epoch).await {
                log::debug!("local ACP account transition: {error}");
            }
            if nexus_task::spawn_blocking(move || adapter.check_sidebar_admission(keep_running.as_ref()))
                .await
                .is_ok_and(|changed| changed)
            {
                let _ = events.unbounded_send(CodeEvent::LocalAcpAdmissionChanged);
            }
        });
    }

    pub(super) fn reopen_local_acp_after_cancelled_update(&self) {
        if let Ok(adapter) = &self.host.acp_proposals {
            adapter.reopen_after_cancelled_update();
        }
    }

    pub(super) async fn drain_local_acp_at_shutdown(&self, wb: &Workbench, update: bool) {
        if let Ok(adapter) = &self.host.acp_proposals {
            adapter.shutdown(wb, update).await;
        }
    }
}

impl GpuiHost {
    pub(super) fn local_acp_owner<T>(&self, action: impl FnOnce(&str, LocalScope) -> T) -> Result<T, String> {
        self.acp_proposals.as_ref().map_err(|_| UNAVAILABLE)?.with_owner(action)
    }

    pub(super) fn local_acp_publication(&self, publish: impl FnOnce(&str, LocalScope)) -> Result<(), String> {
        self.acp_proposals
            .as_ref()
            .map_err(|_| UNAVAILABLE)?
            .with_publication(publish)
    }
}

#[cfg(test)]
mod composer_tests;

#[cfg(all(test, target_os = "linux"))]
pub(super) mod owner_tests;
