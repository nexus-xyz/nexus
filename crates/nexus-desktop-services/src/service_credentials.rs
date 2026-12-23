//! Select the protected Desktop service profile from this app's settings.

use std::path::{Path, PathBuf};

use nexus_workbench::desktop_service::{OUTSIDE_GRANTS, Prepared, ProtectedPaths};

pub fn paths(data: &Path) -> Result<ProtectedPaths, String> {
    let home = crate::paths::home().ok_or("Nexus could not find your home folder.")?;
    ProtectedPaths::new(&home, data)
        .map_err(|error| format!("Could not locate Desktop's protected credentials. {error}"))
}

/// Only the Desktop service registers this hook. The service already holds the store lock.
pub fn prepare(data: &Path) -> Result<Option<Prepared>, String> {
    nexus_desktop_core::agent_sandbox::enabled()
        .then(|| paths(data)?.prepare())
        .transpose()
}

/// Keep the previous grant registry when the sandbox is off.
pub fn outside_grants(data: &Path, sandbox: bool) -> Result<PathBuf, String> {
    if sandbox {
        paths(data)?.outside_grants()
    } else {
        Ok(data.join(OUTSIDE_GRANTS))
    }
}
