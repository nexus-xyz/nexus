use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

use nexus_agents::Agent;

use crate::install_method::{BrewKind, InstallMethod, Installation, PackageManager};

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;

const CODEX_INSTALLER: &str = "https://chatgpt.com/codex/install.sh";
const CODEX_NPM_PACKAGE: &str = "@openai/codex@latest";
const CLAUDE_NPM_PACKAGE: &str = "@anthropic-ai/claude-code@latest";
const NATIVE_ARGUMENT: &str = "update";
const NPM_ARGUMENTS: [&str; 3] = ["i", "-g", "--prefix"];
const NPM_PROGRAM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };
const UPDATE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdatePlan {
    Run(UpdateCommand),
    Show { text: String, command: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCommand {
    installation: Installation,
    action: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Native,
    Npm(PathBuf),
    CodexInstaller(PathBuf),
}

pub fn plan_for_installation(agent: Agent, installation: &Installation, version: Option<&str>) -> UpdatePlan {
    plan(agent, installation, version, installation.writable())
}

fn plan(agent: Agent, installation: &Installation, version: Option<&str>, writable: bool) -> UpdatePlan {
    use InstallMethod as Method;

    let name = agent.entry().identity.name;
    let show = |text: &str, command: Option<String>| UpdatePlan::Show {
        text: text.to_owned(),
        command,
    };
    let terminal = |command: String| show(&format!("Update {name} in your terminal."), Some(command));
    let managed = |manager: &str| show(&format!("Update {name} with {manager}."), None);
    let managed_node = |manager: &str, command: &str| match agent {
        Agent::Claude => terminal(format!("{command} {CLAUDE_NPM_PACKAGE}")),
        Agent::Codex => terminal(format!("{command} {CODEX_NPM_PACKAGE}")),
        Agent::Antigravity | Agent::Grok | Agent::Opencode => managed(manager),
    };
    let run = |action| {
        UpdatePlan::Run(UpdateCommand {
            installation: installation.clone(),
            action,
        })
    };
    let native = |expected| {
        if agent != expected {
            show(&format!("Update {name} with its installer."), None)
        } else if writable {
            run(Action::Native)
        } else {
            terminal(native_command(&installation.launcher))
        }
    };
    match &installation.method {
        Method::SystemPackage(owner) => {
            let (source, command) = match owner.manager {
                PackageManager::Pacman => ("the Arch package", "sudo pacman -Syu"),
                PackageManager::Apt => ("the APT package", "sudo apt update && sudo apt upgrade"),
                PackageManager::Dnf => ("the RPM package", "sudo dnf upgrade --refresh"),
                PackageManager::Apk => ("the Alpine package", "sudo apk update && sudo apk upgrade"),
            };
            let version = version.map_or(String::new(), |v| format!(" {v}"));
            show(
                &format!(
                    "{name}{version} comes from {source} {}. Update it in your terminal.",
                    owner.package
                ),
                Some(command.into()),
            )
        }
        Method::Homebrew(kind) => match agent {
            Agent::Claude => terminal("brew upgrade claude-code".into()),
            Agent::Codex => terminal(
                match kind {
                    BrewKind::Formula => "brew upgrade codex",
                    BrewKind::Cask => "brew upgrade --cask codex",
                }
                .into(),
            ),
            Agent::Antigravity | Agent::Grok | Agent::Opencode => managed("Homebrew"),
        },
        Method::Npm { prefix } => match agent {
            Agent::Claude if writable => run(Action::Native),
            Agent::Codex if writable => run(Action::Npm(prefix.clone())),
            Agent::Claude => show(
                "The npm installation folder is read-only. Update Claude Code from a terminal with write access.",
                Some(native_command(&installation.launcher)),
            ),
            Agent::Codex => show(
                "The npm installation folder is read-only. Update Codex from a terminal with write access.",
                Some(format!(
                    "npm {} {} {CODEX_NPM_PACKAGE}",
                    NPM_ARGUMENTS.join(" "),
                    shell_path(prefix)
                )),
            ),
            Agent::Antigravity | Agent::Grok | Agent::Opencode => managed("npm"),
        },
        Method::ClaudeInstaller => native(Agent::Claude),
        Method::GrokInstaller => native(Agent::Grok),
        Method::AntigravityInstaller => native(Agent::Antigravity),
        Method::CodexInstaller { root } => match agent {
            Agent::Codex if cfg!(unix) && writable => run(Action::CodexInstaller(root.clone())),
            Agent::Codex
                if cfg!(unix)
                    && installation.launcher != installation.binary
                    && installation.launcher.file_name() == Some(std::ffi::OsStr::new("codex")) =>
            {
                terminal(codex_installer_command(installation, root))
            }
            Agent::Codex => show("Update Codex with its installer.", None),
            Agent::Claude | Agent::Antigravity | Agent::Grok | Agent::Opencode => {
                show(&format!("Update {name} with its installer."), None)
            }
        },
        Method::Nix => managed("Nix"),
        Method::Volta => managed_node("Volta", "volta install"),
        Method::Bun => managed_node("Bun", "bun add -g"),
        Method::Pnpm => managed_node("pnpm", "pnpm add -g"),
        Method::Cargo => managed("Cargo"),
        Method::Mise => managed("mise"),
        Method::WinGet => match agent {
            Agent::Claude => terminal("winget upgrade --id Anthropic.ClaudeCode --exact".into()),
            Agent::Codex => terminal("winget upgrade --id OpenAI.Codex --exact".into()),
            Agent::Antigravity | Agent::Grok | Agent::Opencode => managed("WinGet"),
        },
        Method::Unknown => show(&format!("Update {name} the same way you installed it."), None),
    }
}

fn codex_installer_command(installation: &Installation, root: &Path) -> String {
    let bin = installation.launcher.parent().map_or(String::new(), shell_path);
    let home = root.parent().and_then(Path::parent).map_or(String::new(), shell_path);
    format!("curl -fsSL {CODEX_INSTALLER} | CODEX_INSTALL_DIR={bin} CODEX_HOME={home} sh")
}

fn native_command(path: &Path) -> String {
    let invoke = if cfg!(windows) { "& " } else { "" };
    format!("{invoke}{} {NATIVE_ARGUMENT}", shell_path(path))
}

fn shell_path(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        format!("'{}'", path.replace('\'', "''"))
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

impl UpdateCommand {
    pub async fn execute(&self, mut path: Vec<PathBuf>) -> Result<(), String> {
        if !matches!(self.action, Action::CodexInstaller(_))
            && let Some(dir) = self.installation.launcher.parent()
        {
            path.insert(0, dir.to_path_buf());
        }
        match tokio::time::timeout(UPDATE_TIMEOUT, self.execute_with_path(&path)).await {
            Ok(result) => result,
            Err(_) => Err("The update did not finish in ten minutes.".into()),
        }
    }

    async fn execute_with_path(&self, dirs: &[PathBuf]) -> Result<(), String> {
        let install = &self.installation;
        if install.launcher.canonicalize().ok().as_ref() != Some(&install.binary) {
            return Err("The installed agent changed. Try Update again after Nexus checks its version.".into());
        }
        if !install.writable() {
            return Err("The installation folder is read-only. Update the agent in your terminal.".into());
        }
        let path = std::env::join_paths(dirs.iter().filter(|dir| dir.is_absolute()))
            .map_err(|error| format!("The update could not read PATH ({error})."))?;
        let output = match &self.action {
            Action::Native => updater(&install.launcher, &path).arg(NATIVE_ARGUMENT).output().await,
            Action::Npm(prefix) => {
                let npm = find_tool(dirs, NPM_PROGRAM).ok_or_else(|| {
                    "npm was not found. Update Codex in a terminal where npm is available.".to_owned()
                })?;
                updater(&npm, &path)
                    .args(NPM_ARGUMENTS)
                    .arg(prefix)
                    .arg(CODEX_NPM_PACKAGE)
                    .output()
                    .await
            }
            Action::CodexInstaller(root) => run_codex_installer(install, root, dirs, &path).await,
        }
        .map_err(|error| format!("The update could not run ({error})."))?;
        output_result(output)
    }
}

fn find_tool(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    dirs.iter()
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(name))
        .find(|file| crate::is_executable(file))
}

fn updater(program: &Path, path: &std::ffi::OsStr) -> tokio::process::Command {
    let raw = crate::command(program);
    #[cfg(windows)]
    let raw = {
        use std::os::windows::process::CommandExt;
        let mut raw = raw;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        raw.creation_flags(CREATE_NO_WINDOW);
        raw
    };
    let mut command = tokio::process::Command::from(raw);
    command.env("PATH", path).stdin(Stdio::null()).kill_on_drop(true);
    command
}

async fn run_codex_installer(
    install: &Installation,
    root: &Path,
    dirs: &[PathBuf],
    path: &std::ffi::OsStr,
) -> std::io::Result<Output> {
    let tool = |name| {
        find_tool(dirs, name)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("{name} was not found on PATH")))
    };
    let curl = tool("curl")?;
    let sh = tool("sh")?;
    let download = updater(&curl, path).args(["-fsSL", CODEX_INSTALLER]).output().await?;
    if !download.status.success() {
        return Ok(download);
    }
    let mut script = tempfile::tempfile()?;
    script.write_all(&download.stdout)?;
    script.rewind()?;
    let mut shell = updater(&sh, path);
    shell
        .stdin(Stdio::from(script))
        .env_remove("CODEX_RELEASE")
        .env_remove("CODEX_INSTALL_DEFER_SELECTION")
        .env("CODEX_NON_INTERACTIVE", "true")
        .env("CODEX_INSTALL_DAEMON_ONLY", "0");
    if let Some(bin_dir) = install.launcher.parent() {
        shell.env("CODEX_INSTALL_DIR", bin_dir);
    }
    if let Some(home) = root.parent().and_then(Path::parent) {
        shell.env("CODEX_HOME", home);
    }
    shell.output().await
}

fn output_result(output: Output) -> Result<(), String> {
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let status = output.status;
    let detail = error_detail(&stderr)
        .or_else(|| error_detail(&stdout))
        .map_or_else(|| format!("The update failed ({status})."), str::to_owned);
    Err(detail)
}

fn error_detail(output: &str) -> Option<&str> {
    let mut lines = output.lines().map(str::trim).filter(|line| !line.is_empty());
    let mut last = None;
    let mut code = None;
    for line in &mut lines {
        if line.contains("A complete log of this run can be found in") {
            // npm may print the location on the next line.
            break;
        }
        if line.contains("EACCES") {
            return Some(line);
        }
        if line.starts_with("npm error code ") || line.starts_with("npm ERR! code ") {
            code = Some(line);
        }
        last = Some(line);
    }
    code.or(last)
}
