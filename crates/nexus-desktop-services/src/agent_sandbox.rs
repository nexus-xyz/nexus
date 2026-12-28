//! Nexus for desktop's side of the agent sandbox (`nexus_host::agent_sandbox`): where its sign-in, its data and its
//! requested secrets are, and the setup of custom ACP agents.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use nexus_desktop_core::agent_sandbox as policy;
use nexus_desktop_core::settings;
use nexus_desktop_mcp::secret_request::FOLDER;
use nexus_host::agent_sandbox::{Places, desktop_closed_folders, desktop_service_files};

use crate::paths::home;

#[cfg(all(test, target_os = "linux"))]
mod local_acp_tests;

/// The folder of the Windows sealed vault (`nexus_desktop_core::sealed_vault`).
pub fn sealed_dir() -> Option<PathBuf> {
    crate::paths::person_dir("local-data", dirs::data_local_dir)
        .map(|dir| dir.join("nexus-desktop-gpui").join("sealed"))
}

/// Where the app keeps requested secrets (`nexus_desktop_core::agent_sandbox::secrets_base`), one folder per session.
/// Use the app's cache folder when there is no home folder.
pub fn secrets_dir() -> PathBuf {
    home()
        .map(|home| policy::secrets_base(&home))
        .unwrap_or_else(|| crate::paths::cache_dir().join(FOLDER))
}

// The background service can receive a different store through --data.
static SERVICE_DATA: OnceLock<PathBuf> = OnceLock::new();

pub fn service_secrets(data: &Path) -> PathBuf {
    let data = SERVICE_DATA.get_or_init(|| data.to_owned());
    remove_old_secret_files(data);
    owned_secrets_dir()
}

fn data() -> Option<PathBuf> {
    SERVICE_DATA.get().cloned().or_else(crate::paths::data_dir)
}

pub fn owned_secrets_dir() -> PathBuf {
    let root = secrets_dir();
    match data() {
        Some(data) => nexus_workbench::secret_files::store_base(&root, &data),
        None => root,
    }
}

/// Deletes the requested secrets that earlier builds kept in the app's cache folder.
pub fn remove_old_secret_files(data: &Path) {
    // Only the default store owns the unscoped cache from earlier builds.
    if crate::paths::data_dir().as_deref() != Some(data) {
        return;
    }
    let app_cache = crate::paths::cache_dir();
    let old = app_cache.join(FOLDER);
    if old == secrets_dir() {
        return;
    }
    remove_unless_linked(app_cache.parent().unwrap_or(&app_cache), &old);
}

/// Removes `dir` with everything in it, unless `root`, `dir` or a folder between them is a link: an agent could have
/// put one there to have another folder deleted. `remove_dir_all` itself does not follow a link inside `dir`.
fn remove_unless_linked(root: &Path, dir: &Path) {
    let linked = dir
        .ancestors()
        .take_while(|folder| folder.starts_with(root))
        .find(|folder| std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.file_type().is_symlink()));
    if let Some(link) = linked {
        log::warn!(
            "agent sandbox: {} is a link, so the old requested-secrets folder {} stays",
            link.display(),
            dir.display()
        );
        return;
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Where the sandbox finds what it closes, read at each launch.
fn places() -> Places {
    let data = data();
    Places {
        home: home(),
        config: cfg!(target_os = "linux")
            .then(|| {
                let config = Path::new("config").join(settings::APP_IDENTIFIER);
                crate::paths::person_dir(config, settings::config_dir)
            })
            .flatten(),
        sealed: sealed_dir(),
        keyring: cfg!(target_os = "linux") && crate::keychain::vault().in_linux_keyring(),
        // The cloud machine keys stay in the default data folder, also for a service with its own.
        closed: crate::paths::data_dir()
            .as_deref()
            .map(desktop_closed_folders)
            .unwrap_or_default(),
        files: data.as_deref().map(desktop_service_files).unwrap_or_default(),
        data,
    }
}

/// First in `main` after the web helpers: installs local launch setup, and with sandboxing on, the shared sandbox.
/// Returns the Windows sandbox launcher's exit code when invoked as a launcher.
pub fn serve() -> Option<i32> {
    if let Some(code) = nexus_host::agent_sandbox::launcher() {
        return Some(code);
    }
    #[cfg(target_os = "macos")]
    nexus_desktop_core::local_acp::install_registry_acl_check();
    #[cfg(target_os = "linux")]
    if crate::config::local_acp_enabled() {
        nexus_workbench::local_acp::install_launch_setup(
            nexus_desktop_core::local_acp::check_launch_policy,
            crate::local_acp::prepare_cli_config,
        );
    }
    nexus_host::agent_sandbox::serve(places);
    None
}

#[cfg(all(test, unix))]
#[path = "agent_sandbox_tests.rs"]
mod tests;
