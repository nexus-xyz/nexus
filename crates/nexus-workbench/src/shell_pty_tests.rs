use super::*;

fn shells(limits: Limits) -> Shells {
    Shells::new(Shell::sh(), Arc::new(String::new), limits)
}

fn open(shells: &Shells, command: Option<&str>) -> String {
    let args = OpenArgs {
        cols: 80,
        rows: 24,
        command: command.map(str::to_string),
        ..OpenArgs::default()
    };
    shells
        .open(std::env::temp_dir(), &args)
        .unwrap_or_else(|e| panic!("open: {e}"))
}

/// Reads shell `id` from `after` until `done` holds for everything read, or ten seconds pass.
async fn read_until(shells: &Shells, id: &str, done: impl Fn(&str, &ReadOut) -> bool) -> (String, ReadOut) {
    let mut text = String::new();
    let mut after = 0;
    let started = Instant::now();
    loop {
        let read = shells
            .read(id, after, Duration::from_millis(500))
            .await
            .unwrap_or_else(|e| panic!("read: {e}"));
        text.push_str(&String::from_utf8_lossy(&read.bytes()));
        after = read.next;
        if done(&text, &read) {
            return (text, read);
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "gave up; read so far: {text:?}"
        );
    }
}

#[tokio::test]
async fn what_is_typed_comes_back_in_order() {
    let shells = shells(Limits::default());
    let id = open(&shells, None);
    shells
        // Quoted apart: only the output, not the echo of the typed line, holds "two".
        .input(&id, b"echo one-$((1+1)); echo \"tw\"\"o\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let (text, _) = read_until(&shells, &id, |text, _| text.contains("two\r\n")).await;
    let one = text.find("one-2").unwrap_or_else(|| panic!("{text:?}"));
    assert!(one < text.rfind("two").unwrap_or_default());
    let _ = shells.close(&id);
}

#[tokio::test]
async fn the_shell_has_a_terminal_of_the_size_asked_and_resized() {
    let shells = shells(Limits::default());
    let id = open(&shells, None);
    shells.resize(&id, 101, 33).unwrap_or_else(|e| panic!("{e}"));
    shells
        .input(&id, b"echo \"size:$(stty size) term:$TERM\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let (text, _) = read_until(&shells, &id, |text, _| text.contains("term:xterm-256color")).await;
    assert!(text.contains("size:33 101"), "{text:?}");
    let _ = shells.close(&id);
}

#[tokio::test]
async fn a_resize_holds_when_the_shell_writes_the_old_size_back() {
    let shells = shells(Limits::default());
    let id = open(&shells, None);
    shells.resize(&id, 120, 30).unwrap_or_else(|e| panic!("{e}"));
    // As bash's line editor does at each new line: it read the size before the resize, and writes that back after.
    shells
        .input(&id, b"stty rows 24 cols 80; echo \"wr\"\"ote\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let (text, _) = read_until(&shells, &id, |text, _| text.contains("wrote\r\n")).await;
    let after = text.len();
    shells
        .input(&id, b"echo \"si\"\"ze:$(stty size)\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let (text, _) = read_until(&shells, &id, |text, _| text[after.min(text.len())..].contains("size:")).await;
    assert!(text.contains("size:30 120"), "{text:?}");
    let _ = shells.close(&id);
}

#[tokio::test]
async fn a_command_ends_with_its_exit_code_and_all_its_output() {
    let shells = shells(Limits::default());
    let id = open(&shells, Some("printf 'last words'; exit 7"));
    let (text, read) = read_until(&shells, &id, |_, read| read.exited).await;
    assert!(text.contains("last words"), "{text:?}");
    assert_eq!(read.exit_code, Some(7));
    // Read again from the start: the same bytes, still ended.
    let again = shells
        .read(&id, 0, Duration::ZERO)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(String::from_utf8_lossy(&again.bytes()).contains("last words"));
    assert!(again.exited);
}

#[tokio::test]
async fn only_the_newest_output_is_kept_and_a_late_read_says_so() {
    let shells = shells(Limits {
        buffer: 64,
        ..Limits::default()
    });
    let id = open(&shells, Some("head -c 5000 /dev/zero | tr '\\0' x; printf END"));
    let _ = read_until(&shells, &id, |_, read| read.exited).await;
    let late = shells
        .read(&id, 0, Duration::ZERO)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(late.truncated);
    assert!(late.bytes().len() <= 64);
    assert!(String::from_utf8_lossy(&late.bytes()).ends_with("END"));
    assert!(late.next >= 5003);
}

/// Whether `pid` runs: a zombie waits only for its reaper (which may be a subreaper that is slow to reap).
fn alive(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat
            .rsplit_once(')')
            .is_some_and(|(_, rest)| rest.trim_start().starts_with('Z')),
        Err(_) => nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok(),
    }
}

#[tokio::test]
async fn closing_ends_the_shell_and_what_it_started() {
    let shells = shells(Limits::default());
    let id = open(&shells, None);
    shells
        // Quoted apart, so the echo of the typed line does not hold the marker.
        .input(&id, b"sleep 300 & echo \"pi\"\"ds:$$:$!:\"\n")
        .unwrap_or_else(|e| panic!("{e}"));
    let (text, _) = read_until(&shells, &id, |text, _| {
        text.split("pids:")
            .nth(1)
            .is_some_and(|rest| rest.matches(':').count() >= 2)
    })
    .await;
    let mut pids = text
        .split("pids:")
        .nth(1)
        .unwrap_or_default()
        .split(':')
        .filter_map(|pid| pid.trim().parse::<i32>().ok());
    let (shell, sleep) = (pids.next().unwrap_or(0), pids.next().unwrap_or(0));
    assert!(shell > 1 && sleep > 1, "{text:?}");
    assert!(alive(shell) && alive(sleep), "{text:?}");
    shells.close(&id).unwrap_or_else(|e| panic!("{e}"));
    let started = Instant::now();
    while (alive(shell) || alive(sleep)) && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    // A zombie still answers a signal until it is reaped: the shell's reaper reaps it, the sleep's is init.
    assert!(!alive(sleep), "the background job outlived its shell");
    assert!(shells.read(&id, 0, Duration::ZERO).await.is_err());
    assert!(shells.is_empty());
}

#[tokio::test]
async fn an_unused_shell_is_reaped_and_a_full_host_refuses_more() {
    let shells = shells(Limits {
        shells: 1,
        orphan: Duration::from_secs(3600),
        ..Limits::default()
    });
    let id = open(&shells, None);
    let refused = shells.open(
        std::env::temp_dir(),
        &OpenArgs {
            cols: 80,
            rows: 24,
            ..OpenArgs::default()
        },
    );
    assert!(refused.is_err_and(|e| e.contains("1 shells open")));
    shells.reap();
    assert_eq!(shells.len(), 1);
    reaper(&shells).reap();
    assert!(shells.is_empty());
    assert!(shells.input(&id, b"x").is_err_and(|e| e.starts_with(CLOSED)));
}

/// The same shells, where any shell is unused long enough to be reaped.
fn reaper(shells: &Shells) -> Shells {
    Shells {
        limits: Limits {
            orphan: Duration::ZERO,
            ..shells.limits
        },
        ..shells.clone()
    }
}

/// Waits up to five seconds for shell `id`'s job to start.
fn wait_busy(shells: &Shells, id: &str) {
    let started = Instant::now();
    while !shells.get(id).is_ok_and(|pty| pty.busy()) {
        assert!(started.elapsed() < Duration::from_secs(5), "the job never started");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test]
async fn an_unused_shell_with_a_job_running_is_kept_until_the_job_ends() {
    let shells = shells(Limits::default());
    let id = open(&shells, None);
    shells.input(&id, b"sleep 300\n").unwrap_or_else(|e| panic!("{e}"));
    wait_busy(&shells, &id);
    reaper(&shells).reap();
    assert_eq!(shells.len(), 1, "a shell running a job was reaped");
    // Ctrl+C ends the job: back at its prompt, the unused shell goes.
    shells.input(&id, b"\x03").unwrap_or_else(|e| panic!("{e}"));
    let started = Instant::now();
    while !shells.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(5), "an idle shell was kept");
        reaper(&shells).reap();
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A cloud machine stays up and an update waits while a job runs in any of the person's shells, and not for a shell at
/// its prompt.
#[tokio::test]
async fn the_shells_are_busy_only_while_a_job_runs() {
    let shells = shells(Limits::default());
    assert!(!shells.any_busy());
    let _idle = open(&shells, None);
    let id = open(&shells, None);
    assert!(!shells.any_busy(), "two shells at their prompt");
    shells.input(&id, b"sleep 300\n").unwrap_or_else(|e| panic!("{e}"));
    wait_busy(&shells, &id);
    assert!(shells.any_busy(), "a build in one shell");
    let claims = shells.claims();
    assert_eq!(claims.len(), 1, "the idle shell holds nothing: {claims:?}");
    assert_eq!(claims[0].work, crate::lease::Work::Shell);
    assert_eq!(
        claims[0].terminal.as_deref(),
        Some(id.as_str()),
        "a close finds it by this id"
    );
    shells.input(&id, b"\x03").unwrap_or_else(|e| panic!("{e}"));
    let started = Instant::now();
    while shells.any_busy() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the shells stayed busy after the job ended"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    shells.close_all();
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn an_unused_shell_with_a_background_job_is_kept() {
    let shells = shells(Limits::default());
    let id = open(&shells, None);
    shells.input(&id, b"sleep 300 &\n").unwrap_or_else(|e| panic!("{e}"));
    wait_busy(&shells, &id);
    reaper(&shells).reap();
    assert_eq!(shells.len(), 1, "a shell with a background job was reaped");
    shells.close(&id).unwrap_or_else(|e| panic!("{e}"));
}

/// Windows can refuse to say what runs in a shell.
#[test]
fn a_shell_that_cannot_be_read_is_in_use() {
    assert!(super::pty::in_use(1, Err(std::io::ErrorKind::PermissionDenied.into())));
    assert!(super::pty::in_use(1, Ok(true)));
    assert!(!super::pty::in_use(1, Ok(false)));
}

#[tokio::test]
async fn an_unused_shell_running_its_command_is_kept() {
    let shells = shells(Limits::default());
    let id = open(&shells, Some("sleep 300"));
    reaper(&shells).reap();
    assert_eq!(shells.len(), 1, "a shell running its command was reaped");
    shells.close(&id).unwrap_or_else(|e| panic!("{e}"));
}

#[tokio::test]
async fn the_calls_answer_in_their_wire_shape() {
    let shells = shells(Limits::default());
    let dir = std::env::temp_dir();
    let opened = shells
        .answer(
            OPEN,
            json!({ "projectId": "p1", "cols": 90, "rows": 20, "command": "pwd" }),
            |thread, project| {
                assert_eq!((thread, project), (None, Some("p1")));
                Ok(dir.clone())
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let id = opened["id"].as_str().unwrap_or_default().to_string();
    assert!(id.starts_with("sh_"));
    let mut text = String::new();
    let mut after = 0;
    loop {
        let read = shells
            .answer(
                READ,
                json!({ "id": id, "after": after, "waitMs": 2000 }),
                |_, _| unreachable!(),
            )
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let read: ReadOut = serde_json::from_value(read).unwrap_or_else(|e| panic!("{e}"));
        text.push_str(&String::from_utf8_lossy(&read.bytes()));
        after = read.next;
        if read.exited {
            assert_eq!(read.exit_code, Some(0));
            break;
        }
    }
    let canonical = std::fs::canonicalize(&dir).unwrap_or(dir);
    assert!(text.contains(&*canonical.to_string_lossy()), "{text:?}");
    let input = shells
        .answer(INPUT, json!({ "id": "sh_gone", "data": "eA==" }), |_, _| unreachable!())
        .await;
    assert!(input.is_err_and(|e| e.starts_with(CLOSED)));
    let bad = shells
        .answer(INPUT, json!({ "id": id, "data": "not base64!" }), |_, _| unreachable!())
        .await;
    assert!(bad.is_err());
    assert!(
        shells
            .answer(CLOSE, json!({ "id": id }), |_, _| unreachable!())
            .await
            .is_ok()
    );
}

/// Follows shell `id` of session `s` to its end; its output and exit code.
async fn to_the_end(shells: &Shells, id: &str) -> (String, Option<i32>) {
    let mut follow = shells.follow("s", id).expect("a shell of the session");
    let (mut after, mut text) = (0, String::new());
    let followed = async {
        loop {
            match follow.next(after, 64) {
                session::Next::Output { at, bytes, truncated } => {
                    assert_eq!((at, truncated), (after, false));
                    after = at + bytes.len() as u64;
                    text.push_str(&String::from_utf8_lossy(&bytes));
                }
                session::Next::Exit(code) => return code,
                session::Next::Nothing => follow.moved().await,
            }
        }
    };
    let code = tokio::time::timeout(Duration::from_secs(10), followed).await;
    (text, code.expect("the shell ended"))
}

#[tokio::test]
async fn a_sessions_shell_tells_how_it_ended() {
    use nexus_protocol::terminals::TerminalState;
    let shells = shells(Limits::default());
    let end = async |keys: &str| {
        let opened = shells.open_terminal("s", std::env::temp_dir(), (80, 24), None, 1);
        let id = opened.expect("a shell").id;
        shells.write_terminal("s", &id, keys.as_bytes()).expect("typed");
        let (text, code) = to_the_end(&shells, &id).await;
        let now = shells.terminal("s", &id).expect("still listed");
        assert_eq!(now.exit_code, code, "{text:?}");
        assert_eq!(shells.write_terminal("s", &id, b"x"), Err(session::Refusal::Ended));
        assert_eq!(shells.terminal("other", &id), Err(session::Refusal::Gone));
        (now.state, code)
    };
    // One shell at a time: an ended one takes no place.
    assert_eq!(end("exit 0\n").await, (TerminalState::Completed, Some(0)));
    assert_eq!(end("exit 3\n").await, (TerminalState::Failed, Some(3)));
    assert_eq!(end("kill -9 $$\n").await, (TerminalState::Interrupted, None));
}

fn in_session(shells: &Shells, session: &str, command: Option<&str>) -> String {
    let folder = std::env::temp_dir();
    let opened = shells.open_terminal(session, folder, (80, 24), command.map(str::to_owned), 9);
    opened.expect("a shell").id
}

async fn runs(shells: &Shells, id: &str, line: &str, shows: &str) -> u64 {
    shells.input(id, line.as_bytes()).expect("typed");
    read_until(shells, id, |text, _| text.contains(shows)).await.1.next
}

/// An update: `first` keeps the shells of every session but "others", and the next service takes them over.
fn update(first: &Shells, home: &std::path::Path) -> Shells {
    first.keep(home, home, |session| session != "others").expect("kept");
    first.close_all();
    let next = shells(Limits::default());
    next.take_over(home, home);
    next
}

fn ids(shells: &Shells, session: &str) -> Vec<String> {
    let terminals = shells.terminals(session).into_iter();
    terminals.map(|terminal| terminal.id).collect()
}

#[tokio::test]
async fn an_open_shell_comes_back_with_its_old_text_above_a_new_shell() {
    let home = tempfile::tempdir().expect("a folder");
    let first = shells(Limits::default());
    let open = in_session(&first, "s", None);
    let head = runs(&first, &open, "held=1; echo o''ld\n", "old\r\n").await;
    in_session(&first, "s", Some("sleep 60"));
    in_session(&first, "others", None);
    let ended = in_session(&first, "s", None);
    first.input(&ended, b"exit\n").expect("typed");
    read_until(&first, &ended, |_, read| read.exited).await;

    let next = update(&first, home.path());
    next.come_back("s", || false);
    assert!(next.is_empty(), "someone else is signed in");
    for session in ["s", "others"] {
        next.come_back(session, || true);
    }
    assert_eq!(
        ids(&next, "s"),
        std::slice::from_ref(&open),
        "no command, and none that ended"
    );
    assert_eq!(next.len(), 1);

    let (text, _) = read_until(&next, &open, |text, _| text.contains("This is a new shell.")).await;
    assert!(text.contains("old\r\n"), "{text:?}");
    let new = next.read(&open, head, Duration::ZERO).await.expect("read").bytes();
    let new = String::from_utf8_lossy(&new).into_owned();
    assert!(new.contains("This is a new shell.") && !new.contains("old"), "{new:?}");
    runs(&next, &open, "echo is-${held:-new}\n", "is-new\r\n").await;
    next.close_all();
}

#[tokio::test]
async fn the_kept_text_is_the_persons_own_and_goes_at_the_next_start_whatever_it_is() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = tempfile::tempdir().expect("a folder");
    let home = home.path();
    let place = kept::place(home, home).expect("a folder");
    let file = place.join("shells.json");
    let mode = |path: &std::path::Path| std::fs::metadata(path).expect("kept").permissions().mode() & 0o777;
    let day_old = std::time::SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    let changes: [(&str, &dyn Fn()); 4] = [
        ("as it was", &|| {}),
        ("a day old", &|| {
            let file = std::fs::File::options().write(true).open(&file).expect("the file");
            file.set_modified(day_old).expect("an old file");
        }),
        ("cut off", &|| std::fs::write(&file, "{").expect("written")),
        ("a newer form", &|| {
            let text = std::fs::read_to_string(&file).expect("the file");
            std::fs::write(&file, text.replace("\"version\":1", "\"version\":2")).expect("written");
        }),
    ];
    for (name, change) in changes {
        let first = shells(Limits::default());
        in_session(&first, "s", None);
        first.keep(home, home, |_| true).expect("kept");
        first.close_all();
        assert_eq!((mode(&place), mode(&file)), (0o700, 0o600));
        change();
        let next = shells(Limits::default());
        next.take_over(home, home);
        assert!(!place.exists(), "{name}");
        next.come_back("s", || true);
        assert_eq!(next.len(), usize::from(name == "as it was"), "{name}");
        next.close_all();
    }
}

#[tokio::test]
async fn a_deleted_sessions_shell_does_not_come_back() {
    let home = tempfile::tempdir().expect("a folder");
    let first = shells(Limits::default());
    in_session(&first, "s", None);
    let next = update(&first, home.path());
    next.close_all_in("s");
    next.come_back("s", || true);
    assert!(next.is_empty());
}

#[tokio::test]
async fn no_text_is_kept_outside_the_folder_that_the_agents_sandbox_closes() {
    let root = tempfile::tempdir().expect("a folder");
    let (home, open) = (root.path().join("home"), root.path().join("open"));
    std::fs::create_dir_all(home.join(".nexus")).expect("a folder");
    std::fs::create_dir(&open).expect("a folder");
    std::os::unix::fs::symlink(&open, home.join(".nexus").join("shells")).expect("a link");
    let shells = shells(Limits::default());
    in_session(&shells, "s", None);
    shells.keep(&home, root.path(), |_| true).expect_err("a link");
    assert_eq!(std::fs::read_dir(&open).expect("the folder").count(), 0);
    shells.close_all();
}
