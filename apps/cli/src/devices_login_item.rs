//! `nexus devices serve --uninstall`: removes the login item that an earlier version installed for the removed
//! `nexus devices serve`: a per-user launchd agent on macOS, a systemd `--user` unit on Linux.

use std::path::{Path, PathBuf};

use serde_json::json;

use crate::cli::Cmd;
use crate::error::{CliError, Result};

/// The launchd label, and the plist's name in `~/Library/LaunchAgents`.
const LABEL: &str = "xyz.nexus.cli.serve";
/// The systemd unit, in `~/.config/systemd/user`.
const UNIT: &str = "nexus-devices-serve.service";

/// What runs a per-user service here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manager {
    Launchd,
    Systemd,
}

impl Manager {
    /// This computer's, or None on Windows and other systems.
    fn here() -> Option<Manager> {
        if cfg!(target_os = "macos") {
            Some(Manager::Launchd)
        } else if cfg!(target_os = "linux") {
            Some(Manager::Systemd)
        } else {
            None
        }
    }

    /// Where its file is under `home`.
    fn path(self, home: &Path) -> PathBuf {
        match self {
            Manager::Launchd => home.join("Library/LaunchAgents").join(format!("{LABEL}.plist")),
            Manager::Systemd => home.join(".config/systemd/user").join(UNIT),
        }
    }

    /// Stops the service and keeps it from starting at login. A service that does not run is stopped already.
    fn stop(self) {
        let target;
        let (program, args): (&str, Vec<&str>) = match self {
            Manager::Launchd => {
                target = format!("{}/{LABEL}", domain());
                ("launchctl", vec!["bootout", &target])
            }
            Manager::Systemd => ("systemctl", vec!["--user", "disable", "--now", UNIT]),
        };
        let _ = std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .output();
    }
}

#[cfg(unix)]
fn domain() -> String {
    format!("gui/{}", nix::unistd::getuid())
}

#[cfg(not(unix))]
fn domain() -> String {
    String::new()
}

pub(crate) fn uninstall_command(cmd: &Cmd) -> Result<i32> {
    let Some(manager) = Manager::here() else {
        return Err(CliError::new("Nothing to uninstall: starting at login is for macOS and Linux.").into());
    };
    let path = manager.path(&nexus_client::config::home_dir(&cmd.ctx.env_fn()));
    let was = remove_service(&path, || manager.stop())?;
    if cmd.json {
        return Ok(cmd.print(&json!({ "installed": false, "removed": was, "path": path })));
    }
    if was {
        cmd.out(format!(
            "{} `nexus devices serve` no longer starts at login, and it stopped.",
            cmd.style.ok
        ));
    } else {
        cmd.out(format!("{} `nexus devices serve` was not installed.", cmd.style.info));
    }
    Ok(0)
}

/// Stops the service and removes its file at `path`. Whether there was one.
fn remove_service(path: &Path, stop: impl FnOnce()) -> Result<bool> {
    if !path.is_file() {
        return Ok(false);
    }
    stop();
    std::fs::remove_file(path)
        .map_err(|error| CliError::new(format!("Could not remove {}: {error}", path.display())))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uninstall_stops_the_login_item_and_removes_its_file() {
        let home = std::env::temp_dir().join(format!("nexus-serve-home-{}", uuid::Uuid::new_v4()));
        for manager in [Manager::Launchd, Manager::Systemd] {
            let path = manager.path(&home);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
            std::fs::write(&path, "installed").expect("installed");
            let mut stops = 0;
            assert!(remove_service(&path, || stops += 1).expect("removed"));
            assert!(!path.exists());
            assert!(!remove_service(&path, || stops += 1).expect("already gone"));
            assert_eq!(stops, 1, "nothing stops when nothing is installed");
        }
        let _ = std::fs::remove_dir_all(home);
    }
}
