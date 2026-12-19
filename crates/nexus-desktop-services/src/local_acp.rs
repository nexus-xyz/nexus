//! Desktop-owned identity and process protection for local ACP.

use std::path::{Path, PathBuf};
use uuid::Uuid;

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

pub fn installation(data: &Path) -> Result<Uuid, String> {
    installation_in(&installation_dir(data, true)?)
}

fn installation_in(dir: &Path) -> Result<Uuid, String> {
    use std::io::Write as _;
    check_private_dir(dir, true)?;
    let path = dir.join("installation");
    match read_id(dir) {
        Ok(id) => return Ok(id),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(IDENTITY_ERROR.into()),
    }
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| IDENTITY_ERROR)?;
    let id = Uuid::new_v4();
    write!(file, "{id}").map_err(|_| IDENTITY_ERROR)?;
    file.as_file().sync_all().map_err(|_| IDENTITY_ERROR)?;
    match file.persist_noclobber(&path) {
        Ok(_) => Ok(id),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            read_id(dir).map_err(|_| IDENTITY_ERROR.into())
        }
        Err(_) => Err(IDENTITY_ERROR.into()),
    }
}

/// Verify the current identity without recreating missing installation data.
pub fn current_installation(data: &Path) -> Result<Uuid, String> {
    let dir = installation_dir(data, false)?;
    check_private_dir(&dir, false)?;
    read_id(&dir).map_err(|_| IDENTITY_ERROR.into())
}

fn installation_dir(data: &Path, create: bool) -> Result<PathBuf, String> {
    use sha2::{Digest, Sha256};

    let data = data.canonicalize().map_err(|_| IDENTITY_ERROR)?;
    let registry = crate::paths::local_acp_dir().ok_or(IDENTITY_ERROR)?;
    check_registry_dir(&registry, create)?;
    // Hash the path bytes so distinct non-UTF-8 names keep distinct identities.
    let hash = Sha256::digest(data.as_os_str().as_encoded_bytes());
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(registry.join(hex))
}

fn read_id(dir: &Path) -> std::io::Result<Uuid> {
    use std::io::Read as _;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(dir.join("installation"))?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || !owner_only(&metadata) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut value = String::new();
    file.take(64).read_to_string(&mut value)?;
    Uuid::parse_str(&value)
        .ok()
        .filter(|id| !id.is_nil())
        .ok_or_else(|| std::io::ErrorKind::InvalidData.into())
}

fn check_registry_dir(dir: &Path, create: bool) -> Result<(), String> {
    let nexus = dir.parent().ok_or(IDENTITY_ERROR)?;
    let home = nexus.parent().ok_or(IDENTITY_ERROR)?;
    if !std::fs::symlink_metadata(home).is_ok_and(|metadata| metadata.is_dir()) {
        return Err(IDENTITY_ERROR.into());
    }

    let metadata = directory(nexus, create).map_err(|_| IDENTITY_ERROR)?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid reads the process identity and does not use any pointers.
        let user = unsafe { libc::geteuid() };
        if metadata.uid() != user || metadata.mode() & 0o022 != 0 {
            return Err(IDENTITY_ERROR.into());
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = metadata;

    check_private_dir(dir, create)
}

fn directory(dir: &Path, create: bool) -> std::io::Result<std::fs::Metadata> {
    use std::io::ErrorKind;

    let metadata = match std::fs::symlink_metadata(dir) {
        Err(error) if create && error.kind() == ErrorKind::NotFound => {
            #[cfg(unix)]
            let result = {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new().mode(0o700).create(dir)
            };
            #[cfg(not(unix))]
            let result = std::fs::create_dir(dir);
            match result {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            std::fs::symlink_metadata(dir)?
        }
        result => result?,
    };
    if !metadata.is_dir() {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(metadata)
}

fn check_private_dir(dir: &Path, create: bool) -> Result<(), String> {
    let metadata = directory(dir, create).map_err(|_| IDENTITY_ERROR)?;
    if !owner_only(&metadata) {
        return Err(format!(
            "Use a directory owned by your account with no group or other access at {}.",
            dir.display()
        ));
    }
    Ok(())
}

fn owner_only(metadata: &std::fs::Metadata) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid reads the process identity and does not use any pointers.
        let user = unsafe { libc::geteuid() };
        metadata.uid() == user && metadata.mode() & 0o077 == 0
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = metadata;
        true
    }
}

const DATABASE_ERROR: &str = "The local ACP profile database is unavailable.";

pub fn profile_database() -> Result<PathBuf, &'static str> {
    profile_database_path(&crate::paths::local_acp_dir().ok_or(DATABASE_ERROR)?, true)
}

pub fn existing_profile_database() -> Result<PathBuf, &'static str> {
    profile_database_path(&crate::paths::local_acp_dir().ok_or(DATABASE_ERROR)?, false)
}

/// Refuse a registry path redirected outside the sandbox's closed folder.
fn profile_database_path(dir: &Path, create: bool) -> Result<PathBuf, &'static str> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

        check_registry_dir(dir, create).map_err(|_| DATABASE_ERROR)?;
        let path = dir.join("profiles.sqlite3");
        if create {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err(DATABASE_ERROR),
            }
        }
        // SAFETY: geteuid reads the process identity and does not use any pointers.
        let user = unsafe { libc::geteuid() };
        for name in [
            "profiles.sqlite3",
            "profiles.sqlite3-journal",
            "profiles.sqlite3-wal",
            "profiles.sqlite3-shm",
        ] {
            match std::fs::symlink_metadata(dir.join(name)) {
                Ok(metadata)
                    if metadata.is_file()
                        && metadata.uid() == user
                        && metadata.nlink() == 1
                        && metadata.mode() & 0o022 == 0 => {}
                Err(error) if name != "profiles.sqlite3" && error.kind() == std::io::ErrorKind::NotFound => {}
                Ok(_) | Err(_) => return Err(DATABASE_ERROR),
            }
        }
        Ok(path)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (dir, create);
        Err(DATABASE_ERROR)
    }
}

pub fn allowed_policy() -> bool {
    let (policy, path) = nexus_desktop_core::settings::managed();
    let default = nexus_client::config::managed_config_path(&|_| None);
    allows_unmanaged_launch(&policy, &path, &default)
}

pub(super) fn allows_unmanaged_launch(
    policy: &nexus_desktop_core::policy::Policy,
    path: &Path,
    default: &Path,
) -> bool {
    policy.allow_local_cache
        && policy.errors.is_empty()
        && policy.forced.is_empty()
        && policy.managed.is_none()
        && policy.organization.is_none()
        && path == default
        && std::fs::symlink_metadata(path).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
}

#[cfg(target_os = "linux")]
pub(super) fn check_launch_policy() -> Result<(), String> {
    allowed_policy()
        .then_some(())
        .ok_or_else(|| nexus_workbench::local_acp::UNAVAILABLE.into())
}

#[cfg(target_os = "linux")]
pub(super) fn prepare_cli_config() -> Option<nexus_desktop_core::agent_cli_config::EmptyConfig> {
    use nexus_desktop_core::agent_cli_config;
    if !agent_cli_config::enabled() {
        return None;
    }
    crate::paths::agent_cli_config_dir()
        .as_deref()
        .and_then(agent_cli_config::EmptyConfig::prepare)
}

#[cfg(test)]
#[path = "local_acp_tests.rs"]
mod tests;
