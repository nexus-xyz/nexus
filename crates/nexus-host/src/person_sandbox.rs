//! The person's sandbox settings in a local engine that an app other than Nexus for desktop starts. Desktop's binary
//! sets both before it runs the service, and then nothing here applies. A server's host has neither setting.
//!
//! - The agent sandbox (`NEXUS_DESKTOP_AGENT_SANDBOX`), the one Desktop uses ([`crate::agent_sandbox`]). It closes this
//!   engine's token, socket and session store, Desktop's own, and the folders that the app named (`--close`). On Linux and Windows it
//!   also closes the folder of the named settings (`--settings`). An agent that cannot start in the sandbox does not
//!   start, and its session says why. The saved sessions stay readable.
//! - Antigravity's Sandbox switch (Settings, Agents), read from the shared `settings.json` each time agy starts.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nexus_desktop_core::secrets::Vault;
use nexus_desktop_core::{agent_sandbox as policy, settings};
use nexus_workbench::{accounts, secret_files};

use crate::agent_sandbox::{self, Places, desktop_closed_folders, desktop_service_files, store_files};
use crate::local::Options;

/// Applies both settings to this process, before it serves. What the app's binary set first stays.
pub(crate) fn apply(options: &Options) {
    if !agent_sandbox::served() {
        let named = options.clone();
        agent_sandbox::serve(move || places(&named, home()));
        if policy::enabled() {
            // The sandbox opens to a session its own secrets only, in this folder.
            secret_files::clear_files(&options.data.join(crate::SERVICE_SECRETS));
            crate::local::set_desktop_secrets(|data| match home() {
                Some(home) => secret_files::store_base(&policy::secrets_base(&home), data),
                None => data.join(crate::SERVICE_SECRETS),
            });
        }
    }
    crate::local::set_antigravity_sandbox(Arc::new(|| {
        shared_settings().is_some_and(|path| antigravity_sandboxed(&path))
    }));
}

/// The settings that this engine was started with (`--settings`), else those of the Nexus app on this computer.
fn shared_settings() -> Option<PathBuf> {
    let named = crate::local::settings().map(|file| file.path.clone());
    named.or_else(|| settings::config_dir().map(|dir| settings::path(&dir)))
}

fn home() -> Option<PathBuf> {
    let home = nexus_client::config::home_dir(&|name| std::env::var(name).ok());
    home.is_absolute().then_some(home)
}

/// Where this engine's own things are, Desktop's, and what the app named.
fn places(options: &Options, home: Option<PathBuf>) -> Places {
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut files = vec![options.paths().token()];
    files.extend(store_files(&options.data));
    if cfg!(unix) {
        files.push(options.socket.clone());
        // Elsewhere its folder is closed. On a Mac the settings' folder stays open.
        files.extend(options.kept_sign_in().filter(|_| cfg!(target_os = "macos")));
    }
    let mut closed = options.closed.clone();
    closed.extend(options.settings_folder().map(Path::to_path_buf));
    if let Some(data) = accounts::desktop_data_dir(home.as_deref(), &env) {
        files.extend(desktop_service_files(&data));
        if data != options.data {
            files.extend(store_files(&data));
        }
        closed.extend(desktop_closed_folders(&data));
    }
    Places {
        home,
        data: Some(options.data.clone()),
        config: cfg!(target_os = "linux").then(settings::config_dir).flatten(),
        sealed: None,
        keyring: options.secret_service || crate::local::secrets().is_some_and(Vault::in_linux_keyring),
        closed,
        files,
    }
}

/// The switch in the settings file at `path`. A file that does not read may hold a switch that is on, so agy then runs
/// in its sandbox.
fn antigravity_sandboxed(path: &Path) -> bool {
    match settings::read_for_update(path) {
        Ok(settings) => settings.antigravity_sandboxed(),
        Err(reason) => {
            eprintln!("nexus-host: Antigravity runs with its sandbox on. {reason}");
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_closes_the_token_the_socket_and_each_folder_the_app_named() {
        let root = tempfile::tempdir().expect("a folder");
        let at = |name: &str| root.path().join(name);
        let args = [
            ("--data", at("data")),
            ("--socket", at("s.sock")),
            ("--close", at("sign-in")),
            ("--close", at("browser")),
            ("--settings", at("config/settings.json")),
        ];
        let args: Vec<String> = args
            .into_iter()
            .flat_map(|(flag, path)| [flag.to_string(), path.to_string_lossy().into_owned()])
            .collect();
        let options = Options::from_args(&args).expect("options");

        let places = places(&options, Some(at("home")));

        let mut closed = vec![at("sign-in"), at("browser")];
        // Linux keeps the values of the person's MCP servers beside the settings.
        closed.extend(cfg!(target_os = "linux").then(|| at("config")));
        // Desktop's cloud machine keys.
        let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let desktop = accounts::desktop_data_dir(Some(at("home").as_path()), &env).expect("Desktop's data folder");
        closed.push(desktop.join(nexus_credentials::machine_ssh_key::FOLDER));
        assert_eq!(places.closed, closed);
        assert!(places.files.contains(&options.paths().token()));
        // On Windows the engine listens on a port, and only the token opens it.
        assert_eq!(places.files.contains(&at("s.sock")), cfg!(unix));
        let kept = options.kept_sign_in().expect("beside the settings");
        let closed = places.closed.iter().any(|folder| kept.starts_with(folder)) || places.files.contains(&kept);
        assert_eq!(closed, cfg!(unix), "Windows closes it when the sandbox is on");
    }

    #[test]
    fn the_sandbox_closes_this_engines_session_store_and_desktops() {
        let root = tempfile::tempdir().expect("a folder");
        let data = root.path().join("data");
        let args = [("--data", data.clone()), ("--socket", root.path().join("s.sock"))];
        let args: Vec<String> = args
            .into_iter()
            .flat_map(|(flag, path)| [flag.to_string(), path.to_string_lossy().into_owned()])
            .collect();
        let options = Options::from_args(&args).expect("options");
        let home = root.path().join("home");

        let places = places(&options, Some(home.clone()));

        let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let desktop = accounts::desktop_data_dir(Some(home.as_path()), &env).expect("Desktop's data folder");
        for folder in [&data, &desktop] {
            for file in store_files(folder) {
                assert!(places.files.contains(&file), "{} stays open", file.display());
            }
        }
    }

    #[test]
    fn agy_runs_in_its_sandbox_when_the_settings_do_not_read() {
        let dir = tempfile::tempdir().expect("a folder");
        let file = settings::path(dir.path());
        assert!(!antigravity_sandboxed(&file), "no settings yet: off");
        std::fs::write(&file, "{ not json").expect("write");
        assert!(antigravity_sandboxed(&file));
    }
}
