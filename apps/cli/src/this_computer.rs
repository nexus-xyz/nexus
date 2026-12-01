//! This computer as one of the person's devices, set up by signing in, as the desktop app's
//! `pages/devices/sign_in.rs` does it. When Gateway vouches for the person's devices (`GET /v1/devices` answers
//! `trust: "gateway"`), the CLI makes this computer's key and registers it with no pairing. `nexus auth login` does
//! it, and so does a `nexus claude` or `nexus codex` run that finds no key. Under approvals nothing is registered here
//! and the keychain is not read: `nexus devices pair` stays the way in.
//!
//! The trust this computer follows is Gateway's, as the key store's pin allows (`KeyStore::settle_trust`), the way the
//! run's engine reads it. A computer that relied on approvals follows Gateway's trust only after the person runs
//! `nexus devices trust gateway`.

use nexus_client::e2e::DeviceKey;
use nexus_workbench::session_sync::approver;
use nexus_workbench::session_sync::{DeviceTrust, KeyStore};
use serde_json::Value;

use crate::Context;
use crate::client::Client;
use crate::error::{CliError, Error, Result};
use crate::json::{a, s};
use crate::style::Style;

/// How long a run waits for Gateway before it starts the agent without registering.
const RUN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// What to run when this computer keeps asking for approvals while Gateway trusts every device.
pub const OPT_IN: &str = "Run `nexus devices trust gateway` to follow Gateway's trust.";

/// The signed-in person's id, when the sign-in is a person's. Session sync and Phone control need one: an API key's
/// sign-in has none.
pub fn person_of(whoami: &Value) -> Option<&str> {
    match (s(whoami, "kind"), s(whoami, "userId")) {
        (Some("person"), Some(user)) if !user.is_empty() => Some(user),
        _ => None,
    }
}

/// `approvals` or `gateway`, as `GET /v1/devices` names them.
pub fn trust_name(trust: DeviceTrust) -> &'static str {
    match trust {
        DeviceTrust::Approvals => "approvals",
        DeviceTrust::Gateway => "gateway",
    }
}

/// Gateway's trust, and the trust this computer follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trust {
    /// What `GET /v1/devices` names.
    pub offered: DeviceTrust,
    /// What this computer follows: Gateway's, as the key store's pin allows.
    pub followed: DeviceTrust,
}

impl Trust {
    /// What a failed read gives: approvals, as the engine reads it.
    pub const APPROVALS: Trust = Trust {
        offered: DeviceTrust::Approvals,
        followed: DeviceTrust::Approvals,
    };

    /// Gateway trusts every device the person signs in on, and this computer keeps asking for approvals until the
    /// person opts in.
    pub fn waits_for_opt_in(self) -> bool {
        self.offered == DeviceTrust::Gateway && self.followed == DeviceTrust::Approvals
    }
}

/// The trust this computer follows for `person` on `gateway`, for an answer of `GET /v1/devices`. It is pinned for the
/// next read, as the run's engine pins it at each read of the list.
pub fn settle(ctx: &Context, gateway: &str, person: &str, directory: &Value) -> Result<Trust> {
    let offered = DeviceTrust::of(directory);
    let store = KeyStore::open(&crate::session_log::keys_path(ctx)).map_err(CliError::new)?;
    let followed = store
        .settle_trust(&approver::owner(gateway, person), offered)
        .map_err(CliError::new)?;
    Ok(Trust { offered, followed })
}

/// [`settle`] with the list read now. Any failure reads as approvals.
pub fn read(core: &Client, ctx: &Context, gateway: &str, person: &str) -> Trust {
    core.get("/v1/devices")
        .ok()
        .and_then(|directory| settle(ctx, gateway, person, &directory).ok())
        .unwrap_or(Trust::APPROVALS)
}

/// The person chose, on this computer, to follow Gateway's device trust.
pub fn trust_gateway(ctx: &Context, gateway: &str, person: &str) -> Result<()> {
    let store = KeyStore::open(&crate::session_log::keys_path(ctx)).map_err(CliError::new)?;
    store
        .trust_gateway(&approver::owner(gateway, person))
        .map_err(|error| CliError::new(error).into())
}

/// What a sign-in did with this computer's registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Registration {
    /// The sign-in is not a person's (an API key): nothing changed. Session sync and Phone control need a person.
    NotAPerson,
    /// Gateway wants approvals: nothing changed. `nexus devices pair` pairs this computer.
    Approvals,
    /// The organization keeps nothing on this computer (`AllowLocalCache`): nothing changed.
    Managed,
    /// Gateway lists this computer's key as revoked. The person revoked it, so nothing changed.
    Revoked,
    /// Gateway trusts this computer: it listed its key already, or the key registered now.
    Trusted { registered: bool, trust: Trust },
}

impl Registration {
    /// Its name in `--json`.
    pub fn name(self) -> &'static str {
        match self {
            Registration::NotAPerson => "not_a_person",
            Registration::Approvals => "approvals",
            Registration::Managed => "managed",
            Registration::Revoked => "revoked",
            Registration::Trusted { trust, .. } if trust.waits_for_opt_in() => "waits_for_trust",
            Registration::Trusted { .. } => "trusted",
        }
    }
}

/// What [`register`] found, and this computer's key when Gateway trusts it.
pub struct Registered {
    pub registration: Registration,
    pub key: Option<DeviceKey>,
}

/// After a person signs in: in gateway mode, make this computer's key and register it when Gateway does not list it.
/// A key left pending from approvals registers again: Gateway trusts the same key now. A trusted key needs nothing,
/// and a revoked one waits for the person, who revoked it. `local_cache` is the managed `AllowLocalCache`.
pub fn register(core: &Client, ctx: &Context, gateway: &str, name: &str, local_cache: bool) -> Result<Registered> {
    let nothing = |registration| {
        Ok(Registered {
            registration,
            key: None,
        })
    };
    let whoami = core.get("/v1/auth/whoami")?;
    let Some(person) = person_of(&whoami) else {
        return nothing(Registration::NotAPerson);
    };
    let directory = core.get("/v1/devices")?;
    if DeviceTrust::of(&directory) != DeviceTrust::Gateway {
        return nothing(Registration::Approvals);
    }
    if !local_cache {
        return nothing(Registration::Managed);
    }
    let (key, _) = crate::device_key::load_or_create(ctx, gateway)?;
    let listed = a(&directory, "devices")
        .iter()
        .find(|device| crate::devices::is_mine(device, &key))
        .map(crate::devices::status);
    let registered = match listed.as_deref() {
        Some("trusted") => false,
        Some("revoked") => return nothing(Registration::Revoked),
        _ => {
            crate::devices::register_key(core, name, &key)?;
            true
        }
    };
    let trust = settle(ctx, gateway, person, &directory)?;
    Ok(Registered {
        registration: Registration::Trusted { registered, trust },
        key: Some(key),
    })
}

/// An error as one line, for a step that does not stop the command.
fn describe(error: &Error) -> String {
    match error {
        Error::Core(core) => core.message.clone(),
        Error::Cli(cli) => cli.message.clone(),
        Error::Transport(transport) => format!("{transport:?}"),
    }
}

/// The line `nexus auth login` prints for what it did with this computer, if any. `has_key`: this computer kept a
/// key before, so under approvals it is paired already and needs no hint.
pub fn sign_in_line(style: &Style, outcome: &Result<Registered>, has_key: bool) -> Option<String> {
    let registration = match outcome {
        Ok(registered) => registered.registration,
        Err(error) => {
            return Some(format!(
                "{} This computer did not register for session sync ({}). Run {} to try again.",
                style.warn,
                describe(error).trim_end_matches('.'),
                style.cyan("nexus devices pair")
            ));
        }
    };
    Some(match registration {
        Registration::NotAPerson => return None,
        Registration::Approvals if has_key => return None,
        Registration::Approvals => format!(
            "{} Your organization approves new devices. Run {} to sync this computer's sessions.",
            style.info,
            style.cyan("nexus devices pair")
        ),
        Registration::Managed => format!(
            "{} Session sync is off on this computer: your organization keeps nothing here (AllowLocalCache).",
            style.info
        ),
        Registration::Revoked => format!(
            "{} This computer's device key is revoked. Run {} to register a new one.",
            style.warn,
            style.cyan("nexus devices pair")
        ),
        Registration::Trusted { trust, .. } if trust.waits_for_opt_in() => format!(
            "{} This computer keeps asking for approvals, and Gateway now trusts every device you sign in on. {OPT_IN}",
            style.warn
        ),
        Registration::Trusted { .. } => format!(
            "{} This computer is a trusted device. Its `nexus claude` and `nexus codex` sessions sync, and your phone can reach them.",
            style.ok
        ),
    })
}

/// A run found no key: in gateway mode, register this computer now, as a sign-in does. None when the run cannot sync,
/// and `say` gets one line. The caller checked `AllowLocalCache` already.
pub fn for_run(ctx: &Context, gateway: &str, api_key: &str, say: &dyn Fn(&str)) -> Option<DeviceKey> {
    let core = crate::cli::cli_client_with_timeout(gateway, Some(api_key), RUN_TIMEOUT);
    let registered = match register(&core, ctx, gateway, &crate::devices::device_name(ctx), true) {
        Ok(registered) => registered,
        Err(error) => {
            say(&format!(
                "Session sync: this computer did not register ({}). Run `nexus devices pair` to try again.",
                describe(&error).trim_end_matches('.')
            ));
            return None;
        }
    };
    match registered.registration {
        Registration::Trusted {
            registered: made,
            trust,
        } => {
            if trust.waits_for_opt_in() {
                say(&format!(
                    "Session sync: this computer keeps asking for approvals, and Gateway now trusts every device you sign in on. {OPT_IN}"
                ));
            } else if made {
                say("Session sync: this computer registered as a trusted device.");
            }
            registered.key
        }
        Registration::Approvals => {
            say("Session sync: this computer is not paired yet. Run `nexus devices pair` to sync your sessions.");
            None
        }
        Registration::NotAPerson => {
            say("Session sync: off. It needs a person's sign-in (`nexus auth login`), not an API key.");
            None
        }
        Registration::Managed => {
            say("Session sync: off here, because your organization keeps nothing on this computer (AllowLocalCache).");
            None
        }
        Registration::Revoked => {
            say("Session sync: this computer's device key is revoked. Run `nexus devices pair` to register a new one.");
            None
        }
    }
}
