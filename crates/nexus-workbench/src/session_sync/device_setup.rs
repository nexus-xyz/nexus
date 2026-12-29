//! This computer as one of the person's devices, set up from the app on this computer: where it stands, confirming its
//! approver by its code, following Gateway's own trust after the person opts in, and approving another device by the
//! code that device shows. An app whose engine runs the sessions (nexus-host's `local` mode) has no key store of its
//! own to do this with, so the engine does it for it. Only the person's own app on this computer may ask
//! (`nexus-host`'s `host_device_*` calls). The `Workbench` calls are in `approval.rs`.

use std::path::Path;

use futures::future::BoxFuture;
use serde::Serialize;

use super::approver::Approver;
use super::{ApprovalDevice, DeviceTrust};
use crate::Result;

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
