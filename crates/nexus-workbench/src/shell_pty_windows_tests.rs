//! A command in a new shell reaches cmd as written, quotes included (#3856).
use super::*;

#[tokio::test]
async fn a_quoted_command_runs_as_written() {
    let shells = Shells::new(Shell::sh(), Arc::new(String::new), Limits::default());
    let args = OpenArgs {
        cols: 120,
        rows: 24,
        command: Some(r#"echo "two words" & cmd /d /c "echo "nested" & echo [%TERM%] 100%" & exit /b 7"#.into()),
        ..OpenArgs::default()
    };
    let id = shells
        .open(std::env::temp_dir(), &args)
        .unwrap_or_else(|e| panic!("open: {e}"));
    // ConPTY asks where the cursor is before the command runs; the app's terminal answers.
    shells.input(&id, b"\x1b[1;1R").unwrap_or_else(|e| panic!("{e}"));
    let mut text = String::new();
    let mut after = 0;
    let started = Instant::now();
    let read = loop {
        let read = shells
            .read(&id, after, Duration::from_millis(500))
            .await
            .unwrap_or_else(|e| panic!("read: {e}"));
        text.push_str(&String::from_utf8_lossy(&read.bytes()));
        after = read.next;
        if read.exited {
            break read;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "gave up; read so far: {text:?}"
        );
    };
    assert_eq!(read.exit_code, Some(7), "{text:?}");
    assert!(text.contains(r#""two words""#), "{text:?}");
    assert!(text.contains(r#""nested""#), "{text:?}");
    assert!(text.contains("[xterm-256color] 100%"), "{text:?}");
    assert!(!text.contains(r#"\""#), "{text:?}");
    let _ = shells.close(&id);
}
