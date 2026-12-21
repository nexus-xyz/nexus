//! The ConPTY relay with real programs. A read blocks until a ConPTY closes, so the screen is read on its own thread.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use super::*;

/// The screen's output, chunk by chunk, read on a thread of its own.
fn chunks(mut reader: Box<dyn Read + Send>) -> Receiver<Vec<u8>> {
    let (send, chunks) = channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            if send.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    chunks
}

fn read_until(chunks: &Receiver<Vec<u8>>, wanted: &str) -> bool {
    let mut seen = Vec::new();
    let started = Instant::now();
    while !String::from_utf8_lossy(&seen).contains(wanted) {
        let left = Duration::from_secs(30).saturating_sub(started.elapsed());
        match chunks.recv_timeout(left) {
            Ok(chunk) => seen.extend_from_slice(&chunk),
            Err(_) => return false,
        }
    }
    true
}

fn env() -> std::collections::HashMap<String, String> {
    std::env::vars().collect()
}

fn program(name: &str, args: &[&str]) -> std::process::Command {
    let mut command = std::process::Command::new(name);
    command.args(args);
    command
}

#[test]
fn keys_reach_the_child_through_the_conpty_and_its_screen_comes_back() {
    let read = "$line = [Console]::ReadLine(); Write-Output ('got:' + $line)";
    let Spawned {
        mut child,
        master,
        reader,
        writer,
    } = spawn(
        &program("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", read]),
        &env(),
        &std::env::temp_dir(),
        (80, 24),
    )
    .expect("a terminal")
    .expect("powershell starts");
    let screen = chunks(reader);
    let control = crate::antigravity_remote::control::Control::new(std::env::temp_dir());
    control.terminal(writer);
    control.typed(b"hello from the keys\r").expect("typed");
    assert!(read_until(&screen, "got:hello from the keys"));
    assert_eq!(exit(child.wait().expect("powershell exits")), (0, None));
    drop(master);
}

#[test]
fn the_exit_code_passes_through() {
    let Spawned {
        mut child,
        master,
        reader,
        writer,
    } = spawn(
        &program("cmd.exe", &["/d", "/c", "exit 3"]),
        &env(),
        &std::env::temp_dir(),
        (80, 24),
    )
    .expect("a terminal")
    .expect("cmd starts");
    let _screen = chunks(reader);
    assert_eq!(exit(child.wait().expect("cmd exits")), (3, None));
    drop((master, writer));
}

#[test]
fn a_cmd_script_is_refused_before_a_terminal_and_a_missing_agent_is_a_start_error() {
    let script = program(r"C:\Users\someone\AppData\Roaming\npm\claude.CMD", &[]);
    assert!(spawn(&script, &env(), &std::env::temp_dir(), (80, 24)).is_err());
    let missing = program(r"C:\nonexistent\claude.exe", &[]);
    let started = spawn(&missing, &env(), &std::env::temp_dir(), (80, 24)).expect("a terminal");
    assert!(started.is_err());
}
