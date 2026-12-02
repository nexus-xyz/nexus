//! Gateway's device routes: the devices that hold a person's keys, their approval and revocation, the organization's
//! recovery key, and who the token belongs to.
//!
//! Not [`crate::device`], which is the device-code sign-in. Each path is named once here. The caller sends the call
//! with its own transport and reads the answer as it always did.

/// `GET`: the person's devices. `POST`: register this device.
pub const DEVICES: &str = "/v1/devices";
/// `GET`: who the signed-in token belongs to, and what they may do.
pub const WHOAMI: &str = "/v1/auth/whoami";
/// `GET`: the organization's recovery key, for an owner.
pub const RECOVERY_KEY: &str = "/v1/orgs/recovery-key";

/// `POST`: approve one device with another's signature. The id goes into the path as it is, as the page always sent it.
pub fn approve(id: &str) -> String {
    format!("{DEVICES}/{id}/approve")
}

/// `POST`: revoke one device. The id goes into the path as it is, as the page always sent it.
pub fn revoke(id: &str) -> String {
    format!("{DEVICES}/{id}/revoke")
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
