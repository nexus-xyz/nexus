//! Starting the machine's headless Chromium for one session. The image already has two: Chrome, which the Playwright
//! server in `mcp.json` uses, and Playwright's Chromium under `~/.nexus/browsers/`. No browser is downloaded.
//!
//! The browser runs as the host's own user, never as root, with its sandbox on. Its profile is a new, empty folder that
//! goes with it: no cookies of the person's are in it. The host talks to it over a pair of pipes that no other process
//! has, never over a port. Only on Windows, where a program cannot get such pipes by number, it is a port on loopback
//! that the browser picks and writes to `DevToolsActivePort` in the profile.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use futures::future::BoxFuture;
use tokio::io::AsyncReadExt as _;

use super::devtools::Devtools;

/// The variable that names the browser's program, over the search.
pub(crate) const PROGRAM_VAR: &str = "NEXUS_BROWSER";
/// Programs on `PATH`, in order.
const ON_PATH: [&str; 4] = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
/// The viewport an agent's screenshot shows.
pub(crate) const WIDTH: u32 = 1280;
pub(crate) const HEIGHT: u32 = 800;
/// How long the browser has to be ready.
const START_WAIT: Duration = Duration::from_secs(15);
/// How much of a browser's error output is kept, to say why it stopped.
const SAID_KEPT: usize = 16 * 1024;

/// A started browser: its DevTools connection, and its process when the host started one.
pub(crate) struct Launched {
    pub devtools: Devtools,
    pub process: Option<tokio::process::Child>,
}

/// Starts a browser with its profile in a folder (tests start none).
pub(crate) trait Launch: Send + Sync {
    fn launch(&self, profile: PathBuf) -> BoxFuture<'static, Result<Launched, String>>;
}

/// The real one: the Chromium of the machine it runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chromium {
    CloudMachine,
    /// The person's computer, in the app's own service.
    ThisComputer,
}

impl Chromium {
    fn missing(self) -> &'static str {
        match self {
            Chromium::CloudMachine => NO_BROWSER,
            Chromium::ThisComputer => NO_BROWSER_HERE,
        }
    }

    /// Why a browser that ended with `status` before it was ready did so, from what it `said`.
    pub(crate) fn stopped(self, status: std::process::ExitStatus, said: &str) -> String {
        if !said.contains("No usable sandbox") {
            return format!("The machine's browser stopped at start ({status}).");
        }
        match self {
            Chromium::CloudMachine => NO_SANDBOX,
            Chromium::ThisComputer => NO_SANDBOX_HERE,
        }
        .into()
    }
}

impl Launch for Chromium {
    fn launch(&self, profile: PathBuf) -> BoxFuture<'static, Result<Launched, String>> {
        let kind = *self;
        Box::pin(async move {
            // Cloud machines run Linux; Windows has no root to refuse.
            #[cfg(unix)]
            if nix::unistd::geteuid().is_root() {
                return Err("The machine's browser does not run as root.".into());
            }
            let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
            let program = program(
                std::env::var_os(PROGRAM_VAR).map(PathBuf::from),
                std::env::var_os("PATH").unwrap_or_default(),
                installed(&home),
                &home,
            )
            .ok_or(kind.missing())?;
            let mut command = command(&program, &profile);
            command.stderr(std::process::Stdio::piped()).kill_on_drop(true);
            let mut process = command
                .spawn()
                .map_err(|error| format!("The machine's browser did not start: {error}"))?;
            let said = Arc::new(Mutex::new(Vec::new()));
            let reading = process
                .stderr
                .take()
                .map(|stderr| nexus_task::spawn(read(stderr, said.clone())));
            if let Some(devtools) = ready(&mut process, &profile).await {
                return Ok(Launched {
                    devtools,
                    process: Some(process),
                });
            }
            // One that stops closes its side a moment before it is gone.
            if let Ok(Ok(status)) = tokio::time::timeout(Duration::from_secs(1), process.wait()).await {
                // A process it left behind may still hold the pipe.
                if let Some(reading) = reading {
                    let _ = tokio::time::timeout(Duration::from_secs(1), reading).await;
                }
                let said = said.lock().unwrap_or_else(PoisonError::into_inner);
                return Err(kind.stopped(status, &String::from_utf8_lossy(&said)));
            }
            let _ = process.kill().await;
            Err("The machine's browser did not start in time.".into())
        })
    }
}

/// Moves the shell's input and output to the numbers where Chromium looks for its pipes, 3 and 4, and becomes the
/// browser.
#[cfg(unix)]
const ON_PIPES: &str = r#"exec 3<&0 4>&1 </dev/null >/dev/null; exec "$@""#;

#[cfg(unix)]
pub(crate) fn command(program: &Path, profile: &Path) -> tokio::process::Command {
    let mut command = nexus_workbench::process::async_command("/bin/sh");
    command
        .args(["-c", ON_PIPES, "sh"])
        .arg(program)
        .args(arguments(profile))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    command
}

#[cfg(windows)]
fn command(program: &Path, profile: &Path) -> tokio::process::Command {
    let mut command = nexus_workbench::process::async_command(program);
    command
        .args(arguments(profile))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null());
    command
}

/// The connection to `process`, once it answers. None: it stopped, or took too long.
#[cfg(unix)]
pub(crate) async fn ready(process: &mut tokio::process::Child, _profile: &Path) -> Option<Devtools> {
    let devtools = Devtools::over_pipes(process.stdin.take()?, process.stdout.take()?);
    let answered = devtools
        .call_within(START_WAIT, None, "Browser.getVersion", serde_json::json!({}))
        .await;
    answered.is_ok().then_some(devtools)
}

#[cfg(windows)]
async fn ready(process: &mut tokio::process::Child, profile: &Path) -> Option<Devtools> {
    let started = std::time::Instant::now();
    while started.elapsed() < START_WAIT && matches!(process.try_wait(), Ok(None)) {
        let url = std::fs::read_to_string(profile.join("DevToolsActivePort"))
            .ok()
            .and_then(|text| active_port(&text));
        if let Some(url) = url {
            return Devtools::connect(&url).await.ok();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    None
}

/// Reads all a browser writes to its error output, so that it never waits on a full pipe, and keeps the start.
async fn read(mut stderr: tokio::process::ChildStderr, said: Arc<Mutex<Vec<u8>>>) {
    let mut part = [0; 4096];
    while let Ok(count @ 1..) = stderr.read(&mut part).await {
        let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
        if said.len() < SAID_KEPT {
            said.extend_from_slice(&part[..count]);
        }
    }
}

/// Linux may not let a browser it does not know make its sandbox, and the host never starts one without it.
const NO_SANDBOX: &str = "This cloud machine does not let its Chrome or Chromium use its sandbox, so the browser \
                          tools do not work here. Go on without the browser.";
const NO_SANDBOX_HERE: &str = "The Nexus app is closed, and this computer does not let the Chrome or Chromium that \
                               Nexus found use its sandbox. Go on without the browser, or ask the person to open \
                               Nexus.";
pub(crate) const NO_BROWSER: &str = "This cloud machine has no Chrome or Chromium for the browser tools.";
/// On the person's computer, while the app that has a browser of its own is closed.
pub(crate) const NO_BROWSER_HERE: &str = "The Nexus app is closed, and this computer has no Chrome or Chromium for \
                                          the browser tools. Go on without the browser, or ask the person to open \
                                          Nexus.";

/// The browser's flags: headless, the profile, how the host reaches it, and a fixed viewport.
pub(crate) fn arguments(profile: &Path) -> Vec<String> {
    let reached: &[&str] = if cfg!(windows) {
        &["--remote-debugging-address=127.0.0.1", "--remote-debugging-port=0"]
    } else {
        &["--remote-debugging-pipe"]
    };
    let mut flags: Vec<String> = reached.iter().map(ToString::to_string).collect();
    flags.extend([
        "--headless=new".into(),
        format!("--user-data-dir={}", profile.display()),
        format!("--window-size={WIDTH},{HEIGHT}"),
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "--disable-background-networking".into(),
        "--disable-sync".into(),
        "--disable-dev-shm-usage".into(),
        // The profile is empty and goes with the browser: it needs no key from the person's keychain.
        "--password-store=basic".into(),
        "--use-mock-keychain".into(),
        "about:blank".into(),
    ]);
    flags
}

/// The program to start: `named` (the variable's) when it is a file, else the first of [`ON_PATH`] on `path`, else an
/// [`installed`] one, else
/// Playwright's Chromium under `home`'s `.nexus/browsers/` (the newest).
pub(crate) fn program(
    named: Option<PathBuf>,
    path: std::ffi::OsString,
    installed: Vec<PathBuf>,
    home: &Path,
) -> Option<PathBuf> {
    if let Some(named) = named.filter(|named| named.is_file()) {
        return Some(named);
    }
    for name in ON_PATH {
        if let Some(found) = std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
        {
            return Some(found);
        }
    }
    if let Some(found) = installed.into_iter().find(|candidate| candidate.is_file()) {
        return Some(found);
    }
    let mut builds: Vec<PathBuf> = std::fs::read_dir(home.join(".nexus/browsers"))
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|dir| {
            dir.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("chromium-"))
        })
        .collect();
    builds.sort();
    builds.into_iter().rev().find_map(|build| {
        ["chrome-linux64/chrome", "chrome-linux/chrome"]
            .into_iter()
            .map(|inner| build.join(inner))
            .find(|candidate| candidate.is_file())
    })
}

/// Where Chrome and Chromium install on a Mac or on Windows, which put neither on `PATH`.
fn installed(home: &Path) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        let apps = [
            "Google Chrome.app/Contents/MacOS/Google Chrome",
            "Chromium.app/Contents/MacOS/Chromium",
        ];
        return [PathBuf::from("/Applications"), home.join("Applications")]
            .iter()
            .flat_map(|folder| apps.map(|app| folder.join(app)))
            .collect();
    }
    if cfg!(windows) {
        return ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(std::env::var_os)
            .flat_map(|folder| {
                [
                    "Google/Chrome/Application/chrome.exe",
                    "Chromium/Application/chrome.exe",
                ]
                .map(|program| Path::new(&folder).join(program))
            })
            .collect();
    }
    Vec::new()
}

/// The DevTools address in `DevToolsActivePort`'s text: the port on its first line, the browser's path on its second.
#[cfg(any(windows, test))]
pub(crate) fn active_port(text: &str) -> Option<String> {
    let mut lines = text.lines();
    let port: u16 = lines.next()?.trim().parse().ok().filter(|port| *port > 0)?;
    let path = lines.next()?.trim();
    path.starts_with("/devtools/browser/")
        .then(|| format!("ws://127.0.0.1:{port}{path}"))
}
