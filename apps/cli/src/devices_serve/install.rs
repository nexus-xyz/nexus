//! `nexus devices serve --install` and `--uninstall`: the service at login, as a per-user launchd agent on macOS and a
//! systemd `--user` unit on Linux. Nothing is written on Windows. The file names this binary and the CLI's config file,
//! so the service signs in as the person who installed it.

use std::path::{Path, PathBuf};

/// The launchd label, and the plist's name in `~/Library/LaunchAgents`.
pub const LABEL: &str = "xyz.nexus.cli.serve";
/// The systemd unit, in `~/.config/systemd/user`.
pub const UNIT: &str = "nexus-devices-serve.service";

/// What runs a per-user service here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Launchd,
    Systemd,
}

impl Manager {
    /// This computer's, or None on Windows and other systems.
    pub fn here() -> Option<Manager> {
        if cfg!(target_os = "macos") {
            Some(Manager::Launchd)
        } else if cfg!(target_os = "linux") {
            Some(Manager::Systemd)
        } else {
            None
        }
    }

    /// Where its file goes under `home`.
    pub fn path(self, home: &Path) -> PathBuf {
        match self {
            Manager::Launchd => home.join("Library/LaunchAgents").join(format!("{LABEL}.plist")),
            Manager::Systemd => home.join(".config/systemd/user").join(UNIT),
        }
    }
}

/// What the service runs: this binary, the variables it keeps, and where launchd writes its output.
pub struct Service<'a> {
    pub program: &'a Path,
    /// `NEXUS_CONFIG` and any other variable the person's sign-in depends on, by name.
    pub env: Vec<(&'static str, String)>,
    pub log: &'a Path,
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// A word in a systemd line: quoted, with `\`, `"` and the specifier `%` escaped.
fn systemd_word(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%")
    )
}

/// The file's text for `manager`.
pub fn text(manager: Manager, service: &Service) -> String {
    let program = service.program.to_string_lossy();
    let log = service.log.to_string_lossy();
    match manager {
        Manager::Launchd => {
            let env: String = service
                .env
                .iter()
                .map(|(name, value)| format!("    <key>{name}</key>\n    <string>{}</string>\n", xml(value)))
                .collect();
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>devices</string>
    <string>serve</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
{env}  </dict>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>ThrottleInterval</key>
  <integer>60</integer>
  <key>ProcessType</key>
  <string>Background</string>
  <key>StandardOutPath</key>
  <string>{log}</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"#,
                program = xml(&program),
                log = xml(&log),
            )
        }
        Manager::Systemd => {
            let env: String = service
                .env
                .iter()
                .map(|(name, value)| format!("Environment={}\n", systemd_word(&format!("{name}={value}"))))
                .collect();
            format!(
                "[Unit]\nDescription=Nexus: start sessions on this computer from your phone\n\
                 After=network-online.target\nWants=network-online.target\n\n\
                 [Service]\nExecStart={} devices serve\n{env}Restart=on-failure\nRestartSec=60\n\n\
                 [Install]\nWantedBy=default.target\n",
                systemd_word(&program)
            )
        }
    }
}

/// Writes the file under `home` and answers its path. It starts nothing: [`start`] does.
pub fn write(manager: Manager, home: &Path, service: &Service) -> std::io::Result<PathBuf> {
    let path = manager.path(home);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, text(manager, service))?;
    Ok(path)
}

/// Whether the file is there.
pub fn installed(manager: Manager, home: &Path) -> bool {
    manager.path(home).is_file()
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Could not run {program}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(format!("{program} {} failed: {said}", args.join(" ")))
}

#[cfg(unix)]
fn domain() -> String {
    format!("gui/{}", nix::unistd::getuid())
}

#[cfg(not(unix))]
fn domain() -> String {
    String::new()
}

/// Starts the installed service now. It also starts at each login from now on.
pub fn start(manager: Manager, path: &Path) -> Result<(), String> {
    match manager {
        Manager::Launchd => {
            // A copy loaded before is replaced, so the new file is the one that runs.
            let _ = run("launchctl", &["bootout", &format!("{}/{LABEL}", domain())]);
            run("launchctl", &["bootstrap", &domain(), &path.to_string_lossy()])
        }
        Manager::Systemd => {
            run("systemctl", &["--user", "daemon-reload"])?;
            run("systemctl", &["--user", "enable", "--now", UNIT])
        }
    }
}

/// Stops the service and keeps it from starting at login.
pub fn stop(manager: Manager) -> Result<(), String> {
    match manager {
        Manager::Launchd => run("launchctl", &["bootout", &format!("{}/{LABEL}", domain())]),
        Manager::Systemd => run("systemctl", &["--user", "disable", "--now", UNIT]),
    }
}
