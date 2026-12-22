//! A computer registers itself after a sign-in when Gateway vouches for the person's devices (`trust: gateway`), or,
//! in approvals mode, when it is the person's first device: Gateway lists no trusted or revoked device, so it trusts
//! this one at once. The person does not need to open Settings ›
//! Devices: the key is made and registered here. Otherwise approvals change nothing, and the
//! keychain is not read.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::{App, Task};
use nexus_client::e2e::{self, DeviceKey};
use serde_json::json;

use super::{Verb, gateway_trusts, load_or_create, off_thread, read_devices, this_device};
use crate::gateway::account::AccountGateway;

/// What a sign-in did with this computer's registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Registration {
    /// Gateway wants approvals and lists a trusted or revoked device: nothing changed.
    Approvals,
    /// Gateway wants approvals and lists no trusted or revoked device: this computer registered as the first device.
    FirstDevice,
    /// As `FirstDevice`, but Gateway kept it pending (another device became trusted first): it waits for an approval.
    Waiting,
    /// The organization's policy keeps this computer from registering: nothing changed.
    Managed,
    /// Gateway lists this computer's key already, trusted or revoked: nothing changed.
    Listed,
    /// This computer registered now.
    Registered,
}

/// Every window hears a sign-in. One registration runs at a time, so two windows never make two keys.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// After a sign-in: in gateway mode, or as the person's first device, make this computer's key and register it.
#[cfg_attr(test, allow(dead_code))] // The workspace calls it outside tests; tests drive `register`.
pub fn register_this_computer(gateway: AccountGateway, cx: &mut App) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let url = gateway.url().to_string();
    let local_cache = crate::managed::local_cache(crate::managed::policy());
    let registration = register(gateway, local_cache, move || load_or_create(&url), cx);
    cx.spawn(async move |_| {
        if let Err(error) = registration.await {
            eprintln!("nexus-desktop-gpui: this computer did not register: {error}");
        }
        RUNNING.store(false, Ordering::SeqCst);
    })
    .detach();
}

/// Read the directory, and register this computer when Gateway does not list its key: in gateway mode, or in approvals
/// mode as the person's first device. `load_key` gives the stored key or makes one, and says whether it is new; it runs
/// only when this computer may register.
pub(super) fn register(
    gateway: AccountGateway,
    local_cache: bool,
    load_key: impl FnOnce() -> Result<(DeviceKey, bool), String> + Send + 'static,
    cx: &mut App,
) -> Task<Result<Registration, String>> {
    let directory = gateway.request(Verb::Get, nexus_client::devices::DEVICES.into(), None);
    cx.spawn(async move |_| {
        let directory = directory.await?;
        let devices = read_devices(&directory);
        let vouches = gateway_trusts(&directory);
        // The first device: no device is trusted or revoked, so Gateway trusts this one at once.
        if !vouches && devices.iter().any(|device| device.state != "pending") {
            return Ok(Registration::Approvals);
        }
        if !local_cache {
            return Ok(Registration::Managed);
        }
        let (key, _) = off_thread(load_key).await?;
        let encryption_key = e2e::b64u(&key.encryption_key());
        let signing_key = e2e::b64u(&key.signing_key());
        // In gateway mode a key left pending from approvals registers again: Gateway trusts the same key now. A trusted
        // key needs nothing, and a revoked one waits for the person, who revoked it. In approvals mode Gateway answers a
        // listed key with its row as it is, so a listed key registers nothing.
        let listed = this_device(&devices, &encryption_key, &signing_key);
        if listed.is_some_and(|device| !vouches || device.state != "pending") {
            return Ok(Registration::Listed);
        }
        let body = json!({
            "name": crate::computer_name::desktop_label(),
            "encryptionKey": encryption_key,
            "signingKey": signing_key,
        });
        let answer = gateway
            .request(Verb::Post, nexus_client::devices::DEVICES.into(), Some(body))
            .await;
        let answer = answer?;
        Ok(match vouches {
            true => Registration::Registered,
            false if answer.get("state").and_then(serde_json::Value::as_str) == Some("pending") => {
                Registration::Waiting
            }
            false => Registration::FirstDevice,
        })
    })
}

#[cfg(test)]
#[path = "sign_in_tests.rs"]
mod tests;
