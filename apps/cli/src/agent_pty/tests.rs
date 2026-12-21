use std::time::{Duration, Instant};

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
