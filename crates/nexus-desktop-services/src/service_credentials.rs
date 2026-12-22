//! Per-store credentials for the sandboxed Desktop service and outside access.

use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const OUTSIDE_GRANTS: &str = "outside-access.json";

/// Find the protected folder without creating it. A window can use this for a service that already runs.
pub fn directory(data: &Path) -> Result<PathBuf, String> {
    let home = crate::paths::home().ok_or("Nexus could not find your home folder.")?;
    directory_in(&home, data).map_err(|error| format!("Could not locate Desktop's protected credentials. {error}"))
}

fn directory_in(home: &Path, data: &Path) -> io::Result<PathBuf> {
    let home = home.canonicalize()?;
    let data = data_identity(data)?;
    Ok(nexus_workbench::secret_files::store_base(
        &home.join(".nexus/desktop-service-state"),
        &data,
    ))
}

fn data_identity(data: &Path) -> io::Result<PathBuf> {
    let mut path = std::path::absolute(data)?;
    let mut missing = Vec::new();
    loop {
        match path.canonicalize() {
            Ok(mut real) => {
                real.extend(missing.into_iter().rev());
                return Ok(real);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let name = path.file_name().ok_or(error)?;
                missing.push(name.to_owned());
                path.pop();
            }
            Err(error) => return Err(error),
        }
    }
}

/// The Desktop service uses this while holding its data-store lock.
pub fn service_directory(data: &Path) -> Result<Option<PathBuf>, String> {
    if !nexus_desktop_core::agent_sandbox::enabled() {
        return Ok(None);
    }
    let dir = directory(data)?;
    prepare(&dir)?;
    let lock = dir.join(nexus_workbench::agent_sandbox::DESKTOP_SERVICE_AUTH_LOCK);
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&lock)
        .map_err(|error| format!("Could not open {}. {error}", lock.display()))?;
    Ok(Some(dir))
}

/// Keep the previous grant registry when the sandbox is off. A protected profile starts with fresh grants.
pub fn outside_grants(data: &Path, sandbox: bool) -> Result<PathBuf, String> {
    let protected = sandbox.then(|| directory(data)).transpose()?;
    outside_grants_at(data, protected.as_deref())
}

fn outside_grants_at(data: &Path, protected: Option<&Path>) -> Result<PathBuf, String> {
    let Some(dir) = protected else {
        return Ok(data.join(OUTSIDE_GRANTS));
    };
    prepare(dir)?;
    Ok(dir.join(OUTSIDE_GRANTS))
}

fn prepare(dir: &Path) -> Result<(), String> {
    use nexus_workbench::agent_sandbox::DESKTOP_SERVICE_AUTH_LOCK;
    // SAFETY: geteuid takes no arguments and does not use pointers.
    let owner = unsafe { libc::geteuid() };
    for folder in dir.ancestors().take(3).collect::<Vec<_>>().into_iter().rev() {
        let result = folder.symlink_metadata().or_else(|error| {
            if error.kind() != io::ErrorKind::NotFound {
                return Err(error);
            }
            nexus_client::config::create_private_dir(folder)?;
            folder.symlink_metadata()
        });
        let mask = if folder.ends_with(".nexus") { 0o022 } else { 0o077 };
        match result {
            Ok(meta) if meta.is_dir() && meta.uid() == owner && meta.mode() & mask == 0 => {}
            _ => {
                return Err(format!(
                    "Nexus cannot use {}. Use a real folder with private permissions.",
                    folder.display()
                ));
            }
        }
    }
    for name in ["token", OUTSIDE_GRANTS, DESKTOP_SERVICE_AUTH_LOCK] {
        let path = dir.join(name);
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() && meta.uid() == owner && meta.nlink() == 1 && meta.mode() & 0o077 == 0 => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            _ => {
                return Err(format!(
                    "Nexus cannot use {}. Use a private regular file with one link.",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandboxed_outside_access_starts_with_fresh_grants() {
        let temp = tempfile::tempdir().expect("credential fixture");
        let data = temp.path().join("data");
        std::fs::create_dir(&data).expect("data folder");
        let old = data.join(OUTSIDE_GRANTS);
        std::fs::write(&old, "legacy grants").expect("legacy registry");
        let profile = directory_in(temp.path(), &data).expect("credential profile");
        let new = outside_grants_at(&data, Some(&profile)).expect("protected registry");
        assert!(new.starts_with(temp.path().join(".nexus")));
        assert!(!new.exists(), "legacy grants are never imported");
        assert_eq!(outside_grants_at(&data, None).expect("legacy registry"), old);
        assert_eq!(
            std::fs::read_to_string(old).expect("legacy grants stay"),
            "legacy grants"
        );
    }

    #[test]
    fn the_credential_profile_follows_the_store_even_before_creation() {
        let temp = tempfile::tempdir().expect("credential fixture");
        let real = temp.path().join("real");
        let link = temp.path().join("linked");
        std::fs::create_dir(&real).expect("store parent");
        std::os::unix::fs::symlink(&real, &link).expect("alias for store parent");
        let profile = |data: &Path| directory_in(temp.path(), data).expect("credential profile");
        assert_eq!(profile(&link.join("one")), profile(&real.join("one")));
        assert_ne!(profile(&real.join("one")), profile(&real.join("two")));
    }
}
