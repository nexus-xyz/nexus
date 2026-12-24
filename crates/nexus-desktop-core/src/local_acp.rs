//! The registry of approved local ACP agents on this computer: where it is, whose it is, and whether the managed policy
//! allows it. The desktop app and the local engine (`nexus-host local`) open the same one.

use std::path::{Path, PathBuf};
use uuid::Uuid;

/// The custom ACP registry, inside the home folder that the agent sandbox closes.
pub const DIR: &str = ".nexus/local-acp";

/// The registry's folder under `home`.
pub fn dir(home: &Path) -> PathBuf {
    home.join(DIR)
}

pub fn person_id(id: &str) -> Uuid {
    use sha2::{Digest, Sha256};
    let hash = Sha256::new()
        .chain_update(b"nexus-desktop-local-acp-person\0")
        .chain_update(id)
        .finalize();
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash[..16]);
    Uuid::from_bytes(bytes)
}

const IDENTITY_ERROR: &str = "The local ACP installation identity is unavailable.";

const DATABASE_ERROR: &str = "The local ACP profile database is unavailable.";

#[cfg(target_os = "macos")]
mod acl;
#[cfg(target_os = "macos")]
pub fn install_registry_acl_check() {
    acl::install();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod storage;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use storage::{installation_directory, installation_in, profile_database_path};

/// The registry in one person's home folder. Each app says which home: a test's is never the person's own.
#[derive(Clone, Debug)]
pub struct Registry {
    #[cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]
    home: Option<PathBuf>,
}

impl Registry {
    /// With no absolute `home`, nothing opens.
    pub fn at(home: Option<PathBuf>) -> Self {
        Self {
            home: home.filter(|home| home.is_absolute()),
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl Registry {
    pub fn installation(&self, _data: &Path) -> Result<Uuid, String> {
        Err(IDENTITY_ERROR.into())
    }

    pub fn current_installation(&self, _data: &Path) -> Result<Uuid, String> {
        Err(IDENTITY_ERROR.into())
    }

    pub fn profile_database(&self) -> Result<PathBuf, &'static str> {
        Err(DATABASE_ERROR)
    }

    pub fn existing_profile_database(&self) -> Result<PathBuf, &'static str> {
        Err(DATABASE_ERROR)
    }
}

pub fn allowed_policy() -> bool {
    // Storage is ready on macOS before Desktop enables custom ACP for accounts.
    if cfg!(target_os = "macos") && !nexus_workbench::local_acp::launch_configured() {
        return false;
    }
    let (policy, path) = crate::settings::managed();
    let default = nexus_client::config::managed_config_path(&|_| None);
    allows_unmanaged_launch(&policy, &path, &default)
}

pub fn allows_unmanaged_launch(policy: &crate::policy::Policy, path: &Path, default: &Path) -> bool {
    policy.allow_local_cache
        && policy.errors.is_empty()
        && policy.forced.is_empty()
        && policy.managed.is_none()
        && policy.organization.is_none()
        && path == default
        && std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

#[cfg(target_os = "linux")]
pub fn check_launch_policy() -> Result<(), String> {
    allowed_policy()
        .then_some(())
        .ok_or_else(|| nexus_workbench::local_acp::UNAVAILABLE.into())
}
