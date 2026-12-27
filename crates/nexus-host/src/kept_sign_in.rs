//! The sign-in that the engine keeps itself, when an app asks for it (`signInEngine` with `keep`). It signs in with it at
//! its next start, with no app connected ([`crate::own_account`]). So its schedules, its watched pull requests and the
//! turns that a stop cut go on, as with Nexus for desktop.
//!
//! - **The token is in the store of the settings' secrets** ([`crate::own_mcp::vault`]): the Keychain on a Mac, Credential
//!   Manager or the sealed file on Windows, and on Linux the file beside the settings, which the agent sandbox closes.
//!   Only the engine writes it, so the entry is the engine's own on every system. No call of this module shows a dialog.
//! - **One entry for each engine's folder and Gateway** ([`KeptSignIn::account`]). An engine uses only an entry of the
//!   Gateway it was started with (`--gateway`). Without one, it keeps nothing.
//! - **A small file beside the settings says which entry counts**, and has no secret ([`file`]). Agents reach the
//!   engine's own folder, so it is not there: the agent sandbox closes this one. The engine clears it before it deletes
//!   the entry. So a store that does not answer never brings an old account back. When the file cannot be
//!   written, the deletion alone does the same. When both fail, the app hears it as an error.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use nexus_desktop_core::policy::Policy;
use nexus_desktop_core::secrets::Vault;
use nexus_desktop_core::service::unsupported;
use nexus_desktop_core::settings;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::own_account::{Org, Saved, Source};
use crate::server::SignInBody;

pub(crate) struct KeptSignIn {
    vault: Vault,
    file: PathBuf,
    /// Names the engine's folder in the store.
    home: String,
    /// The Gateway the engine was started with.
    gateway: String,
    policy: fn() -> Policy,
    /// Held for a whole change: two apps that sign in at once leave the account of the later one, in both places.
    changes: Mutex<()>,
}

/// The file. `in_use` is false for an entry that the store has yet to delete.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Which {
    gateway: String,
    in_use: bool,
}

/// Why a change stopped before it had its effect.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotDone {
    /// The engine did not take the account.
    Account(String),
    /// The next start may still use the earlier sign-in.
    StillKept(String),
}

/// An entry that the engine no longer uses, and that the store did not delete.
struct Left {
    gateway: String,
    error: String,
}

impl Left {
    fn said(self) -> String {
        format!(
            "Nexus no longer uses the earlier sign-in, but could not delete it from this computer. {}",
            self.error
        )
    }
}

/// The name of the engine whose folder is `home`, in the store and beside the settings that several engines may share.
fn engine(home: &Path) -> String {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let digest = Sha256::digest(home.as_os_str().as_encoded_bytes());
    digest[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The small file of the engine in the folder `home`, on the settings at `settings`. It is at the folder's real path:
/// the agent sandbox on a Mac knows no other, and cannot look up the path of a file that is not there yet.
pub(crate) fn file(home: &Path, settings: &Path) -> PathBuf {
    let folder = settings.parent().unwrap_or(Path::new("."));
    let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    folder.join(format!("engine-sign-in-{}.json", engine(home)))
}

impl KeptSignIn {
    /// For the engine in the folder `home` that was started with `gateway` and the settings at `settings`.
    pub(crate) fn new(vault: Vault, home: &Path, settings: &Path, gateway: String) -> Self {
        // The file's name and place come from real paths, which a folder that is not there yet does not have.
        for folder in [Some(home), settings.parent()].into_iter().flatten() {
            if let Err(error) = nexus_client::config::create_private_dir(folder) {
                eprintln!("nexus-host: {}: {error}", folder.display());
            }
        }
        Self {
            vault,
            file: file(home, settings),
            home: engine(home),
            gateway,
            policy: managed,
            changes: Mutex::new(()),
        }
    }

    fn account(&self, gateway: &str) -> String {
        format!("engine-sign-in {} {gateway}", self.home)
    }

    fn which(&self) -> Result<Option<Which>, String> {
        let bytes = match std::fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("{}: {error}", self.file.display())),
        };
        // A damaged file names no entry.
        Ok(serde_json::from_slice(&bytes).ok())
    }

    fn say(&self, gateway: &str, in_use: bool) -> Result<(), String> {
        let which = Which {
            gateway: gateway.to_owned(),
            in_use,
        };
        let folder = self.file.parent().unwrap_or(Path::new("."));
        nexus_client::config::create_private_dir(folder)
            .and_then(|()| serde_json::to_vec(&which).map_err(std::io::Error::other))
            .and_then(|bytes| nexus_client::config::write_private(&self.file, &bytes))
            .map_err(|error| format!("{}: {error}", self.file.display()))
    }

    fn is_ours(&self, which: &Which) -> bool {
        crate::own_account::same_origin(&self.gateway, &which.gateway)
    }

    /// Whether the store is a file that does not open, so it keeps nothing until the person starts a new one.
    pub(crate) fn store_is_broken(&self) -> bool {
        self.vault.is_broken()
    }

    /// Whether the engine has a sign-in for its next start.
    pub(crate) fn is_kept(&self) -> bool {
        matches!(self.which(), Ok(Some(which)) if which.in_use && self.is_ours(&which))
    }

    /// Runs `apply`, which changes whose engine this is. Then `keep` (a Gateway and its token) is the only sign-in of
    /// the next start; with none, the next start has none. Answers what the store did not do, for the person.
    pub(crate) fn change(
        &self,
        keep: Option<(&str, &str)>,
        apply: impl FnOnce() -> Result<(), String>,
    ) -> Result<Option<String>, NotDone> {
        let _changes = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        let left = self.forget().map_err(NotDone::StillKept)?;
        apply().map_err(NotDone::Account)?;
        if let Some((gateway, token)) = keep {
            if let Err(error) = self.save(gateway, token) {
                return Ok(Some(format!(
                    "Nexus could not save the sign-in, so it signs you out when its engine stops. {error}"
                )));
            }
            // The new token took the place of the old one.
            if left.as_ref().is_some_and(|left| left.gateway == gateway) {
                return Ok(None);
            }
        }
        Ok(left.map(Left::said))
    }

    /// Signs out: `apply` ends the sign-in of this run, whatever the store answers. `Err`: the next start may still use
    /// the kept one.
    pub(crate) fn end(&self, apply: impl FnOnce() -> Result<(), String>) -> Result<Option<String>, NotDone> {
        let _changes = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        let left = self.forget();
        apply().map_err(NotDone::Account)?;
        let left = left.map_err(|error| {
            NotDone::StillKept(format!(
                "Nexus signed you out now, but could not remove the saved sign-in, so its engine may sign in again at \
                 its next start. {error}"
            ))
        })?;
        Ok(left.map(Left::said))
    }

    fn save(&self, gateway: &str, token: &str) -> Result<(), String> {
        let account = self.account(gateway);
        // On a Mac, an engine with another signature may not change its old entry. It may delete it.
        self.vault.set_unasked(&account, token).or_else(|_| {
            self.vault.delete_unasked(&account)?;
            self.vault.set_unasked(&account, token)
        })?;
        self.say(gateway, true).inspect_err(|_| {
            let _ = self.vault.delete_unasked(&account);
        })
    }

    /// `Err`: the sign-in still counts at the next start.
    fn forget(&self) -> Result<Option<Left>, String> {
        let Some(which) = self.which()? else {
            return Ok(None);
        };
        let said = match which.in_use {
            true => self.say(&which.gateway, false),
            false => Ok(()),
        };
        if let Err(error) = self.vault.delete_unasked(&self.account(&which.gateway)) {
            said.map_err(|said| format!("{said} {error}"))?;
            return Ok(Some(Left {
                gateway: which.gateway,
                error,
            }));
        }
        // One that stays says that nothing is in use.
        let _ = std::fs::remove_file(&self.file);
        Ok(None)
    }
}

fn managed() -> Policy {
    settings::managed().0
}

static SERVED: OnceLock<Arc<KeptSignIn>> = OnceLock::new();

/// The engine in this process can keep its sign-in, when an app named its settings and its Gateway. While it has one, it
/// runs with no app connected as long as the person wants it, and the app is still installed.
pub(crate) fn serve(options: &crate::local::Options) {
    let (Some(vault), Some(settings), Some(gateway)) = (
        crate::local::secrets(),
        crate::local::settings(),
        options.gateway.clone(),
    ) else {
        return;
    };
    let kept = Arc::new(KeptSignIn::new(vault.clone(), &options.data, &settings.path, gateway));
    let _ = SERVED.set(kept.clone());
    crate::local::set_own_account(kept.clone());
    let (settings, app) = (settings.clone(), options.app_program.clone());
    crate::lifetime::set_keep_running(Arc::new(move || {
        !kept.is_kept()
            || settings.load().keep_agents_running != Some(false)
                && unsupported(managed().allow_local_cache).is_none()
                && app.as_deref().is_none_or(Path::exists)
    }));
}

pub(crate) fn served() -> Option<&'static Arc<KeptSignIn>> {
    // Called as OnceLock::get: the desktop API inventory reads a method named get as a Gateway call.
    OnceLock::get(&SERVED)
}

impl Source for KeptSignIn {
    fn saved(&self) -> Option<Saved> {
        let _changes = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        let which = self.which().ok().flatten()?;
        if !which.in_use {
            // The store did not delete it before.
            let _ = self.forget();
            return None;
        }
        if !self.is_ours(&which) {
            return None;
        }
        let token = self.vault.get_unasked(&self.account(&which.gateway))?;
        (!token.is_empty()).then(|| Saved {
            gateway: which.gateway,
            token: token.into(),
        })
    }

    /// The accounts, the branch prefix and the MCP servers come from the settings, as for an app's `signInEngine`.
    fn sign_in(&self, saved: &Saved, org: &Org) -> Option<SignInBody> {
        let policy = (self.policy)();
        let allowed = policy.organization.is_none() || policy.may_switch_to(&org.id, org.slug.as_deref());
        allowed.then(|| SignInBody {
            gateway: saved.gateway.clone(),
            token: saved.token.to_string(),
            scope: org.scope(&saved.gateway),
            device_key: None,
            mcp: None,
            accounts: None,
            branch_prefix: None,
        })
    }

    fn ended(&self, saved: &Saved) {
        let _changes = self.changes.lock().unwrap_or_else(PoisonError::into_inner);
        // An app may have signed in again since.
        let token = self.vault.get_unasked(&self.account(&saved.gateway));
        if token.as_deref() == Some(saved.token.as_str())
            && let Err(error) = self.forget()
        {
            eprintln!("nexus-host: the kept sign-in: {error}");
        }
    }

    fn may_remember(&self) -> bool {
        (self.policy)().allow_local_cache
    }
}

#[cfg(test)]
#[path = "kept_sign_in_tests.rs"]
mod tests;
