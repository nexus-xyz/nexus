//! The keys an approval carries (README, Keys at approval), and the app's calls that set this computer up as one of
//! the person's devices (`device_setup.rs`).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use super::device_setup::{NOT_READY, Shown, Standing};
use super::{ApprovalDevice, Backend, Identity};
use crate::{Result, Workbench};

/// Sealing an approval's copies may take this long.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The copies [`Workbench::approval_keys`] sealed for an approval: send `keys` as the approval's `keys`, then call
/// [`ApprovalKeys::approved`] once Gateway took it.
pub struct ApprovalKeys {
    pub keys: Vec<serde_json::Value>,
    sent: Vec<(String, u64)>,
    device: String,
    backend: Arc<dyn Backend>,
    workbench: Workbench,
}

impl ApprovalKeys {
    /// Gateway took the approval: the device holds the versions sent, and the rest go through the backfill now.
    pub fn approved(self) {
        self.backend.approved(&self.device, &self.sent);
        self.workbench.inner.session_sync_wake.notify_one();
    }
}

impl Workbench {
    /// The copies to send with the approval of `device`: this computer's synced threads' keys, the running ones first,
    /// then the most recently updated ([`Backend::approval_keys`]). None without session sync here, and in an
    /// organization that is not end-to-end: the session server holds its sessions, so an approval carries no key.
    pub async fn approval_keys(&self, device: ApprovalDevice) -> Option<ApprovalKeys> {
        let backend = self.inner.host.session_sync()?;
        if !self.persistent()
            || !self.sync_current(backend.as_ref())
            || self.end_to_end_org(backend.identity()) == Some(false)
        {
            return None;
        }
        let order = self.approval_order(backend.identity());
        let sealed = tokio::time::timeout(TIMEOUT, backend.approval_keys(&device, &order))
            .await
            .ok()?
            .ok()?;
        Some(ApprovalKeys {
            keys: sealed.keys,
            sent: sealed.sent,
            device: device.id,
            backend,
            workbench: self.clone(),
        })
    }

    /// The synced threads with keys (ids), the running ones first, then the most recently updated.
    pub(crate) fn approval_order(&self, identity: &Identity) -> Vec<String> {
        let Ok(keyed) = self.store().sync_keyed_targets(identity) else {
            return Vec::new();
        };
        let (running, idle): (Vec<_>, Vec<_>) = keyed.into_iter().partition(|target| self.mid_turn(&target.local));
        running.into_iter().chain(idle).map(|target| target.sync_id).collect()
    }

    /// The backend of the sign-in now, when it has a device directory ([`super::device_setup`]).
    fn setup_backend(&self) -> Result<Arc<dyn Backend>> {
        let backend = self.inner.host.session_sync().ok_or(NOT_READY)?;
        if backend.device_setup().is_none() {
            return Err(NOT_READY.into());
        }
        Ok(backend)
    }

    /// This computer's standing as one of the person's devices.
    pub async fn device_standing(&self) -> Result<Standing> {
        let backend = self.setup_backend()?;
        backend.device_setup().ok_or(NOT_READY)?.standing().await
    }

    /// The person compared `approver`'s code with that device's own screen. Sync and Remote control go on at once.
    pub async fn confirm_device_approver(&self, approver: &str) -> Result<Shown> {
        let backend = self.setup_backend()?;
        let shown = backend
            .device_setup()
            .ok_or(NOT_READY)?
            .confirm_approver(approver)
            .await?;
        self.approver_settled().await;
        Ok(shown)
    }

    /// Carries the confirmation of this computer's approver from another app's key store on this computer
    /// ([`super::device_setup::DeviceSetup::carry_approver`]).
    pub async fn carry_device_approver(&self, from: &Path) -> Result<Option<Shown>> {
        let backend = self.setup_backend()?;
        let carried = backend.device_setup().ok_or(NOT_READY)?.carry_approver(from).await?;
        if carried.is_some() {
            self.approver_settled().await;
        }
        Ok(carried)
    }

    /// The person opted in to Gateway's own device trust on this computer.
    pub async fn trust_gateway_devices(&self) -> Result<()> {
        let backend = self.setup_backend()?;
        backend.device_setup().ok_or(NOT_READY)?.trust_gateway().await?;
        self.approver_settled().await;
        Ok(())
    }

    /// Approves the device that waits with the fingerprint `code`, with copies of this computer's session keys.
    /// Answers its name.
    pub async fn approve_device(&self, code: &str) -> Result<String> {
        let backend = self.setup_backend()?;
        let setup = backend.device_setup().ok_or(NOT_READY)?;
        let pending = setup.pending(code).await?;
        let sealed = self.approval_keys(pending.device.clone()).await;
        let keys = sealed.as_ref().map(|sealed| sealed.keys.clone()).unwrap_or_default();
        setup.approve(&pending, keys).await?;
        if let Some(sealed) = sealed {
            sealed.approved();
        }
        Ok(pending.name)
    }

    /// A trust change made here: the pass that waits for the approver runs now.
    async fn approver_settled(&self) {
        self.inner.session_sync.lock().await.approver_wait = None;
        self.inner.session_sync_wake.notify_one();
    }
}
