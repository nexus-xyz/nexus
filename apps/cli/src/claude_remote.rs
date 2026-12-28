//! `nexus claude` with phone control. With Phone control on (`nexus devices control on`) and session sync on, the CLI
//! runs Claude Code's own TUI in a terminal it owns (`agent_pty.rs`) and adds hooks with `--settings` (`hook.rs`). The person
//! uses the TUI as before. The phone can send a message (typed into the TUI), stop the turn (Esc) and answer an
//! approval or a question: Claude Code shows its dialog and runs the permission hook at once, and takes the first
//! answer, so the person at the computer can still answer it there.
//!
//! The hooks talk to the run over a private link (`link.rs`): a Unix socket, or on Windows a loopback port that takes
//! only the run's token. When the run cannot set it up, or the terminal cannot be made, Claude Code runs as before: the
//! phone reads the session only, and one line says why.
//!
//! The link's file and the settings live in the CLI's runtime folder until the run ends, by Claude Code's exit or by a
//! signal. A run that was killed (SIGKILL, a closed terminal tab that kills its processes) cannot remove them: the next
//! run does, once its link takes no connection.

pub mod control;
pub mod hook;
pub mod link;
pub mod transcript;

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::agent_pty::Relay as _;
use control::{Answer, Control};
use link::{Gate, Listener, Stream};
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

/// How much older than a new run another run's files must be before the new run may remove them. A run binds its
/// link and starts listening at once, so a link this old that takes no connection belongs to a run that is gone.
const STALE_AFTER: Duration = Duration::from_secs(10);

/// The run's hook link and settings. Dropping it stops serving and removes both. On Unix, a signal that ends the
/// process before Claude Code starts removes them too (`guard`), and the next run removes what a killed run left
/// (`sweep`).
pub struct Host {
    /// The link's path: the socket, or on Windows the file that names the port and the token.
    socket: PathBuf,
    settings: PathBuf,
    control: Control,
    stop: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
    /// Until Claude Code starts, a signal that ends the process removes the run's files first.
    armed: Arc<AtomicBool>,
    guard: Option<Guard>,
}

impl Host {
    /// Listens on a new link in `dir`, the CLI's runtime folder (made private to the person), and writes the hooks'
    /// settings beside it. First it removes what earlier runs whose process is gone left there.
    pub fn start(exe: &Path, dir: &Path) -> Result<Host, String> {
        crate::codex_remote::private_dir(dir).map_err(|_| "the CLI's runtime folder could not be made")?;
        if let Some(before) = std::time::SystemTime::now().checked_sub(STALE_AFTER) {
            sweep(dir, before);
        }
        // Short: a Unix socket's path has a small limit (104 bytes on macOS).
        let name = format!("claude-{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
        let socket = dir.join(format!("{name}.{}", link::EXT));
        let settings = dir.join(format!("{name}.json"));
        let listener = Listener::bind(&socket).map_err(|_| "the hooks' link could not be made")?;
        let written = serde_json::to_vec_pretty(&hook::settings(exe, &socket))
            .ok()
            .and_then(|json| std::fs::write(&settings, json).ok());
        if written.is_none() {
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
        let armed = Arc::new(AtomicBool::new(true));
        let guard = guard(vec![socket.clone(), settings.clone()], armed.clone());
        Ok(Host {
            socket,
            settings,
            control,
            stop,
            threads: vec![serving, watching],
            armed,
            guard,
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
        // From here Claude Code runs, here or as before, and gets SIGTERM and SIGHUP; the run ends after it.
        self.armed.store(false, Ordering::SeqCst);
        crate::agent_pty::run(&self.control, command, env, cwd)
    }

    /// Says why phone control is off when the run falls back to Claude Code as before.
    pub fn fell_back(&self, why: &str, say: impl Fn(&str)) {
        self.control.serving(false);
        off(&say, why);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.armed.store(false, Ordering::SeqCst);
        self.stop.store(true, Ordering::SeqCst);
        // The files go first: nothing below may keep them.
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_file(&self.settings);
        self.control.serving(false);
        self.control.closed();
        if let Some(guard) = self.guard.take() {
            guard.stop();
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// The thread that watches the signals that end the process until the run's agent starts.
#[cfg(unix)]
struct Guard(signal_hook::iterator::Handle, std::thread::JoinHandle<()>);
/// Windows has no such signals: the next run removes the files a killed run left.
#[cfg(not(unix))]
struct Guard;

impl Guard {
    fn stop(self) {
        #[cfg(unix)]
        {
            self.0.close();
            let _ = self.1.join();
        }
    }
}

/// Until the run's agent starts, SIGTERM, SIGHUP and SIGINT end the process as they would without phone control, and
/// remove `files` first. None: the signals could not be watched, and only the next run removes the files.
#[cfg(unix)]
fn guard(files: Vec<PathBuf>, armed: Arc<AtomicBool>) -> Option<Guard> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut signals = signal_hook::iterator::Signals::new([SIGTERM, SIGHUP, SIGINT]).ok()?;
    let handle = signals.handle();
    let thread = std::thread::spawn(move || {
        for signal in signals.forever() {
            if armed.load(Ordering::SeqCst) {
                for file in &files {
                    let _ = std::fs::remove_file(file);
                }
                let _ = signal_hook::low_level::emulate_default_handler(signal);
            }
        }
    });
    Some(Guard(handle, thread))
}

#[cfg(not(unix))]
fn guard(_: Vec<PathBuf>, _: Arc<AtomicBool>) -> Option<Guard> {
    None
}

/// Whether `stem` names a run's files: `claude-` and 16 hex digits.
fn run_name(stem: &str) -> bool {
    stem.strip_prefix("claude-")
        .is_some_and(|id| id.len() == 16 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Removes the files of runs whose process is gone from `dir`: a run's link and settings, when both were last
/// changed before `before` and the link no longer takes a connection. A live run's link takes one, so its files
/// stay. A missing link takes none: the run removed it on its way out, or never made it.
fn sweep(dir: &Path, before: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let link_suffix = format!(".{}", link::EXT);
    let mut stems: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let stem = name
                .strip_suffix(link_suffix.as_str())
                .or_else(|| name.strip_suffix(".json"))?;
            run_name(stem).then(|| stem.to_string())
        })
        .collect();
    stems.sort();
    stems.dedup();
    for stem in stems {
        let socket = dir.join(format!("{stem}{link_suffix}"));
        let settings = dir.join(format!("{stem}.json"));
        let socket_meta = std::fs::symlink_metadata(&socket).ok();
        let settings_meta = std::fs::symlink_metadata(&settings).ok();
        let old = |meta: &Option<std::fs::Metadata>| {
            meta.as_ref()
                .is_none_or(|meta| meta.modified().is_ok_and(|at| at < before))
        };
        let shaped = socket_meta.as_ref().is_none_or(link::shaped)
            && settings_meta.as_ref().is_none_or(|meta| meta.file_type().is_file());
        if !shaped || !old(&socket_meta) || !old(&settings_meta) {
            continue;
        }
        if socket_meta.is_some() && link::live(&socket) {
            continue;
        }
        let _ = std::fs::remove_file(&socket);
        let _ = std::fs::remove_file(&settings);
    }
}

/// Takes hook calls until `stop`, each on its own thread: a permission's waits for its answer.
fn serve(listener: Listener, control: Control, stop: Arc<AtomicBool>) {
    let gate = listener.gate();
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok(stream) => {
                let (control, gate) = (control.clone(), gate.clone());
                std::thread::spawn(move || call(&control, stream, &gate));
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(PASS / 5),
            Err(_) => std::thread::sleep(PASS),
        }
    }
}

/// One hook call: its input line in, its answer line out, once `gate` admits it. A hook that goes away first (Claude
/// Code ended it) leaves its approval to expire.
pub fn call(control: &Control, stream: Stream, gate: &Gate) {
    let _ = stream.set_nonblocking(false);
    let Ok(reading) = stream.try_clone() else {
        return;
    };
    let mut lines = BufReader::new(reading.take(hook::MAX_LINE as u64));
    if !gate.admits(&mut lines) {
        return;
    }
    let mut line = String::new();
    if lines.read_line(&mut line).is_err() {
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
fn ended(stream: &Stream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut byte = [0u8; 1];
    let read = (&*stream).read(&mut byte);
    let _ = stream.set_nonblocking(false);
    !matches!(read, Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
}

#[cfg(all(test, unix))]
#[path = "claude_remote/tests.rs"]
mod tests;
