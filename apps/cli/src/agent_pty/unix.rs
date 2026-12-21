//! The terminal on Unix: a pseudo-terminal, its size on each SIGWINCH, and SIGTERM and SIGHUP passed on as `run_child`
//! passes them.

use std::os::fd::AsFd as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{OPENED, Raw, Relay, Spawned, drain, resize, screen, spawn};

/// How often the key relay looks up from a quiet terminal, so it can stop.
const POLL_MS: u16 = 100;

/// The agent's process.
pub type Child = std::process::Child;

/// The agent's process from the terminal's: a Unix child is a `std::process::Child`, which tells the signal that ended
/// it.
pub(super) fn child(child: Box<dyn portable_pty::Child + Send + Sync>) -> Result<Child, String> {
    let child: Box<dyn portable_pty::Child> = child;
    match child.downcast::<std::process::Child>() {
        Ok(child) => Ok(*child),
        Err(mut child) => {
            let _ = child.kill();
            Err(OPENED.into())
        }
    }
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
        reader,
        writer,
    } = spawned;
    let pid = Pid::from_raw(child.id() as i32);
    control.terminal(writer);

    let stop = Arc::new(AtomicBool::new(false));
    let (screen, drained) = screen(control.clone(), reader, stop.clone());
    // The keys: the person's input, through `control`, which notes what they type.
    let keys = {
        let (control, stop) = (control.clone(), stop.clone());
        std::thread::spawn(move || {
            use nix::poll::{PollFd, PollFlags, poll};
            use std::io::Read as _;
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
                        if let Ok(terminal) = crossterm::terminal::size() {
                            resize(&master, terminal);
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
    drain(screen, &drained);
    drop(master);
    drop(raw);
    Ok(status.map(exit))
}
