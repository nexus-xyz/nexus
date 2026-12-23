//! The ConPTY relay with real programs. A read blocks until a ConPTY closes, so the screen is read on its own thread,
//! and every wait has a deadline.
//!
//! portable_pty opens the ConPTY to inherit the cursor: before the program runs, the ConPTY asks for the cursor's
//! position (`ESC[6n`) and waits for the answer. In a run the person's console answers through the key relay. Here the
//! test answers.

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use super::*;

/// PowerShell took 21 s to start on a cold `windows-latest` runner. A hang fails at this deadline instead.
const DEADLINE: Duration = Duration::from_secs(90);
const CURSOR_QUERY: &str = "\x1b[6n";
const CURSOR_ANSWER: &[u8] = b"\x1b[1;1R";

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

/// Reads the screen until it shows `wanted`, and returns what it showed.
fn read_until(chunks: &Receiver<Vec<u8>>, wanted: &str) -> String {
    let mut seen = Vec::new();
    let started = Instant::now();
    while !String::from_utf8_lossy(&seen).contains(wanted) {
        match chunks.recv_timeout(DEADLINE.saturating_sub(started.elapsed())) {
            Ok(chunk) => seen.extend_from_slice(&chunk),
            Err(_) => panic!("never saw {wanted:?}: {:?}", String::from_utf8_lossy(&seen)),
        }
    }
    String::from_utf8_lossy(&seen).into_owned()
}

/// The child's exit, or a panic once [`DEADLINE`] passed. The child is killed then, so the runner goes on.
fn wait(mut child: Child) -> portable_pty::ExitStatus {
    let mut killer = child.clone_killer();
    let (send, exited) = channel();
    std::thread::spawn(move || {
        let _ = send.send(child.wait());
    });
    match exited.recv_timeout(DEADLINE) {
        Ok(status) => status.expect("the child's status"),
        Err(_) => {
            let _ = killer.kill();
            panic!("the child did not exit");
        }
    }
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
        child,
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
    read_until(&screen, CURSOR_QUERY);
    control.typed(CURSOR_ANSWER).expect("answered");
    control.typed(b"hello from the keys\r").expect("typed");
    read_until(&screen, "got:hello from the keys");
    assert_eq!(exit(wait(child)), (0, None));
    drop(master);
}

#[test]
fn the_exit_code_passes_through() {
    let Spawned {
        child,
        master,
        reader,
        mut writer,
    } = spawn(
        &program("cmd.exe", &["/d", "/c", "exit 3"]),
        &env(),
        &std::env::temp_dir(),
        (80, 24),
    )
    .expect("a terminal")
    .expect("cmd starts");
    let screen = chunks(reader);
    read_until(&screen, CURSOR_QUERY);
    writer.write_all(CURSOR_ANSWER).expect("answered");
    assert_eq!(exit(wait(child)), (3, None));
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
