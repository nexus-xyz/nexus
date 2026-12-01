//! `nexus claude` with phone control. With Phone control on (`nexus devices control on`) and session sync on, the CLI
//! runs Claude Code's own TUI in a terminal it owns (`pty.rs`) and adds hooks with `--settings` (`hook.rs`). The person
//! uses the TUI as before. The phone can send a message (typed into the TUI), stop the turn (Esc) and answer an
//! approval or a question: Claude Code shows its dialog and runs the permission hook at once, and takes the first
//! answer, so the person at the computer can still answer it there.
//!
//! The hooks talk to the run over a private Unix socket. When the run cannot set it up, or the terminal cannot be made,
//! Claude Code runs as before: the phone reads the session only, and one line says why.

pub mod control;
pub mod hook;
pub mod keys;
pub mod pty;
pub mod transcript;

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use control::{Answer, Control};
use serde_json::Value;

/// How often the run looks for a new hook call, an ended hook and the transcript's news.
const PASS: Duration = Duration::from_millis(250);

/// Claude Code's subcommands: none starts the TUI.
const NOT_TUI: &[&str] = &[
    "agents",
    "attach",
    "auth",
    "auto-mode",
    "config",
    "doctor",
    "gateway",
    "import",
    "install",
    "logs",
    "mcp",
    "migrate-installer",
    "plugin",
    "plugins",
    "purge",
    "respawn",
    "rm",
    "setup-token",
    "stop",
    "kill",
    "ultrareview",
    "update",
    "upgrade",
];

/// Claude Code's options that run something other than its TUI here.
const NOT_HERE: &[&str] = &[
    "-p",
    "--print",
    "-v",
    "--version",
    "-h",
    "--help",
    "--bg",
    "--background",
    "--cloud",
    "--desktop",
    "--teleport",
    "--tmux",
    "--output-format",
    "--input-format",
];

/// Claude Code's options that take one value.
const ONE_VALUE: &[&str] = &[
    "--agent",
    "--agents",
    "--append-system-prompt",
    "--autocompact",
    "--debug-file",
    "--effort",
    "--environment",
    "--fallback-model",
    "--json-schema",
    "--max-budget-usd",
    "--model",
    "-n",
    "--name",
    "--permission-mode",
    "--permission-prompts",
    "--plugin-dir",
    "--plugin-url",
    "--remote-control-session-name-prefix",
    "--session-id",
    "--setting-sources",
    "--settings",
    "--system-prompt",
    "--system-prompt-snapshot",
];

/// Claude Code's options that take every value up to the next option.
const VALUES: &[&str] = &[
    "--add-dir",
    "--allowedTools",
    "--allowed-tools",
    "--betas",
    "--disallowedTools",
    "--disallowed-tools",
    "--file",
    "--mcp-config",
    "--tools",
];

/// Whether `args` start Claude Code's TUI, which phone control needs: no subcommand, no print mode.
pub fn starts_tui(args: &[String]) -> bool {
    let mut args = args.iter().peekable();
    while let Some(arg) = args.next() {
        if arg == "--" {
            return true;
        }
        let name = arg.split_once('=').map_or(arg.as_str(), |(name, _)| name);
        if NOT_HERE.contains(&name) {
            return false;
        }
        if arg.contains('=') {
            continue;
        }
        if ONE_VALUE.contains(&name) {
            args.next();
            continue;
        }
        if VALUES.contains(&name) {
            while args.next_if(|value| !value.starts_with('-')).is_some() {}
            continue;
        }
        if arg.starts_with('-') {
            continue;
        }
        return !NOT_TUI.contains(&arg.as_str());
    }
    true
}

/// Whether `args` name their own `--settings`: Claude Code reads only one, so the run's hooks would replace it.
fn own_settings(args: &[String]) -> bool {
    args.iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == "--settings" || arg.starts_with("--settings="))
}

/// The run's phone control, when Phone control is on and this run can use it: a TUI run in a terminal, with session
/// sync on. When it is on and the run cannot set it up, `say` gets one line, and Claude Code runs as before.
pub fn for_run(
    ctx: &crate::Context,
    core: &crate::client::Client,
    gateway: &str,
    args: &[String],
    say: impl Fn(&str),
) -> Option<Host> {
    use std::io::IsTerminal as _;
    if !ctx.interactive
        || !std::io::stdout().is_terminal()
        || !crate::session_log::enabled(ctx)
        || !starts_tui(args)
        || !crate::phone_control::on(core, ctx, gateway)
    {
        return None;
    }
    let started = if own_settings(args) {
        Err("this run names its own --settings".to_string())
    } else {
        match ctx.exe_path.as_deref() {
            Some(exe) => Host::start(exe, &crate::session_log::dir(ctx).join("run")),
            None => Err("the nexus program's path is not known".into()),
        }
    };
    match started {
        Ok(host) => Some(host),
        Err(why) => {
            off(&say, &why);
            None
        }
    }
}

fn off(say: &impl Fn(&str), why: &str) {
    say(&format!(
        "Phone control: off for this run ({why}). Your phone only reads it."
    ));
}

/// The run's hook socket and settings. Dropping it stops serving and removes both.
pub struct Host {
    socket: PathBuf,
    settings: PathBuf,
    control: Control,
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Host {
    /// Listens on a new socket in `dir`, the CLI's runtime folder (made private to the person), and writes the hooks'
    /// settings beside it.
    pub fn start(exe: &Path, dir: &Path) -> Result<Host, String> {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = "the CLI's runtime folder could not be made";
        std::fs::create_dir_all(dir).map_err(|_| folder)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|_| folder)?;
        // Short: a Unix socket's path has a small limit (104 bytes on macOS).
        let name = format!("claude-{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
        let socket = dir.join(format!("{name}.sock"));
        let settings = dir.join(format!("{name}.json"));
        let listener = UnixListener::bind(&socket).map_err(|_| "the hooks' socket could not be made")?;
        let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));
        let written = serde_json::to_vec_pretty(&hook::settings(exe, &socket))
            .ok()
            .and_then(|json| std::fs::write(&settings, json).ok());
        if written.is_none() || listener.set_nonblocking(true).is_err() {
            let _ = std::fs::remove_file(&socket);
            let _ = std::fs::remove_file(&settings);
            return Err("the hooks' settings could not be written".into());
        }
        let control = Control::default();
        let stop = Arc::new(AtomicBool::new(false));
        let serving = {
            let (control, stop) = (control.clone(), stop.clone());
            std::thread::spawn(move || serve(listener, control, stop))
        };
        let watching = {
            let (control, stop) = (control.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    if control.watching() {
                        control.pass();
                    }
                    std::thread::sleep(PASS);
                }
            })
        };
        control.serving(true);
        Ok(Host {
            socket,
            settings,
            control,
            stop,
            threads: vec![serving, watching],
        })
    }

    /// Claude Code's arguments: the run's, with the hooks' settings first.
    pub fn args(&self, args: &[String]) -> Vec<String> {
        let mut out = vec!["--settings".to_string(), self.settings.display().to_string()];
        out.extend(args.iter().cloned());
        out
    }

    /// The run's phone control, for the session log.
    pub fn control(&self) -> Control {
        self.control.clone()
    }

    /// Runs Claude Code in the CLI's terminal. The outer error: that terminal could not be set up, and nothing ran.
    pub fn run(
        &self,
        command: &std::process::Command,
        env: &HashMap<String, String>,
        cwd: &Path,
    ) -> Result<std::io::Result<(i32, Option<String>)>, String> {
        pty::run(&self.control, command, env, cwd)
    }

    /// Says why phone control is off when the run falls back to Claude Code as before.
    pub fn fell_back(&self, why: &str, say: impl Fn(&str)) {
        self.control.serving(false);
        off(&say, why);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.control.serving(false);
        self.control.closed();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.settings);
    }
}

/// Takes hook calls until `stop`, each on its own thread: a permission's waits for its answer.
fn serve(listener: UnixListener, control: Control, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let control = control.clone();
                std::thread::spawn(move || call(&control, stream));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(PASS / 5),
            Err(_) => std::thread::sleep(PASS),
        }
    }
}

/// One hook call: its input line in, its answer line out. A hook that goes away first (Claude Code ended it) leaves
/// its approval to expire.
pub fn call(control: &Control, stream: UnixStream) {
    let _ = stream.set_nonblocking(false);
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    let mut line = String::new();
    if BufReader::new(reading.take(hook::MAX_LINE as u64))
        .read_line(&mut line)
        .is_err()
    {
        return;
    }
    let Ok(input) = serde_json::from_str::<Value>(&line) else {
        return;
    };
    let answer = match control.hook(&input) {
        Answer::Now(answer) => answer,
        Answer::Later(id, answers) => loop {
            match answers.recv_timeout(PASS) {
                Ok(answer) => break answer,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break None,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if ended(&stream) {
                        control.gone(&id);
                        return;
                    }
                }
            }
        },
    };
    let mut out = answer.map(|answer| answer.to_string()).unwrap_or_default();
    out.push('\n');
    let mut stream = stream;
    let _ = stream.write_all(out.as_bytes());
}

/// Whether the hook closed its end. It sends nothing after its input, so any read that is not "nothing yet" ends it.
fn ended(stream: &UnixStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut byte = [0u8; 1];
    let read = (&*stream).read(&mut byte);
    let _ = stream.set_nonblocking(false);
    !matches!(read, Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
}

#[cfg(test)]
#[path = "claude_remote/tests.rs"]
mod tests;
