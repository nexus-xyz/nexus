//! Installs an agent with the command that its maker gives ([`Agent::local_install_command`]), as the person would in
//! their own terminal, with no terminal: nothing can ask a question or a password.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nexus_agents::Agent;

/// The longest that an installer runs.
const TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Hears each line that an installer prints.
pub type Said<'a> = &'a (dyn Fn(&str) + Send + Sync);

/// Why an installer or an updater did not do its work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It wanted an administrator's password. It got none.
    NeedsPassword,
    /// Its own reason, for people.
    Said(String),
}

impl From<String> for Failure {
    fn from(reason: String) -> Failure {
        Failure::Said(reason)
    }
}

/// Runs `agent`'s installer with exactly `env`. An installer that is dropped ends, with every process it started.
pub async fn install(agent: Agent, env: &HashMap<String, String>, said: Said<'_>) -> Result<(), Failure> {
    run(agent.local_install_command(), env, said).await
}

async fn run(command: &str, env: &HashMap<String, String>, said: Said<'_>) -> Result<(), Failure> {
    let could_not_run = |error| Failure::Said(format!("The installer could not run ({error})."));
    let mut shell = shell(command);
    shell.env_clear().envs(env);
    let guard = NoPassword::required(&|name| env.get(name).cloned())?;
    if let Some(guard) = &guard {
        guard.watch(&mut shell);
    }
    let mut shell = crate::output::hide_console(tokio::process::Command::from(shell));
    shell.stdin(Stdio::null());
    let output = crate::probe::output_telling(&mut shell, Instant::now() + TIMEOUT, said)
        .await
        .map_err(could_not_run)?;
    let result = crate::update::output_result(output, "install");
    result.map_err(|reason| match guard.is_some_and(|guard| guard.asked()) {
        true => Failure::NeedsPassword,
        false => Failure::Said(reason),
    })
}

#[cfg(not(windows))]
fn shell(command: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    // An installer that reads the terminal behind this process would stop there. With the signal ignored, the read
    // fails at once, and the installer goes on without an answer.
    shell.arg("-c").arg(format!("trap '' TTIN TTOU\n{command}"));
    shell
}

/// Each command is written for `cmd.exe`, but Grok's, which is PowerShell's own.
#[cfg(windows)]
fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt as _;
    if command.starts_with("irm ") {
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", command]);
        return shell;
    }
    let mut shell = Command::new("cmd.exe");
    shell.args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\""));
    shell
}

/// Where a program that Nexus stands in for says that it was called.
const ASKED: &str = "NEXUS_PASSWORD_ASKED";

/// No-op `sudo`, `doas` and `pkexec`, first on an installer's `PATH`. Each one fails at once and leaves a mark, so an
/// installer changes nothing as an administrator, also where the person's `sudo` needs no password.
pub(crate) struct NoPassword {
    dirs: Vec<PathBuf>,
    mark: tempfile::TempDir,
}

impl NoPassword {
    const SCRIPT: &'static str = "#!/bin/sh\n# Nexus runs the agents' installers with this first on PATH, so none of them asks for a password.\n[ -z \"$NEXUS_PASSWORD_ASKED\" ] || : > \"$NEXUS_PASSWORD_ASKED\"\necho 'This needs an administrator.' >&2\nexit 1\n";

    /// None on Windows, which has no such program.
    pub(crate) fn required(env: &dyn Fn(&str) -> Option<String>) -> Result<Option<NoPassword>, String> {
        let guard = NoPassword::new(env);
        if cfg!(unix) && guard.is_none() {
            return Err("Nexus could not write to your cache folder, so it did not start the installer.".into());
        }
        Ok(guard)
    }

    fn new(env: &dyn Fn(&str) -> Option<String>) -> Option<NoPassword> {
        let programs = crate::stand_ins(env, "no-password", &["sudo", "doas", "pkexec"], NoPassword::SCRIPT)?;
        Some(NoPassword {
            // An installer opens no page either.
            dirs: std::iter::once(programs).chain(crate::no_browser_dir(env)).collect(),
            mark: tempfile::tempdir().ok()?,
        })
    }

    fn mark(&self) -> PathBuf {
        self.mark.path().join("asked")
    }

    /// Puts the stand-ins first on the `PATH` that `command` has.
    pub(crate) fn watch(&self, command: &mut Command) {
        let own = command.get_envs().find(|(name, _)| *name == "PATH");
        let path = own.map_or_else(|| std::env::var_os("PATH"), |(_, path)| path.map(ToOwned::to_owned));
        let rest: Vec<PathBuf> = path
            .iter()
            .flat_map(std::env::split_paths)
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect();
        if let Ok(path) = std::env::join_paths(self.dirs.iter().chain(&rest)) {
            command.env("PATH", path);
        }
        command.env(ASKED, self.mark());
    }

    pub(crate) fn asked(&self) -> bool {
        Path::exists(&self.mark())
    }
}

#[cfg(all(test, unix))]
#[path = "install_tests.rs"]
mod tests;
