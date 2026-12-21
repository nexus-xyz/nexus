//! The terminal on Windows: a ConPTY. The person's console is in raw mode, with virtual terminal input on, so each key
//! comes as the characters a terminal sends for it (`console.rs`), and virtual terminal output on, so the agent's
//! screen shows as it draws it. Windows has no SIGWINCH: the key relay looks at the console's size as it waits for
//! keys. Ctrl-C is a key in raw mode, so it reaches the agent as one.
//!
//! The console calls are `crossterm_winapi`'s, which wrap the Windows API without unsafe code here.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossterm_winapi::{Console, ConsoleMode, Handle, InputRecord};

use super::{Raw, Relay, Spawned, drain, resize, screen, spawn};

/// How long the key relay waits when no key came.
const KEY_POLL: Duration = Duration::from_millis(10);
const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;
const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

/// The agent's process.
pub type Child = Box<dyn portable_pty::Child + Send + Sync>;

/// The exit code as the agent gave it. Windows has no signals.
pub fn exit(status: portable_pty::ExitStatus) -> (i32, Option<String>) {
    (status.exit_code() as i32, None)
}

/// Fails when `command` is a batch file (`.cmd`, `.bat`), such as an agent npm installed: a ConPTY starts programs
/// only, so the caller runs the agent as before.
pub(super) fn startable(command: &std::process::Command) -> Result<(), String> {
    let batch = Path::new(command.get_program())
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    match batch {
        true => Err("the agent is a .cmd script, which the CLI's terminal cannot start".into()),
        false => Ok(()),
    }
}

/// The console's input and output modes with virtual terminal input and output on, until this is dropped.
struct Modes {
    input: (ConsoleMode, u32),
    output: (ConsoleMode, u32),
}

impl Modes {
    fn on() -> std::io::Result<Modes> {
        let input = ConsoleMode::from(Handle::current_in_handle()?);
        let output = ConsoleMode::from(Handle::current_out_handle()?);
        let (was_in, was_out) = (input.mode()?, output.mode()?);
        input.set_mode(was_in | ENABLE_VIRTUAL_TERMINAL_INPUT)?;
        if let Err(error) = output.set_mode(was_out | ENABLE_VIRTUAL_TERMINAL_PROCESSING) {
            let _ = input.set_mode(was_in);
            return Err(error);
        }
        Ok(Modes {
            input: (input, was_in),
            output: (output, was_out),
        })
    }
}

impl Drop for Modes {
    fn drop(&mut self) {
        let _ = self.input.0.set_mode(self.input.1);
        let _ = self.output.0.set_mode(self.output.1);
    }
}

/// Runs the agent in its own terminal, relayed to the person's console, until it exits. The outer error: the run
/// could not set up the terminal, and nothing started. `control` gets the terminal's input while it runs.
pub fn run(
    control: &impl Relay,
    command: &std::process::Command,
    env: &std::collections::HashMap<String, String>,
    cwd: &Path,
) -> Result<std::io::Result<(i32, Option<String>)>, String> {
    let console = Handle::current_in_handle()
        .map(Console::from)
        .map_err(|_| "the console's input could not be read")?;
    let terminal = crossterm::terminal::size().unwrap_or((80, 24));
    let raw = Raw::on().map_err(|_| "the terminal could not be put in raw mode")?;
    let modes = match Modes::on() {
        Ok(modes) => modes,
        Err(_) => {
            drop(raw);
            return Err("the console cannot pass keys as a terminal does".into());
        }
    };
    let spawned = match spawn(command, env, cwd, terminal) {
        Ok(Ok(spawned)) => spawned,
        Ok(Err(error)) => {
            drop((modes, raw));
            return Ok(Err(error));
        }
        Err(why) => {
            drop((modes, raw));
            return Err(why);
        }
    };
    let Spawned {
        mut child,
        master,
        reader,
        writer,
    } = spawned;
    control.terminal(writer);

    let stop = Arc::new(AtomicBool::new(false));
    let (screen, drained) = screen(control.clone(), reader, stop.clone());
    // The keys: the person's input, through `control`, which notes what they type. The console's size, as it changes.
    let keys = {
        let (control, stop, master) = (control.clone(), stop.clone(), master.clone());
        std::thread::spawn(move || {
            let mut high = None;
            let mut shown = terminal;
            while !stop.load(Ordering::SeqCst) {
                if let Ok(now) = crossterm::terminal::size()
                    && now != shown
                {
                    shown = now;
                    resize(&master, now);
                }
                match console.number_of_console_input_events() {
                    Ok(0) => {
                        std::thread::sleep(KEY_POLL);
                        continue;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
                let Ok(records) = console.read_console_input() else {
                    break;
                };
                let keys: Vec<(u16, u16)> = records
                    .iter()
                    .filter_map(|record| match record {
                        InputRecord::KeyEvent(key) if key.key_down && key.u_char != 0 => {
                            Some((key.u_char, key.repeat_count))
                        }
                        _ => None,
                    })
                    .collect();
                let bytes = super::console::utf8(&keys, &mut high);
                if !bytes.is_empty() && control.typed(&bytes).is_err() {
                    break;
                }
            }
        })
    };

    let status = child.wait();
    stop.store(true, Ordering::SeqCst);
    control.closed();
    let _ = keys.join();
    // A ConPTY's output ends only when the pseudo console closes, with the last of its handles.
    drop((child, master));
    drain(screen, &drained);
    drop((modes, raw));
    Ok(status.map(exit))
}
