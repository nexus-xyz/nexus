//! [`DeviceSetup`] for the Gateway backend: what the Devices page of the GPUI app does with its own key store
//! (`nexus-desktop-pages/src/devices`), for an app whose engine holds the key store.

use std::path::Path;

use futures::future::BoxFuture;
use nexus_client::e2e;
use serde_json::{Value, json};

use super::super::approver::{self, Approval, ConfirmError};
use super::super::device_setup::{ApproverState, DeviceSetup, Pending, Shown, Standing, typed_code};
use super::super::keystore::KeyStore;
use super::super::slot::KEYS_FILE;
use super::super::{ApprovalDevice, DeviceTrust};
use super::{GatewayBackend, INVALID_ANSWER, refusal};
use crate::Result;

const NOT_OFFERED: &str = "Nexus doesn't offer to trust your devices for you on this account.";
const NOT_A_CODE: &str = "That isn't a device code. It has 16 letters and digits, shown on the new device.";
const NOT_WAITING: &str = "No device is waiting with that code. Check the code on the new device.";
const TWO_DEVICES: &str = "Two devices have that code. Remove the one you don't know, then try again.";
const OTHER_CODE: &str = "That device's keys don't match the code. Don't approve it.";

fn devices(answer: &Value) -> Result<&[Value]> {
    Ok(answer.get("devices").and_then(Value::as_array).ok_or(INVALID_ANSWER)?)
}

fn failed(error: ConfirmError) -> String {
    error.message().to_string()
}

impl GatewayBackend {
    /// Records the person's confirmation of `approver`, read against `answer`, and lets the next read verify with it.
    fn confirm_in(&self, answer: &Value, approver: &str) -> Result<Shown> {
        let shown =
            approver::confirm(&self.keys, &self.owner, devices(answer)?, &self.device, approver).map_err(failed)?;
        self.directory_changed();
        Ok(shown.into())
    }
}

impl DeviceSetup for GatewayBackend {
    fn standing(&self) -> BoxFuture<'_, Result<Standing>> {
        Box::pin(async move {
            let answer = self.devices_now().await?;
            let followed = self.note_trust(&answer);
            let approver = match approver::approval(&self.keys, &self.owner, devices(&answer)?, &self.device) {
                Ok(Approval::Root) => ApproverState::Root,
                Ok(Approval::Confirmed(shown)) => ApproverState::Confirmed(shown.into()),
                Ok(Approval::Unconfirmed(shown)) => ApproverState::Unconfirmed(shown.into()),
                Err(ConfirmError::NotTrusted) => ApproverState::Untrusted,
                Err(error) => return Err(failed(error)),
            };
            Ok(Standing {
                offered: DeviceTrust::of(&answer).into(),
                followed: followed.into(),
                approver,
            })
        })
    }

    fn confirm_approver<'a>(&'a self, approver: &'a str) -> BoxFuture<'a, Result<Shown>> {
        Box::pin(async move {
            let answer = self.devices_now().await?;
            self.confirm_in(&answer, approver)
        })
    }

    fn carry_approver<'a>(&'a self, from: &'a Path) -> BoxFuture<'a, Result<Option<Shown>>> {
        Box::pin(async move {
            // Only the key store file of an app's data folder, and only one that is there.
            if from.file_name().and_then(|name| name.to_str()) != Some(KEYS_FILE) || !from.is_file() {
                return Ok(None);
            }
            let answer = self.devices_now().await?;
            let listed = devices(&answer)?;
            if !matches!(
                approver::approval(&self.keys, &self.owner, listed, &self.device),
                Ok(Approval::Unconfirmed(_))
            ) {
                return Ok(None);
            }
            // The other store's confirmation counts only for this person (`owner`), for this device (found by this
            // computer's own keys in the list) and for the approver Gateway lists now, with the same keys and a
            // signature that verifies. Nothing else is read from it, and nothing is written there.
            let Ok(theirs) = KeyStore::open_read_only(from) else {
                return Ok(None);
            };
            let Ok(Approval::Confirmed(shown)) = approver::approval(&theirs, &self.owner, listed, &self.device) else {
                return Ok(None);
            };
            drop(theirs);
            self.confirm_in(&answer, &shown.id).map(Some)
        })
    }

    fn trust_gateway(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let answer = self.devices_now().await?;
            if DeviceTrust::of(&answer) != DeviceTrust::Gateway {
                return Err(NOT_OFFERED.into());
            }
            self.keys.trust_gateway(&self.owner)?;
            self.note_trust(&answer);
            self.directory_changed();
            Ok(())
        })
    }

    fn pending<'a>(&'a self, code: &'a str) -> BoxFuture<'a, Result<Pending>> {
        Box::pin(async move {
            let typed = typed_code(code);
            if typed.len() != 16 {
                return Err(NOT_A_CODE.into());
            }
            let answer = self.devices_now().await?;
            let text = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default().to_string();
            // Each pending device whose keys have the typed code: checked here, not by Gateway.
            let mut found: Vec<(Pending, String)> = devices(&answer)?
                .iter()
                .filter(|row| row.get("state").and_then(Value::as_str) == Some("pending"))
                .filter_map(|row| {
                    let (encryption_key, signing_key) = (text(row, "encryptionKey"), text(row, "signingKey"));
                    let encryption = super::trust::key32(&encryption_key)?;
                    let signing = super::trust::key32(&signing_key)?;
                    (e2e::short_code(&e2e::fingerprint(&encryption, Some(&signing))) == typed).then(|| {
                        let pending = Pending {
                            device: ApprovalDevice {
                                id: text(row, "id"),
                                encryption_key,
                                signing_key,
                            },
                            name: text(row, "name"),
                        };
                        (pending, text(row, "createdAt"))
                    })
                })
                .collect();
            let Some((first, _)) = found.first() else {
                return Err(NOT_WAITING.into());
            };
            let keys = (first.device.encryption_key.clone(), first.device.signing_key.clone());
            if found
                .iter()
                .any(|(other, _)| (&other.device.encryption_key, &other.device.signing_key) != (&keys.0, &keys.1))
            {
                return Err(TWO_DEVICES.into());
            }
            // The newest row with those keys.
            found.sort_by(|(_, a), (_, b)| b.cmp(a));
            Ok(found.swap_remove(0).0)
        })
    }

    fn approve<'a>(&'a self, pending: &'a Pending, keys: Vec<Value>) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let device = &pending.device;
            let answer = self.devices_now().await?;
            // This computer approves only as a device the person trusts here: its own chain verifies.
            let me = self.verify_directory(&answer)?.me.id;
            let (Some(encryption), Some(signing)) = (
                super::trust::key32(&device.encryption_key),
                super::trust::key32(&device.signing_key),
            ) else {
                return Err(OTHER_CODE.into());
            };
            let message = e2e::approval_message(&device.id, &encryption, &signing).map_err(|_| OTHER_CODE)?;
            let mut body = json!({
                "approverDeviceId": me,
                "signature": e2e::b64u(&self.device.sign(&message)),
                "keys": keys,
            });
            // This computer's trusted devices and the revocations it remembers, sealed to the new device.
            if let Ok(Some(handover)) = approver::handover(
                &self.keys,
                &self.owner,
                devices(&answer)?,
                &self.device,
                &device.id,
                &device.encryption_key,
            ) {
                body["handover"] = json!(handover);
            }
            self.client
                .post(&nexus_client::devices::approve(&device.id), body)
                .await
                .map_err(|error| match &error {
                    nexus_client::Error::Core(_) => nexus_client::devices::refusal(&error),
                    nexus_client::Error::Transport(_) => refusal(&error),
                })?;
            self.directory_changed();
            Ok(())
        })
    }
}
