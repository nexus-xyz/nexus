//! This computer as one of the person's devices, set up from the app on this computer: where it stands, confirming its
//! approver by its code, following Gateway's own trust after the person opts in, and approving another device by the
//! code that device shows. An app whose engine runs the sessions (nexus-host's `local` mode) has no key store of its
//! own to do this with, so the engine does it for it. Only the person's own app on this computer may ask
//! (`nexus-host`'s `host_device_*` calls).

use std::path::Path;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::Serialize;

use super::approver::Approver;
use super::{ApprovalDevice, Backend, DeviceTrust};
use crate::{Result, Workbench};

/// What the app asks when it has no session sync here: no device key, or the backend is still connecting.
pub const NOT_READY: &str = "This computer isn't connected to your devices yet. Try again in a moment.";

/// [`DeviceTrust`] as the app reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trust {
    Approvals,
    Gateway,
}

impl From<DeviceTrust> for Trust {
    fn from(trust: DeviceTrust) -> Trust {
        match trust {
            DeviceTrust::Approvals => Trust::Approvals,
            DeviceTrust::Gateway => Trust::Gateway,
        }
    }
}

/// A device as the person compares it: its name, and the 16 characters of its fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub id: String,
    pub name: String,
    pub code: String,
}

impl From<Approver> for Shown {
    fn from(approver: Approver) -> Shown {
        Shown {
            id: approver.id,
            name: approver.name,
            code: approver.code,
        }
    }
}

/// Where this computer's approval stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ApproverState {
    /// Gateway does not list this computer as a trusted device.
    Untrusted,
    /// The person's first device: trusted with no approver, so nothing to confirm.
    Root,
    Confirmed(Shown),
    /// Nothing syncs, and no phone sees this computer, until the person confirms this approver by its code.
    Unconfirmed(Shown),
}

/// This computer's standing, read from Gateway now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    /// The trust Gateway's device list names.
    pub offered: Trust,
    /// The trust this computer follows: Gateway's only after the person opted in here (`KeyStore::trust_gateway`).
    pub followed: Trust,
    pub approver: ApproverState,
}

/// A device that waits for approval, checked against the code the person typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub device: ApprovalDevice,
    pub name: String,
}

/// What a backend with a device directory does for [`Workbench`]'s calls below.
pub trait DeviceSetup: Send + Sync {
    fn standing(&self) -> BoxFuture<'_, Result<Standing>>;
    /// Records that the person confirmed `approver` (a device id) by its code. Gateway must list it as this computer's
    /// approver, and its approval must verify ([`super::approver::confirm`]).
    fn confirm_approver<'a>(&'a self, approver: &'a str) -> BoxFuture<'a, Result<Shown>>;
    /// The approver the person confirmed for this same device in the key store at `from`: another app's on this
    /// computer, with the same device key. Recorded here only when this computer's approver is unconfirmed, and the old
    /// store's confirmation is for this person, this device and the approver Gateway lists now. None: nothing to carry.
    fn carry_approver<'a>(&'a self, from: &'a Path) -> BoxFuture<'a, Result<Option<Shown>>>;
    /// The person chose, on this computer, to follow Gateway's own device trust. Refused unless Gateway offers it.
    fn trust_gateway(&self) -> BoxFuture<'_, Result<()>>;
    /// The device that waits for approval with the fingerprint `code`, as the new device shows it.
    fn pending<'a>(&'a self, code: &'a str) -> BoxFuture<'a, Result<Pending>>;
    /// Approves `device` as this computer, signed over the keys checked by [`DeviceSetup::pending`], with `keys`, the
    /// copies of this computer's session keys sealed for it.
    fn approve<'a>(&'a self, device: &'a Pending, keys: Vec<serde_json::Value>) -> BoxFuture<'a, Result<()>>;
}

/// The code as the person typed it: upper case, without spaces or dashes.
pub(crate) fn typed_code(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .flat_map(char::to_uppercase)
        .collect()
}

impl Workbench {
    /// The backend of the sign-in now, when it has a device directory.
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
    /// ([`DeviceSetup::carry_approver`]).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_code_is_read_without_spaces_dashes_or_case() {
        assert_eq!(typed_code(" abcd efgh-ijkl\tmnop "), "ABCDEFGHIJKLMNOP");
    }

    #[test]
    fn the_standing_reads_as_the_app_expects() {
        let standing = Standing {
            offered: Trust::Gateway,
            followed: Trust::Approvals,
            approver: ApproverState::Unconfirmed(Shown {
                id: "dev_a".into(),
                name: "Phone".into(),
                code: "ABCDEFGHIJKLMNOP".into(),
            }),
        };
        assert_eq!(
            serde_json::to_value(&standing).expect("json"),
            serde_json::json!({
                "offered": "gateway",
                "followed": "approvals",
                "approver": { "state": "unconfirmed", "id": "dev_a", "name": "Phone", "code": "ABCDEFGHIJKLMNOP" },
            })
        );
        assert_eq!(
            serde_json::to_value(ApproverState::Root).expect("json"),
            serde_json::json!({ "state": "root" })
        );
    }
}
