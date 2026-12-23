//! An agent's TUI in a terminal the CLI owns, so a phone's message can be typed into it (`nexus claude`, `nexus agy`).
//! The person's terminal is put in raw mode and relayed both ways unchanged: keys in, the screen out, and its size on
//! each SIGWINCH. SIGTERM and SIGHUP are passed on as `run_child` passes them; Ctrl-C reaches the agent as a key, as it
//! did before. The exit code is the agent's, and the terminal is restored when it exits, when the run returns early
//! and on a panic.

pub mod keys;

use std::io::{Read, Write};
use std::os::fd::AsFd as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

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
/// How often the key relay looks up from a quiet terminal, so it can stop.
const POLL_MS: u16 = 100;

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
    pub child: std::process::Child,
    pub master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
}

/// Starts `command` (its program and arguments) in a new terminal of `cols` × `rows`. The outer error: no terminal
/// could be made, so the caller runs the agent as before. The inner one: the agent did not start.
pub fn spawn(
    command: &std::process::Command,
    env: &std::collections::HashMap<String, String>,
    cwd: &Path,
    (cols, rows): (u16, u16),
) -> Result<std::io::Result<Spawned>, String> {
    let opened = "a terminal for the agent could not be opened";
    let pair = native_pty_system().openpty(size(cols, rows)).map_err(|_| opened)?;
    let _ = nexus_workbench::pty::utf8_line_editing(&*pair.master);
    let reader = pair.master.try_clone_reader().map_err(|_| opened)?;
    let writer = pair.master.take_writer().map_err(|_| opened)?;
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
    let child: Box<dyn portable_pty::Child> = child;
    let child = match child.downcast::<std::process::Child>() {
        Ok(child) => *child,
        Err(mut child) => {
            let _ = child.kill();
            return Err(opened.into());
        }
    };
    Ok(Ok(Spawned {
        child,
        master: Arc::new(Mutex::new(pair.master)),
        reader,
        writer,
    }))
}

/// The exit as `run_child` reports it: a signal is 128 + its number, with its name.
pub fn exit(status: std::process::ExitStatus) -> (i32, Option<String>) {
    use std::os::unix::process::ExitStatusExt as _;
    if let Some(signal) = status.signal() {
        let name = nix::sys::signal::Signal::try_from(signal)
            .map(|s| s.as_str().to_string())
            .unwrap_or_else(|_| signal.to_string());
        return (128 + signal, Some(name));
    }
    (status.code().unwrap_or(1), None)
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

/// Runs the agent in its own terminal, relayed to the person's, until it exits. The outer error: the run could not
/// set up the terminal, and nothing started. `control` gets the terminal's input while it runs.
pub fn run(
    control: &impl Relay,
    command: &std::process::Command,
    env: &std::collections::HashMap<String, String>,
    cwd: &Path,
) -> Result<std::io::Result<(i32, Option<String>)>, String> {
    use nix::sys::signal::{Signal, kill};
    use nix::unistd::Pid;
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM, SIGWINCH};
    use signal_hook::iterator::Signals;

    let stdin = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map(std::fs::File::from)
        .map_err(|_| "the terminal's input could not be read")?;
    let mut signals =
        Signals::new([SIGWINCH, SIGTERM, SIGHUP, SIGINT]).map_err(|_| "the terminal's signals could not be relayed")?;
    let terminal = crossterm::terminal::size().unwrap_or((80, 24));
    let raw = Raw::on().map_err(|_| "the terminal could not be put in raw mode")?;
    let spawned = match spawn(command, env, cwd, terminal) {
        Ok(Ok(spawned)) => spawned,
        Ok(Err(error)) => {
            drop(raw);
            return Ok(Err(error));
        }
        Err(why) => {
            drop(raw);
            return Err(why);
        }
    };
    let Spawned {
        mut child,
        master,
        mut reader,
        writer,
    } = spawned;
    let pid = Pid::from_raw(child.id() as i32);
    control.terminal(writer);

    let stop = Arc::new(AtomicBool::new(false));
    // The screen: the agent's output, as it comes. It also notes when the TUI turns bracketed paste on.
    let drained = Arc::new(AtomicBool::new(false));
    let screen = {
        let (control, drained, stop) = (control.clone(), drained.clone(), stop.clone());
        std::thread::spawn(move || {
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
                        // After the run ends, a process the agent left running may still write: dropped.
                        if !stop.load(Ordering::SeqCst) {
                            let _ = out.write_all(&buf[..n]);
                            let _ = out.flush();
                        }
                    }
                }
            }
            drained.store(true, Ordering::SeqCst);
        })
    };
    // The keys: the person's input, through `control`, which notes what they type.
    let keys = {
        let (control, stop) = (control.clone(), stop.clone());
        std::thread::spawn(move || {
            use nix::poll::{PollFd, PollFlags, poll};
            let mut stdin = stdin;
            let mut buf = [0u8; 16 * 1024];
            while !stop.load(Ordering::SeqCst) {
                let mut fds = [PollFd::new(stdin.as_fd(), PollFlags::POLLIN)];
                match poll(&mut fds, POLL_MS) {
                    Ok(0) => continue,
                    Ok(_) => {}
                    Err(nix::errno::Errno::EINTR) => continue,
                    Err(_) => break,
                }
                match stdin.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if control.typed(&buf[..n]).is_err() {
                            break;
                        }
                    }
                }
            }
        })
    };
    let handle = signals.handle();
    let relay = {
        let master = master.clone();
        std::thread::spawn(move || {
            for signal in signals.forever() {
                match signal {
                    SIGWINCH => {
                        if let Ok((cols, rows)) = crossterm::terminal::size() {
                            let master = master.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                            let _ = master.resize(size(cols, rows));
                        }
                    }
                    // Ctrl-C is a key for the agent here; a SIGINT from elsewhere is not sent twice.
                    SIGINT => {}
                    _ => {
                        if let Ok(signal) = Signal::try_from(signal) {
                            let _ = kill(pid, signal);
                        }
                    }
                }
            }
        })
    };

    let status = child.wait();
    stop.store(true, Ordering::SeqCst);
    handle.close();
    let _ = relay.join();
    control.closed();
    let _ = keys.join();
    let waited = Instant::now();
    while !drained.load(Ordering::SeqCst) && waited.elapsed() < DRAIN {
        std::thread::sleep(Duration::from_millis(10));
    }
    if drained.load(Ordering::SeqCst) {
        let _ = screen.join();
    }
    drop(master);
    drop(raw);
    Ok(status.map(exit))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_until(reader: &mut Box<dyn Read + Send>, wanted: &str) -> String {
        let mut seen = Vec::new();
        let mut buf = [0u8; 1024];
        let started = Instant::now();
        while !String::from_utf8_lossy(&seen).contains(wanted) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "never saw {wanted:?}: {seen:?}"
            );
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => seen.extend_from_slice(&buf[..n]),
            }
        }
        String::from_utf8_lossy(&seen).to_string()
    }

    fn sh(script: &str) -> std::process::Command {
        let mut command = std::process::Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    fn env() -> std::collections::HashMap<String, String> {
        [("PATH".to_string(), "/usr/bin:/bin".to_string())].into()
    }

    #[test]
    fn keys_reach_the_child_through_the_terminal_and_its_screen_comes_back() {
        let spawned = spawn(&sh("read line; echo \"got:$line\""), &env(), Path::new("/"), (80, 24))
            .expect("a terminal")
            .expect("sh starts");
        let Spawned {
            mut child,
            mut reader,
            writer,
            ..
        } = spawned;
        let control = crate::antigravity_remote::control::Control::new(std::env::temp_dir());
        control.terminal(writer);
        control.typed(b"hello from the keys\r").expect("typed");
        assert!(read_until(&mut reader, "got:hello from the keys").contains("got:hello from the keys"));
        assert_eq!(exit(child.wait().expect("sh exits")), (0, None));
    }

    #[test]
    fn the_exit_code_and_a_signal_pass_through() {
        for (script, expected) in [
            ("exit 3", (3, None)),
            ("kill -TERM $$", (143, Some("SIGTERM".to_string()))),
        ] {
            // The terminal stays open until the child exits, as in a run: closing it hangs the child up.
            let Spawned {
                mut child,
                master,
                reader,
                writer,
            } = spawn(&sh(script), &env(), Path::new("/"), (80, 24))
                .expect("a terminal")
                .expect("sh starts");
            assert_eq!(exit(child.wait().expect("sh exits")), expected, "{script}");
            drop((master, reader, writer));
        }
    }

    #[test]
    fn a_missing_agent_is_a_start_error_not_a_terminal_error() {
        let command = std::process::Command::new("/nonexistent/claude");
        let started = spawn(&command, &env(), Path::new("/"), (80, 24)).expect("a terminal");
        assert!(started.is_err());
    }

    #[test]
    fn the_child_sees_the_terminal_s_size() {
        let Spawned {
            mut child,
            master,
            mut reader,
            writer,
        } = spawn(&sh("stty size"), &env(), Path::new("/"), (101, 33))
            .expect("a terminal")
            .expect("sh starts");
        assert!(read_until(&mut reader, "33 101").contains("33 101"));
        let _ = child.wait();
        drop((master, writer));
    }

    #[test]
    fn bracketed_paste_is_seen_even_split_between_reads() {
        let mut tail = Vec::new();
        assert_eq!(paste_mode(&mut tail, b"hello"), None);
        assert_eq!(paste_mode(&mut tail, b"\x1b[?20"), None);
        assert_eq!(paste_mode(&mut tail, b"04h screen"), Some(true));
        assert_eq!(paste_mode(&mut tail, b"\x1b[?2004l\x1b[?2004h"), Some(true));
        assert_eq!(paste_mode(&mut tail, b"bye\x1b[?2004l"), Some(false));
    }
}
