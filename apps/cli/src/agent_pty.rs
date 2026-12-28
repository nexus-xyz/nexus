//! An agent's TUI in a terminal the CLI owns, so a phone's message can be typed into it (`nexus claude`, `nexus agy`).
//! The person's terminal is put in raw mode and relayed both ways unchanged: keys in, the screen out, and its size when
//! it changes. Ctrl-C reaches the agent as a key, as it did before. The exit code is the agent's, and the terminal is
//! restored when it exits, when the run returns early and on a panic.
//!
//! On Unix the terminal is a pseudo-terminal (`unix.rs`). On Windows it is a ConPTY, and the person's console passes
//! keys as the escape sequences a terminal sends (`windows.rs`).

#[cfg(any(windows, test))]
pub mod console;
pub mod keys;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

#[cfg(unix)]
pub use unix::{Child, exit, run};
#[cfg(windows)]
pub use windows::{Child, exit, run};

/// The run's phone control, as the terminal sees it: it gets the terminal's input, the person's keys on their way,
/// the screen's paste mode and the terminal's end.
pub trait Relay: Clone + Send + 'static {
    /// The terminal runs, and `writer` is its input.
    fn terminal(&self, writer: Box<dyn Write + Send>);
    /// The person's keys: noted, then passed to the terminal.
    fn typed(&self, bytes: &[u8]) -> std::io::Result<()>;
    /// The TUI turned bracketed paste on or off.
    fn paste(&self, on: bool);
    /// The terminal ended.
    fn closed(&self);
}

/// How long the screen's last output may take once the agent exited.
const DRAIN: Duration = Duration::from_millis(500);

/// The person's terminal in raw mode until this is dropped.
struct Raw;

impl Raw {
    fn on() -> std::io::Result<Raw> {
        crossterm::terminal::enable_raw_mode()?;
        Ok(Raw)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// The agent running in a new terminal.
pub struct Spawned {
    pub child: Child,
    pub master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
}

/// The message when no terminal could be made for the agent.
const OPENED: &str = "a terminal for the agent could not be opened";

/// Starts `command` (its program and arguments) in a new terminal of `cols` × `rows`. The outer error: no terminal
/// could be made, so the caller runs the agent as before. The inner one: the agent did not start.
pub fn spawn(
    command: &std::process::Command,
    env: &std::collections::HashMap<String, String>,
    cwd: &Path,
    (cols, rows): (u16, u16),
) -> Result<std::io::Result<Spawned>, String> {
    #[cfg(windows)]
    windows::startable(command)?;
    let pair = native_pty_system().openpty(size(cols, rows)).map_err(|_| OPENED)?;
    let _ = nexus_workbench::pty::utf8_line_editing(&*pair.master);
    let reader = pair.master.try_clone_reader().map_err(|_| OPENED)?;
    let writer = pair.master.take_writer().map_err(|_| OPENED)?;
    let mut builder = CommandBuilder::new(command.get_program());
    builder.args(command.get_args());
    builder.env_clear();
    for (name, value) in env {
        builder.env(name, value);
    }
    builder.cwd(cwd);
    let child = match pair.slave.spawn_command(builder) {
        Ok(child) => child,
        Err(error) => {
            return Ok(Err(match error.downcast::<std::io::Error>() {
                Ok(error) => error,
                Err(error) => std::io::Error::other(error.to_string()),
            }));
        }
    };
    drop(pair.slave);
    #[cfg(unix)]
    let child = unix::child(child)?;
    Ok(Ok(Spawned {
        child,
        master: Arc::new(Mutex::new(pair.master)),
        reader,
        writer,
    }))
}

/// Whether the screen's output turned bracketed paste on or off, the last time it did. `tail` keeps the end of the last
/// chunk, so a sequence split between two reads still counts.
pub fn paste_mode(tail: &mut Vec<u8>, chunk: &[u8]) -> Option<bool> {
    const ON: &[u8] = b"\x1b[?2004h";
    const OFF: &[u8] = b"\x1b[?2004l";
    let mut seen = std::mem::take(tail);
    seen.extend_from_slice(chunk);
    let found = seen.windows(ON.len()).rev().find_map(|window| match window {
        w if w == ON => Some(true),
        w if w == OFF => Some(false),
        _ => None,
    });
    let keep = seen.len().saturating_sub(ON.len() - 1);
    *tail = seen.split_off(keep);
    found
}

/// The screen: the agent's output on the person's terminal, as it comes, until the terminal ends. It also tells
/// `control` when the TUI turns bracketed paste on or off. After `stop`, output is dropped: a process the agent left
/// running may still write. The flag is set once the output ended.
fn screen(
    control: impl Relay,
    mut reader: Box<dyn Read + Send>,
    stop: Arc<AtomicBool>,
) -> (std::thread::JoinHandle<()>, Arc<AtomicBool>) {
    let drained = Arc::new(AtomicBool::new(false));
    let done = drained.clone();
    let thread = std::thread::spawn(move || {
        let mut out = std::io::stdout();
        let mut buf = [0u8; 16 * 1024];
        let mut tail = Vec::new();
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if let Some(on) = paste_mode(&mut tail, &buf[..n]) {
                        control.paste(on);
                    }
                    if !stop.load(Ordering::SeqCst) {
                        let _ = out.write_all(&buf[..n]);
                        let _ = out.flush();
                    }
                }
            }
        }
        done.store(true, Ordering::SeqCst);
    });
    (thread, drained)
}

/// Waits up to [`DRAIN`] for the screen's last output, and joins its thread if it ended.
fn drain(screen: std::thread::JoinHandle<()>, drained: &AtomicBool) {
    let waited = std::time::Instant::now();
    while !drained.load(Ordering::SeqCst) && waited.elapsed() < DRAIN {
        std::thread::sleep(Duration::from_millis(10));
    }
    if drained.load(Ordering::SeqCst) {
        let _ = screen.join();
    }
}

/// Resizes the agent's terminal to the person's.
fn resize(master: &Mutex<Box<dyn MasterPty + Send>>, (cols, rows): (u16, u16)) {
    let master = master.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = master.resize(size(cols, rows));
}

#[cfg(all(test, unix))]
#[path = "agent_pty/tests.rs"]
mod tests;
#[cfg(all(test, windows))]
#[path = "agent_pty/windows_tests.rs"]
mod windows_tests;
