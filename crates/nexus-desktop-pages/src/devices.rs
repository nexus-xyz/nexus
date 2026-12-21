//! Devices: the computers and phones signed in to the person's account, and Revoke. This computer's key is the keychain
//! entry `<gateway>#e2e-device` of the service `xyz.nexus.desktop`. It is made the first time the page opens, or at
//! sign-in (`devices/sign_in.rs`).
//!
//! - This device says where this computer stands. When Gateway vouches for the person's devices (`trust: gateway`), the
//!   page registers this computer once (`POST /v1/devices`). A refusal shows with Try again.
//! - All devices lists each device Gateway names. A trusted computer revokes any of them with its signature
//!   (`POST /v1/devices/{id}/revoke`), after a second press.
//! - A revoked computer makes a new key and registers again under its name.

use std::sync::Arc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_client::e2e::{self, DEVICE_SECRET_LEN, DeviceKey};
use serde_json::{Value, json};

use super::{Ctx, Load, Verb, fetch, palette, ui};
use crate::motion;
use crate::palette::Palette;

mod sign_in;
mod view;
pub use sign_in::register_this_computer;
pub(super) use view::build_locked;

/// Whether the settings nav opens this page here (true) or in the browser.
pub const NATIVE: bool = true;

pub fn build(ctx: Ctx, _window: &mut Window, cx: &mut App) -> Option<AnyView> {
    let view = cx.new(|cx| {
        let mut page = DevicesPage::new(ctx);
        page.load_key(cx);
        page.load(cx);
        page
    });
    Some(view.into())
}

/// Whether Gateway vouches for every device the person signs in on: `trust: "gateway"` in `GET /v1/devices`. Any other
/// answer reads as no, and then a second device stays pending.
fn gateway_trusts(directory: &Value) -> bool {
    directory.get("trust").and_then(Value::as_str) == Some("gateway")
}

/// A device in Gateway's directory.
#[derive(Debug, Clone, PartialEq)]
struct Device {
    id: String,
    name: String,
    encryption_key: String,
    signing_key: String,
    /// `pending`, `trusted` or `revoked`.
    state: String,
    created_at: String,
    revoked_at: Option<String>,
}

fn read_devices(value: &Value) -> Vec<Device> {
    let opt = |device: &Value, key: &str| {
        device
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .map(String::from)
    };
    value
        .get("devices")
        .and_then(Value::as_array)
        .map(|devices| {
            devices
                .iter()
                .filter_map(|device| {
                    Some(Device {
                        id: device.get("id")?.as_str()?.to_string(),
                        name: ui::text(device, "name").to_string(),
                        encryption_key: device.get("encryptionKey")?.as_str()?.to_string(),
                        signing_key: device.get("signingKey")?.as_str()?.to_string(),
                        state: device.get("state")?.as_str()?.to_string(),
                        created_at: ui::text(device, "createdAt").to_string(),
                        revoked_at: opt(device, "revokedAt"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Trusted,
    /// Registered, and not trusted by Gateway.
    Pending,
    Revoked,
}

fn status(device: &Device) -> Status {
    match device.state.as_str() {
        "trusted" => Status::Trusted,
        "revoked" => Status::Revoked,
        _ => Status::Pending,
    }
}

/// This device's newest row: the one with its keys.
fn this_device<'a>(devices: &'a [Device], encryption_key: &str, signing_key: &str) -> Option<&'a Device> {
    devices
        .iter()
        .filter(|device| device.encryption_key == encryption_key && device.signing_key == signing_key)
        .max_by_key(|device| iso_ms(&device.created_at).unwrap_or(0))
}

/// Milliseconds since 1970 from an RFC 3339 time (`2026-11-05T12:00:00.123Z`, or with an offset).
fn iso_ms(at: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| at.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let mut rest = at.get(19..)?;
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits: String = fraction.chars().take_while(char::is_ascii_digit).collect();
        millis = format!("{digits:0<3}").get(..3)?.parse::<i64>().ok()?;
        rest = &fraction[digits.len()..];
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = if rest.starts_with('-') { -1 } else { 1 };
            let hours = rest.get(1..3)?.parse::<i64>().ok()?;
            let minutes = rest.get(4..6)?.parse::<i64>().ok()?;
            sign * (hours * 60 + minutes) * 60_000
        }
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + hour * 3600 + minute * 60 + second) * 1000 + millis) - offset)
}

/// Base64url without padding (padding is accepted too), as Gateway sends keys and signatures.
fn b64u_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in text.trim_end_matches('=').bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------- the keychain, as `device_key.rs`

/// The stored key, or a new one made and stored now, and whether it is new. A key the keychain would not give, or an
/// entry that is not a key, reads as an error, never as no key: making a new one would orphan the device the person
/// paired. One call runs at a time: the page and the sign-in's registration can both ask, and must not make two keys.
fn load_or_create(gateway: &str) -> Result<(DeviceKey, bool), String> {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _held = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match stored(gateway)? {
        Some(key) => Ok((key, false)),
        None => {
            let key = DeviceKey::generate();
            crate::keychain::save_device_key(gateway, &e2e::b64u(&key.secret_bytes()[..]))
                .map_err(|error| format!("Nexus did not save this computer's device key: {error}"))?;
            Ok((key, true))
        }
    }
}

/// The stored key, if any, without making one. An entry that is not a key reads as an error.
fn stored(gateway: &str) -> Result<Option<DeviceKey>, String> {
    let Some(text) = crate::keychain::device_key(gateway)? else {
        return Ok(None);
    };
    let bytes = b64u_decode(text.trim()).unwrap_or_default();
    let secret: &[u8; DEVICE_SECRET_LEN] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "The keychain holds a device key Nexus cannot read.".to_string())?;
    Ok(Some(DeviceKey::from_secret_bytes(secret)))
}

/// Delete the key, so the next load makes a new one.
fn forget(gateway: &str) -> Result<(), String> {
    crate::keychain::forget_device_key(gateway)
        .map_err(|error| format!("The keychain did not delete the device key: {error}"))
}

/// Run blocking keychain work off the UI thread.
fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> impl std::future::Future<Output = Result<T, String>> {
    let (send, receive) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        send.send(work()).ok();
    });
    async move { receive.await.map_err(|_| "The keychain did not answer.".to_string())? }
}

// ---------------------------------------------------------------- the page

/// This computer's key, and its public half as Gateway lists it.
#[derive(Clone)]
struct Key {
    key: Arc<DeviceKey>,
    encryption_key: String,
    signing_key: String,
}

impl Key {
    fn new(key: DeviceKey) -> Key {
        Key {
            encryption_key: e2e::b64u(&key.encryption_key()),
            signing_key: e2e::b64u(&key.signing_key()),
            key: Arc::new(key),
        }
    }
}

/// The part of the page an outcome answers. Its line shows under that part, where the person pressed the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Setting up this device, or its new key.
    ThisDevice,
    /// Revoking a device in All devices.
    AllDevices,
}

struct DevicesPage {
    ctx: Ctx,
    /// Whether Gateway vouches for the person's devices, at the last directory read.
    gateway_trusts: bool,
    /// Whether the page registered this computer itself. It tries once: a refusal shows Try again.
    auto_registered: bool,
    key: Load<Key>,
    devices: Load<Vec<Device>>,
    busy: bool,
    /// The last action's outcome, and the part of the page it answers.
    outcome: Option<(Part, String, bool)>,
    /// The device whose Revoke was pressed once.
    confirm_revoke: Option<String>,
}

impl DevicesPage {
    fn new(ctx: Ctx) -> Self {
        Self {
            ctx,
            gateway_trusts: false,
            auto_registered: false,
            key: Load::Loading,
            devices: Load::Loading,
            busy: false,
            outcome: None,
            confirm_revoke: None,
        }
    }

    /// When Gateway vouches for the person's devices, the page registers this computer itself if Gateway does not list
    /// it, or lists it pending (Gateway trusts the same key now), so it does not depend on the sign-in's registration.
    /// It tries once.
    fn register_if_gateway(&mut self, cx: &mut Context<Self>) {
        if !self.gateway_trusts || self.auto_registered || self.busy {
            return;
        }
        let listed = self.me().is_some_and(|me| status(me) != Status::Pending);
        if !matches!((&self.key, &self.devices), (Load::Ready(_), Load::Ready(_))) || listed {
            return;
        }
        if !crate::managed::local_cache(crate::managed::policy()) {
            return;
        }
        self.auto_registered = true;
        self.register(crate::computer_name::desktop_label(), cx);
    }

    /// Try again on a key the keychain refused: the person asked, so it may ask them once more.
    fn retry_key(&mut self, cx: &mut Context<Self>) {
        crate::keychain::retry_device_key(self.ctx.gateway.url());
        self.key = Load::Loading;
        self.load_key(cx);
    }

    fn load_key(&mut self, cx: &mut Context<Self>) {
        let gateway = self.ctx.gateway.url().to_string();
        cx.spawn(async move |this, cx| {
            let key = off_thread(move || load_or_create(&gateway)).await;
            this.update(cx, |page, cx| {
                page.key = match key {
                    Ok((key, _)) => Load::Ready(Key::new(key)),
                    Err(error) => Load::Failed(error.into()),
                };
                page.register_if_gateway(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let request = self.ctx.gateway.query(nexus_client::devices::DEVICES.into());
        super::read(cx, request, |this, answer, cx| {
            match answer {
                Ok(value) => {
                    this.gateway_trusts = gateway_trusts(&value);
                    this.devices = Load::Ready(read_devices(&value));
                }
                // A failed refresh keeps the list read.
                Err(error) if !matches!(this.devices, Load::Ready(_)) => this.devices = Load::Failed(error.into()),
                Err(_) => {}
            }
            this.register_if_gateway(cx);
        });
    }

    fn me(&self) -> Option<&Device> {
        let (Load::Ready(key), Load::Ready(devices)) = (&self.key, &self.devices) else {
            return None;
        };
        this_device(devices, &key.encryption_key, &key.signing_key)
    }

    /// Register this device as `name`.
    fn register(&mut self, name: String, cx: &mut Context<Self>) {
        let Load::Ready(key) = &self.key else {
            return;
        };
        if self.busy {
            return;
        }
        let body = json!({ "name": name, "encryptionKey": key.encryption_key, "signingKey": key.signing_key });
        self.busy = true;
        self.outcome = None;
        let request = self
            .ctx
            .gateway
            .request(Verb::Post, nexus_client::devices::DEVICES.into(), Some(body));
        fetch(cx, request, |this, answer, cx| {
            this.busy = false;
            if let Err(error) = answer {
                this.outcome = Some((
                    Part::ThisDevice,
                    format!("This device wasn't set up: {}", refusal(&error)),
                    true,
                ));
            }
            this.load(cx);
        });
        cx.notify();
    }

    /// A revoked device makes a new key and registers again under its name. The old key would not do:
    /// Gateway answers a known key with its revoked row as it is.
    fn new_key(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let name = self
            .me()
            .map(|me| me.name.clone())
            .unwrap_or_else(crate::computer_name::desktop_label);
        let gateway = self.ctx.gateway.url().to_string();
        self.busy = true;
        self.outcome = None;
        cx.spawn(async move |this, cx| {
            let key = off_thread(move || {
                forget(&gateway)?;
                load_or_create(&gateway)
            })
            .await;
            this.update(cx, |page, cx| {
                page.busy = false;
                match key {
                    Ok((key, _)) => {
                        page.key = Load::Ready(Key::new(key));
                        page.register(name, cx);
                    }
                    Err(error) => {
                        page.outcome = Some((
                            Part::ThisDevice,
                            format!("This device wasn't set up again: {error}"),
                            true,
                        ))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn revoke(&mut self, device_id: String, cx: &mut Context<Self>) {
        if self.confirm_revoke.as_deref() != Some(device_id.as_str()) {
            self.confirm_revoke = Some(device_id);
            cx.notify();
            return;
        }
        self.confirm_revoke = None;
        let (Load::Ready(key), Some(me), Load::Ready(devices)) = (&self.key, self.me(), &self.devices) else {
            return;
        };
        if self.busy {
            return;
        }
        let signature = match e2e::revocation_message(&device_id) {
            Ok(message) => e2e::b64u(&key.key.sign(&message)),
            Err(error) => {
                self.outcome = Some((Part::AllDevices, format!("The device wasn't revoked: {error}"), true));
                cx.notify();
                return;
            }
        };
        let done = if device_id == me.id {
            "This device is revoked.".to_string()
        } else {
            let name = devices
                .iter()
                .find(|device| device.id == device_id)
                .map(|device| device.name.clone())
                .unwrap_or_else(|| "The device".into());
            format!("{name} is revoked.")
        };
        let path = nexus_client::devices::revoke(&device_id);
        let body = json!({ "revokerDeviceId": me.id, "signature": signature });
        self.busy = true;
        self.outcome = None;
        let request = self.ctx.gateway.request(Verb::Post, path, Some(body));
        fetch(cx, request, move |this, answer, cx| {
            this.busy = false;
            this.outcome = Some(match answer {
                Ok(_) => (Part::AllDevices, done, false),
                Err(error) => (
                    Part::AllDevices,
                    format!("The device wasn't revoked: {}", refusal(&error)),
                    true,
                ),
            });
            this.load(cx);
        });
        cx.notify();
    }

    fn cancel_revoke(&mut self, cx: &mut Context<Self>) {
        self.confirm_revoke = None;
        cx.notify();
    }
}

/// Gateway's refusal, for a person.
fn refusal(error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("forbidden") || lower.contains("only the owner") || lower.contains("admins") {
        format!("You do not have permission for this: {error}")
    } else {
        error.to_string()
    }
}

#[cfg(test)]
#[path = "devices/page_tests.rs"]
mod page_tests;

#[cfg(test)]
mod tests {
    use super::{DeviceKey, Status, b64u_decode, e2e, gateway_trusts, iso_ms, read_devices, status, this_device};
    use serde_json::json;

    #[test]
    fn only_trust_gateway_reads_as_gateway_vouching() {
        assert!(gateway_trusts(&json!({ "trust": "gateway", "devices": [] })));
        for other in [
            json!({ "devices": [] }),
            json!({ "trust": "approvals" }),
            json!({ "trust": null }),
            json!({ "trust": "Gateway" }),
            json!({ "trust": true }),
        ] {
            assert!(!gateway_trusts(&other), "{other}");
        }
    }

    #[test]
    fn reads_the_directory_and_finds_this_device() {
        let (first, second) = (DeviceKey::generate(), DeviceKey::generate());
        let row = |id: &str, key: &DeviceKey, state: &str, created_at: &str| {
            json!({ "id": id, "name": id, "encryptionKey": e2e::b64u(&key.encryption_key()),
                "signingKey": e2e::b64u(&key.signing_key()), "state": state, "createdAt": created_at })
        };
        let devices = read_devices(&json!({ "devices": [
            row("dev_first", &first, "trusted", "2026-11-05T10:00:00.250Z"),
            row("dev_old", &second, "revoked", "2026-11-05T10:01:00Z"),
            row("dev_second", &second, "pending", "2026-11-05T10:05:00Z"),
            {"id": "broken"}
        ]}));
        assert_eq!(devices.len(), 3, "a row without keys is dropped");
        let states: Vec<Status> = devices.iter().map(status).collect();
        assert_eq!(states, [Status::Trusted, Status::Revoked, Status::Pending]);
        let mine = this_device(
            &devices,
            &e2e::b64u(&second.encryption_key()),
            &e2e::b64u(&second.signing_key()),
        );
        assert_eq!(
            mine.map(|d| d.id.as_str()),
            Some("dev_second"),
            "the newest row of its keys"
        );
    }

    #[test]
    fn reads_times_and_base64url() {
        assert_eq!(iso_ms("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(iso_ms("2026-11-05T12:00:00+01:00"), iso_ms("2026-11-05T11:00:00Z"));
        assert_eq!(iso_ms("2026-11-05T12:00:00.5Z").unwrap() % 1000, 500);
        assert_eq!(b64u_decode("aGk"), Some(b"hi".to_vec()));
        assert_eq!(b64u_decode("a+b"), None);
    }
}
