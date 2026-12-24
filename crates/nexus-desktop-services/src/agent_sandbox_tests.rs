use std::path::{Path, PathBuf};

use nexus_desktop_core::agent_sandbox::sandbox_policy;

use super::*;

#[test]
fn sandbox_launch_decision_requires_a_working_tool_and_absolute_home() {
    let home = std::env::temp_dir();
    for kind in [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied] {
        let error = launch_decision(Policy::Desktop, Some(&home), || Err::<(), _>(kind.into()))
            .expect_err("a tool error must stop the launch");
        assert_eq!(error.kind(), kind);
    }
    for home in [None, Some(Path::new("relative/home"))] {
        assert!(
            launch_decision(Policy::Desktop, home, || -> io::Result<()> {
                panic!("home must be valid before probing the tool")
            },)
            .is_err()
        );
    }
}

#[test]
fn sandbox_launch_decision_preserves_the_explicit_exemptions() {
    for (enabled, os, agent) in [
        (false, Os::Linux, SessionAgent::Acp),
        (true, Os::Linux, SessionAgent::Nexus),
        (true, Os::Mac, SessionAgent::Codex),
    ] {
        let decision = launch_decision(sandbox_policy(enabled, os, agent), None, || -> io::Result<()> {
            panic!("an exempt launch must not probe the tool")
        });
        assert!(decision.expect("the exemption allows launch").is_none());
    }
}

/// A folder with a closed part, an open folder inside it, and a file outside.
struct Tree {
    root: PathBuf,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let root = std::env::temp_dir().join(format!("nexus-agent-sandbox-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("closed").join("open")).expect("folders");
        std::fs::create_dir_all(root.join("elsewhere")).expect("folders");
        std::fs::write(root.join("closed").join("secret.txt"), "closed words").expect("file");
        std::fs::write(root.join("closed").join("open").join("page.txt"), "open words").expect("file");
        std::fs::write(root.join("elsewhere").join("plain.txt"), "plain words").expect("file");
        Tree { root }
    }

    fn plan(&self) -> Plan {
        Plan {
            closed: vec![self.root.join("closed")],
            open: vec![self.root.join("closed").join("open")],
            ..Plan::default()
        }
    }

    fn secret(&self) -> PathBuf {
        self.root.join("closed").join("secret.txt")
    }

    fn page(&self) -> PathBuf {
        self.root.join("closed").join("open").join("page.txt")
    }

    fn plain(&self) -> PathBuf {
        self.root.join("elsewhere").join("plain.txt")
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(unix)]
#[test]
fn desktop_service_secrets_follow_the_locked_store_and_only_migrate_the_default_cache() {
    use nexus_workbench::secret_files;

    // Each service process selects its store once. Give each case its own home and launch hook.
    const STORE: &str = "NEXUS_TEST_SECRET_STORE";
    const NAME: &str =
        "agent_sandbox::tests::desktop_service_secrets_follow_the_locked_store_and_only_migrate_the_default_cache";
    let Ok(case) = std::env::var(STORE) else {
        for case in ["default", "custom"] {
            let temp = tempfile::tempdir().expect("isolated home");
            let done = nexus_workbench::process::command(std::env::current_exe().expect("test binary"))
                .args(["--exact", NAME])
                .env(STORE, case)
                .env("HOME", temp.path())
                .status()
                .expect("run service fixture");
            assert!(done.success(), "{case} store");
            assert!(temp.path().join("checked").exists(), "service fixture ran");
        }
        return;
    };
    let home = home().expect("fixture home");
    assert!(home.starts_with(std::env::temp_dir()));
    let default = crate::paths::data_dir().expect("default store");
    let data = if case == "default" {
        default.clone()
    } else {
        home.join("custom")
    };
    let old = secret_files::write(&crate::paths::cache_dir().join(FOLDER), "session", "legacy").expect("old cache");
    let root = policy::secrets_base(&home);
    let expected = secret_files::store_base(&root, &data);
    let selected = service_secrets(&data);
    #[cfg(target_os = "linux")]
    {
        let plan = plan_with_install(&home, None);
        for path in ["token", "outside-access.json", "run/service.sock"] {
            assert!(plan.files.contains(&data.join(path)));
            if data != default {
                assert!(!plan.files.contains(&default.join(path)));
            }
        }
    }
    assert_eq!(selected, expected);
    assert_eq!(store_secrets(&root), selected);
    assert_eq!(old.is_file(), data != default);
    let file = secret_files::write(&selected, "session", "fixture").expect("service file");
    assert_eq!(
        file.parent(),
        Some(secret_files::session_dir(&expected, "session").as_path())
    );
    std::fs::write(home.join("checked"), []).expect("fixture completed");
}

#[cfg(unix)]
#[test]
fn the_old_secrets_folder_goes_only_when_no_folder_on_its_way_is_a_link() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().expect("temp dir");
    let old_secrets = |root: &Path| root.join("nexus-desktop-gpui").join("secret-files");
    let fill = |dir: &Path| {
        std::fs::create_dir_all(dir.join("session")).expect("folders");
        std::fs::write(dir.join("session").join("value"), "words").expect("file");
    };

    let plain = temp.path().join("plain");
    fill(&old_secrets(&plain));
    remove_unless_linked(&plain, &old_secrets(&plain));
    assert!(!old_secrets(&plain).exists());
    assert!(
        plain.join("nexus-desktop-gpui").is_dir(),
        "only the secrets folder goes"
    );

    // The app's cache folder, or the cache root itself, is a link to a folder with its own `secret-files`.
    let elsewhere = temp.path().join("elsewhere");
    fill(&old_secrets(&elsewhere));
    let linked_app = temp.path().join("linked-app");
    std::fs::create_dir(&linked_app).expect("cache root");
    symlink(
        elsewhere.join("nexus-desktop-gpui"),
        linked_app.join("nexus-desktop-gpui"),
    )
    .expect("app link");
    remove_unless_linked(&linked_app, &old_secrets(&linked_app));
    let linked_root = temp.path().join("linked-root");
    symlink(&elsewhere, &linked_root).expect("root link");
    remove_unless_linked(&linked_root, &old_secrets(&linked_root));
    assert!(old_secrets(&elsewhere).join("session").join("value").is_file());
}

#[cfg(unix)]
fn command(spawn: &Spawn) -> std::process::Command {
    let mut command = nexus_workbench::process::command(&spawn.program);
    command.args(&spawn.args);
    command
}

/// Runs `spawn` and returns whether it succeeded and what it printed.
#[cfg(unix)]
fn run(spawn: &Spawn) -> (bool, String) {
    let output = command(spawn).output().expect("the sandbox starts");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
    )
}

#[cfg(unix)]
fn cat(path: &Path) -> Spawn {
    Spawn {
        program: "/bin/cat".into(),
        args: vec![path.to_string_lossy().into_owned()],
        env: Default::default(),
        cwd: std::env::temp_dir(),
    }
}

/// Whether this system can start the sandbox.
#[cfg(unix)]
fn can_sandbox() -> bool {
    #[cfg(target_os = "linux")]
    if trusted_executables(BWRAP_PATHS.map(Path::new)).next().is_none() {
        eprintln!("Sandbox test skipped. No bubblewrap at a trusted system path.");
        return false;
    }
    tool(None).expect("start the sandbox with the system tool");
    true
}

#[cfg(unix)]
#[test]
fn the_availability_check_uses_the_probe_deadline() {
    use std::time::{Duration, Instant};
    let mut command = nexus_workbench::process::command("/bin/sleep");
    command.arg("1");
    assert!(!probe_sandbox(
        command,
        Some(Instant::now() + Duration::from_millis(50))
    ));
}

#[cfg(target_os = "macos")]
#[test]
fn seatbelt_tool_starts() {
    tool(None).expect("sandbox-exec must run on macOS");
}

#[cfg(unix)]
#[test]
fn a_sandboxed_command_cannot_read_a_closed_folder() {
    if !can_sandbox() {
        return;
    }
    let tree = Tree::new("read");
    let plan = tree.plan();
    let (read, _) = run(&sandboxed(cat(&tree.secret()), &plan));
    assert!(!read, "the closed file was read");
    let (read, text) = run(&sandboxed(cat(&tree.page()), &plan));
    assert!(read && text == "open words", "the open folder stays readable");
    let (read, text) = run(&sandboxed(cat(&tree.plain()), &plan));
    assert!(read && text == "plain words", "the rest stays readable");
    // A file written in the open folder from inside lands on disk.
    let written = tree.root.join("closed").join("open").join("written.txt");
    let write = Spawn {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), format!("echo hi > '{}'", written.display())],
        env: Default::default(),
        cwd: std::env::temp_dir(),
    };
    assert!(run(&sandboxed(write, &plan)).0);
    assert_eq!(std::fs::read_to_string(&written).expect("written").trim(), "hi");
}

#[cfg(unix)]
#[test]
fn the_sandbox_keeps_the_cli_executable_and_read_only() {
    use std::os::unix::fs::PermissionsExt;

    if !can_sandbox() {
        return;
    }
    let home = tempfile::tempdir().expect("fixture home");
    let home = home.path();
    #[cfg(not(target_os = "linux"))]
    ensure_folders(home, None).expect("prepare the sandbox folders");
    let install = home.join("custom-install");
    for name in ["bin", "lib"] {
        std::fs::create_dir_all(install.join(name)).expect("install fixture folder");
    }
    let cli = install.join("bin/nexus");
    let lib = install.join("lib/nexus");
    std::fs::write(&cli, "#!/bin/sh\nexec \"$1\"\n").expect("install fixture wrapper");
    std::fs::write(&lib, "#!/bin/sh\nprintf 'fixture CLI'\n").expect("install fixture program");
    for program in [&cli, &lib] {
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).expect("set executable");
    }

    let plan = plan_with_install(home, Some(&install));
    #[cfg(target_os = "linux")]
    linux::prepare_owned(&plan).expect("prepare Linux folders");
    let spawn = Spawn {
        program: cli.clone(),
        args: vec![lib.to_string_lossy().into_owned()],
        env: Default::default(),
        cwd: home.to_owned(),
    };
    assert_eq!(run(&sandboxed(spawn, &plan)), (true, "fixture CLI".into()));
    let write = |path: &Path| {
        let write = Spawn {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "printf changed > \"$1\"".into(),
                "fixture".into(),
                path.display().to_string(),
            ],
            env: Default::default(),
            cwd: home.to_owned(),
        };
        run(&sandboxed(write, &plan)).0
    };
    for program in [cli, lib] {
        assert!(!write(&program), "{} was writable", program.display());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_sandboxed_command_gets_its_own_pid_namespace_and_proc() {
    if !can_sandbox() {
        return;
    }
    let tree = Tree::new("pid");
    let host_namespace = std::fs::read_link("/proc/self/ns/pid").expect("host PID namespace");
    let inspect = Spawn {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            // The PID reported by procfs must match the PID the kernel gives the shell.
            r#"read -r pid rest < /proc/self/stat && test "$pid" = "$$" && readlink /proc/self/ns/pid"#.into(),
        ],
        env: Default::default(),
        cwd: std::env::temp_dir(),
    };
    let (read, namespace) = run(&sandboxed(inspect, &tree.plan()));
    assert!(read, "the sandbox's /proc must use its local PIDs");
    assert_ne!(
        Path::new(namespace.trim()),
        host_namespace,
        "PID namespaces must differ"
    );
}

/// Runs `bwrap <inner_args> -- /bin/echo nested` inside the sandbox of a fresh tree `name`, and checks that it
/// started.
#[cfg(target_os = "linux")]
fn assert_nested_starts(name: &str, inner_args: &[&str]) {
    let tree = Tree::new(name);
    let plan = tree.plan();
    let mut args: Vec<String> = inner_args.iter().map(|arg| arg.to_string()).collect();
    args.extend(["--", "/bin/echo", "nested"].map(String::from));
    let spawn = Spawn {
        program: "bwrap".into(),
        args,
        env: Default::default(),
        cwd: std::env::temp_dir(),
    };
    let (started, text) = run(&sandboxed(spawn, &plan));
    assert!(started && text.trim() == "nested", "{inner_args:?}: {text}");
}

#[cfg(unix)]
#[test]
fn a_running_sandbox_reads_only_its_own_secret_files_through_cleanup() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;

    use nexus_workbench::secret_files;

    if !can_sandbox() {
        return;
    }
    let tree = Tree::new("secret-files");
    let root = policy::secrets_base(&tree.root);
    let data = crate::paths::data_dir().expect("app store");
    let base = secret_files::store_base(&root, &data);
    let sibling = secret_files::store_base(&root, &tree.root.join("second-store"));
    let same_session = secret_files::write(&sibling, "own", "other store").expect("other store file");
    let grants = secret_files::Grants::default();
    let first = grants
        .issue(
            &base,
            &nexus_workbench::app_socket::Grant {
                thread: "own".into(),
                run: "run".into(),
                scope: "org".into(),
                sign_in: "me".into(),
            },
            "key",
            "first\n",
            false,
        )
        .expect("first file")
        .path;
    let other = secret_files::write(&base, "other", "other\n").expect("other file");
    let own = secret_files::session_dir(&base, "own");

    // One sandbox runs the whole time, as an agent does: it runs each line it gets as a shell command, then prints
    // `=ok` or `=no`.
    let agent = Spawn {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            "while IFS= read -r line; do if /bin/sh -c \"$line\" 2>/dev/null; then echo =ok; else echo =no; fi; done"
                .into(),
        ],
        env: Default::default(),
        cwd: tree.root.clone(),
    };
    let wrapped = wrap_with(
        &agent,
        SessionAgent::Antigravity,
        Some("own"),
        &tree.root,
        tool(None).expect("sandbox available"),
        true,
    )
    .expect("prepare sandbox");
    let mut agent = command(&wrapped)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("sandboxed agent");
    let mut input = agent.stdin.take().expect("agent stdin");
    let mut output = BufReader::new(agent.stdout.take().expect("agent stdout"));
    let mut ask = |line: String| {
        writeln!(input, "{line}").expect("send a command");
        let mut printed = String::new();
        loop {
            let mut next = String::new();
            assert!(
                output.read_line(&mut next).expect("agent output") > 0,
                "the agent ended"
            );
            match next.as_str() {
                "=ok\n" => return (true, printed),
                "=no\n" => return (false, printed),
                _ => printed.push_str(&next),
            }
        }
    };
    let quoted = |path: &Path| format!("'{}'", path.display());
    let cat = |path: &Path| format!("/bin/cat {}", quoted(path));
    assert!(!ask(cat(&other)).0, "the other session's file was read");
    assert!(!ask(cat(&same_session)).0, "same session in a different store");
    // Moving the closed folder or the open one aside from inside fails: the app's next files land where they were.
    if cfg!(target_os = "linux") {
        for (from, to) in [(&root, tree.root.join("moved")), (&own, base.join("moved"))] {
            assert!(
                !ask(format!("/bin/mv {} {}", quoted(from), quoted(&to))).0,
                "{} was moved",
                from.display()
            );
            assert!(from.is_dir() && !to.exists());
        }
    }
    // A file the app writes for another session while this agent runs stays closed to it.
    let other_late = secret_files::write(&base, "other", "other late\n").expect("other file after launch");
    assert!(!ask(cat(&other_late)).0, "the other session's new file was read");
    let mut read = |path: &Path, expected: &str| assert_eq!(ask(cat(path)), (true, expected.to_string()));
    read(&first, "first\n");
    let late = secret_files::write(&base, "own", "late\n").expect("file after launch");
    read(&late, "late\n");
    secret_files::remove(&late);
    grants.end_run("run");
    assert!(!first.exists());
    let next = secret_files::write(&base, "own", "next\n").expect("file after removal");
    read(&next, "next\n");
    secret_files::clear_files(&base);
    assert!(!next.exists());
    assert!(same_session.is_file());
    let final_file = secret_files::write(&base, "own", "last\n").expect("file after startup cleanup");
    read(&final_file, "last\n");
    assert!(!ask(cat(&other)).0, "the other session's file was read");
    drop(input);
    assert!(agent.wait().expect("the agent exits").success());
}

/// Codex and Claude Code start sandboxes of their own (bubblewrap or Landlock on Linux): one must still start inside
/// this one. macOS cannot start a Seatbelt sandbox inside another, so Codex is left out there
/// (`nexus_desktop_core::agent_sandbox::left_out`).
#[cfg(target_os = "linux")]
#[test]
fn a_sandbox_starts_inside_the_sandbox() {
    if !can_sandbox() {
        return;
    }
    assert_nested_starts("nested", &["--dev-bind", "/", "/"]);
}

/// Claude Code's and Codex's Linux sandboxes make a process namespace and procfs of their own inside this one.
#[cfg(target_os = "linux")]
#[test]
fn a_sandbox_with_its_own_processes_starts_inside_the_sandbox() {
    if !can_sandbox() {
        return;
    }
    assert_nested_starts(
        "nested-pid",
        &["--dev-bind", "/", "/", "--unshare-pid", "--proc", "/proc"],
    );
}

#[cfg(windows)]
#[test]
fn a_probe_launcher_receives_the_desktops_folder_policy() {
    let tree = Tree::new("parent-folders");
    let spawn = Spawn {
        program: "agent.exe".into(),
        args: vec!["--version".into()],
        env: [(
            "HOME".into(),
            tree.root.join("elsewhere").to_string_lossy().into_owned(),
        )]
        .into(),
        cwd: tree.root.clone(),
    };
    let install = tree.root.join("custom-install");
    let plan = plan_with_install(&tree.root, Some(&install));
    assert!(plan.closed.contains(&install));
    assert!(plan.read_only.contains(&install.join("bin")));
    let wrapped = windows_launcher(
        spawn,
        "nexus.exe".into(),
        plan.clone(),
        &tree.root,
        Some(install.clone()),
    )
    .expect("launcher");
    let received: WindowsLauncherContext = serde_json::from_str(&wrapped.args[1]).expect("context");
    assert_eq!(received.home, tree.root);
    assert_eq!(received.install, Some(install));
    assert!(received.data.is_absolute());
    assert!(received.icacls.is_absolute());
    assert_eq!(received.plan, plan);
    assert_eq!(wrapped.args[2..], ["agent.exe", "--version"]);
}

#[cfg(windows)]
#[test]
fn a_windows_probe_preserves_stdout_and_exit_status() {
    nexus_workbench::agent_sandbox::install_windows_probe_jobs();
    let mut command = nexus_workbench::process::command("cmd.exe");
    command.args(["/d", "/c", "echo checked& exit /b 7"]);
    let (status, stdout) =
        nexus_workbench::process::stdout_within(command, std::time::Duration::from_secs(5)).expect("probe output");
    assert_eq!(stdout.trim(), "checked");
    assert_eq!(status.code(), Some(7));
}

#[cfg(windows)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum WindowsProbeEnd {
    Success,
    Grace,
    Timeout,
}

#[cfg(windows)]
#[test]
fn a_successful_windows_probe_leaves_its_descendant_running() {
    windows_probe_tree(
        "a_successful_windows_probe_leaves_its_descendant_running",
        WindowsProbeEnd::Success,
        true,
    );
}

#[cfg(windows)]
#[test]
fn a_timed_out_windows_probe_ends_its_descendant_after_the_renewal_grace() {
    windows_probe_tree(
        "a_timed_out_windows_probe_ends_its_descendant_after_the_renewal_grace",
        WindowsProbeEnd::Grace,
        true,
    );
}

#[cfg(windows)]
#[test]
fn a_windows_probe_without_desktop_ends_its_descendant_on_timeout() {
    const NO_DESKTOP: &str = "NEXUS_PROBE_FIXTURE_NO_DESKTOP";
    let name = "a_windows_probe_without_desktop_ends_its_descendant_on_timeout";
    if std::env::var_os(NO_DESKTOP).is_none() {
        let (_, module) = module_path!().split_once("::").expect("test module");
        let status = nexus_workbench::process::command(std::env::current_exe().expect("test executable"))
            .args(["--exact", &format!("{module}::{name}")])
            .env(NO_DESKTOP, "1")
            .status()
            .expect("run without Desktop hooks");
        assert!(status.success());
    } else {
        windows_probe_tree(name, WindowsProbeEnd::Timeout, false);
    }
}

#[cfg(windows)]
fn windows_probe_tree(name: &str, behavior: WindowsProbeEnd, desktop: bool) {
    use nexus_workbench::agent_sandbox::{ProbeEnd, spawn_prepared_probe};
    use std::time::{Duration, Instant};

    const MARKER: &str = "NEXUS_WINDOWS_PROBE_TEST_MARKER";
    const LEAF: &str = "NEXUS_WINDOWS_PROBE_TEST_LEAF";
    let executable = std::env::current_exe().expect("fixture executable");
    let (_, module) = module_path!().split_once("::").expect("test module");
    let test = format!("{module}::{name}");
    let limit = Duration::from_secs(5);
    if let Some(marker) = std::env::var_os(MARKER).map(PathBuf::from) {
        if std::env::var_os(LEAF).is_some() {
            std::fs::write(&marker, std::process::id().to_string()).expect("record descendant PID");
            let done = marker.with_extension("done");
            let deadline = Instant::now() + Duration::from_secs(12);
            while !done.exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
        } else {
            let mut descendant = nexus_workbench::process::command(executable)
                .args(["--exact", &test])
                .env(LEAF, "1")
                .spawn()
                .expect("start descendant");
            if behavior == WindowsProbeEnd::Success {
                // Leave this process alive when the probe exits successfully.
                std::thread::spawn(move || {
                    let _ = descendant.wait();
                });
                let deadline = Instant::now() + limit;
                while !marker.exists() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(10));
                }
            } else {
                let _ = descendant.wait();
            }
        }
        return;
    }

    if desktop {
        nexus_workbench::agent_sandbox::install_windows_probe_jobs();
    }
    let tree = Tree::new("windows-probe-tree");
    let marker = tree.root.join("descendant");
    let mut env: std::collections::HashMap<String, String> = std::env::vars().collect();
    env.insert(MARKER.into(), marker.to_string_lossy().into_owned());
    let spawn = Spawn {
        program: executable,
        args: vec!["--exact".into(), test],
        env,
        cwd: tree.root.clone(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let end = if behavior == WindowsProbeEnd::Grace {
            ProbeEnd::RenewLogin
        } else {
            ProbeEnd::Immediate
        };
        let mut child = spawn_prepared_probe(&spawn, Instant::now() + limit, end).expect("start probe");
        let pid = tokio::time::timeout(limit, async {
            loop {
                if let Ok(pid) = std::fs::read_to_string(&marker)
                    && pid.parse::<u32>().is_ok()
                {
                    break pid;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("observe the descendant");
        let running = || windows_pid_running(&pid);
        assert!(running(), "the descendant has started");
        if behavior == WindowsProbeEnd::Success {
            assert!(
                tokio::time::timeout(limit, child.wait())
                    .await
                    .expect("probe ended")
                    .expect("exit status")
                    .success()
            );
            drop(child);
            assert!(running(), "a successful probe ended its descendant");
            std::fs::write(marker.with_extension("done"), "").expect("release the descendant");
        } else {
            assert!(
                tokio::time::timeout(Duration::from_millis(50), child.wait())
                    .await
                    .is_err()
            );
            if behavior == WindowsProbeEnd::Grace {
                child.retire_after(Duration::from_secs(2));
                assert!(running(), "the renewal grace ended the descendant early");
            } else {
                drop(child);
            }
            tokio::time::timeout(limit, async {
                while running() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("the descendant still runs after the probe cleanup");
        }
    });
}

#[cfg(windows)]
fn windows_pid_running(pid: &str) -> bool {
    let filter = format!("PID eq {pid}");
    let tasks = nexus_workbench::process::command("tasklist.exe")
        .args(["/fi", &filter, "/fo", "csv", "/nh"])
        .output()
        .expect("list descendant PID");
    assert!(tasks.status.success(), "tasklist did not answer");
    String::from_utf8_lossy(&tasks.stdout).lines().any(|line| {
        line.split(',')
            .nth(1)
            .is_some_and(|value| value.trim_matches('"') == pid)
    })
}

#[cfg(windows)]
#[test]
fn a_restricted_command_cannot_read_a_closed_folder() {
    use std::os::windows::fs::OpenOptionsExt;

    const WRITE_DAC: u32 = 0x0004_0000;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let fixture = std::env::current_exe().expect("test executable");
    if fixture.ends_with("nexus.exe") {
        let result = std::fs::OpenOptions::new()
            .access_mode(WRITE_DAC)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(fixture.parent().expect("fixture bin directory"));
        assert_eq!(result.expect_err("ACL access").kind(), io::ErrorKind::PermissionDenied);
        return;
    }

    let tree = Tree::new("restricted");
    let mut plan = tree.plan();
    use policy::WindowsAccess::*;
    let bin = tree.root.join("closed/bin");
    let lib = tree.root.join("closed/lib");
    let cli = bin.join("nexus.exe");
    std::fs::create_dir(&lib).expect("installer library directory");
    std::fs::create_dir(&bin).expect("installer directory");
    std::fs::copy(&fixture, &cli).expect("copy fixture executable");
    let applied = nexus_workbench::process::command("icacls")
        .args(policy::icacls_args(&bin, policy::WindowsAccess::Open))
        .status()
        .expect("apply the previous launch's CLI access");
    assert!(applied.success());
    plan.read_only.extend([bin.clone(), lib.clone()]);
    close_folders(&plan).expect("apply folder ACLs");
    close_folders(&plan).expect("apply folder ACLs again");
    for (folder, entries) in [
        (tree.root.join("closed"), &[Closed, Owner][..]),
        (bin, &[DenyChanges, ReadExecute, Owner][..]),
        (lib, &[DenyChanges, ReadExecute, Owner][..]),
    ] {
        let dacl = super::windows_access::folder_dacl(&folder, &super::windows_access::icacls().expect("icacls path"))
            .expect("read folder DACL");
        for &entry in entries {
            assert_eq!(policy::icacls_entry_count(&dacl, entry), 1, "{folder:?}: {dacl}");
        }
    }
    let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
    let restricted = |args: &[&str], path: &Path| {
        let mut command = vec![comspec.clone(), "/d".into(), "/c".into()];
        command.extend(args.iter().map(ToString::to_string));
        command.push(path.to_string_lossy().into_owned());
        let line = policy::windows_command_line(&command);
        nexus_process_tree::restricted::run_restricted(line.as_ref()).expect("started")
    };
    assert_ne!(restricted(&["type"], &tree.secret()), 0, "the closed file was read");
    assert_eq!(restricted(&["type"], &tree.page()), 0, "the open folder stays readable");
    assert_eq!(restricted(&["type"], &tree.plain()), 0, "the rest stays readable");
    let launch = policy::windows_command_line(&[
        cli.to_string_lossy().into_owned(),
        "--exact".into(),
        "agent_sandbox::tests::a_restricted_command_cannot_read_a_closed_folder".into(),
    ]);
    assert_eq!(
        nexus_process_tree::restricted::run_restricted(launch.as_ref()).expect("run CLI fixture"),
        0
    );
    assert_ne!(restricted(&["echo", "changed", ">"], &cli), 0, "the CLI was writable");
    assert_eq!(
        restricted(&["echo", "changed", ">"], &tree.page()),
        0,
        "pages stay writable"
    );
    // The person's own processes still read it.
    assert_eq!(std::fs::read_to_string(tree.secret()).expect("read"), "closed words");
    assert_eq!(
        std::fs::metadata(cli).expect("CLI metadata").len(),
        std::fs::metadata(fixture).expect("fixture metadata").len()
    );
    assert_eq!(
        std::fs::read_to_string(tree.page()).expect("read page").trim(),
        "changed"
    );
}

#[cfg(windows)]
#[test]
fn sandbox_folder_error_names_the_path_it_could_not_protect() {
    let file = tempfile::NamedTempFile::new().expect("fixture file");
    let plan = Plan {
        closed: vec![file.path().to_owned()],
        ..Plan::default()
    };
    let error = close_folders(&plan).expect_err("a file cannot serve as a protected folder");
    assert!(error.to_string().contains(&file.path().display().to_string()));
}

#[test]
fn coding_probes_only_bypass_the_wrapper_for_platform_exceptions() {
    let tree = Tree::new("probe-policy");
    for agent in SessionAgent::ALL.into_iter().filter(|agent| agent.coding().is_some()) {
        let decision = launch_decision(sandbox_policy(true, Os::this(), agent), Some(&tree.root), || tool(None));
        assert_eq!(
            matches!(decision, Ok(None)),
            policy::left_out(Os::this(), agent),
            "{agent:?}"
        );
    }
}

#[test]
fn macos_claude_launch_requires_the_desktop_sandbox() {
    let home = std::env::temp_dir();
    let decision = launch_decision(sandbox_policy(true, Os::Mac, SessionAgent::Claude), Some(&home), || {
        Ok(())
    });
    assert_eq!(decision.expect("sandbox available"), Some((home.as_path(), ())));
}

#[cfg(unix)]
#[test]
fn a_probe_keeps_session_secrets_closed_and_returns_stdout_and_exit_status() {
    use std::time::Duration;

    if !can_sandbox() {
        return;
    }
    let tree = Tree::new("probe");
    let base = store_secrets(&policy::secrets_base(&tree.root));
    let file = nexus_workbench::secret_files::write(&base, "session", "secret").expect("session secret");
    let probe = Spawn {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            r#"test ! -r "$1" || exit 1; printf 'checked'; exit 7"#.into(),
            "sh".into(),
            file.to_str().expect("test path").into(),
        ],
        env: Default::default(),
        cwd: tree.root.clone(),
    };
    let wrapped = wrap_with(
        &probe,
        SessionAgent::Claude,
        None,
        &tree.root,
        tool(None).expect("sandbox available"),
        true,
    )
    .expect("prepare sandbox");
    let (status, stdout) =
        nexus_workbench::process::stdout_within(command(&wrapped), Duration::from_secs(5)).expect("probe output");
    assert_eq!(status.code(), Some(7));
    assert_eq!(stdout, "checked");
}

#[cfg(unix)]
#[test]
fn a_sandboxed_probe_timeout_ends_its_descendant() {
    use std::time::{Duration, Instant};
    use tokio::io::{AsyncBufReadExt, BufReader};

    if !can_sandbox() {
        return;
    }
    let tree = Tree::new("probe-timeout");
    let marker = tree.root.display().to_string();
    let probe = Spawn {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            "NEXUS_PROBE_DESCENDANT=$1 /bin/sleep 30 & wait".into(),
            "sh".into(),
            marker.clone(),
        ],
        env: Default::default(),
        cwd: tree.root.clone(),
    };
    let wrapped = wrap_with(
        &probe,
        SessionAgent::Claude,
        None,
        &tree.root,
        tool(None).expect("sandbox available"),
        true,
    )
    .expect("prepare sandbox");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let mut child = nexus_workbench::agent_sandbox::spawn_prepared_probe(
            &wrapped,
            Instant::now() + Duration::from_secs(5),
            nexus_workbench::agent_sandbox::ProbeEnd::Immediate,
        )
        .expect("start the sandbox");
        let descendants = || nexus_process_tree::with_env("NEXUS_PROBE_DESCENDANT", |value| value == marker);
        let pid = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(pid) = descendants().into_iter().next() {
                    break pid;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the descendant started");
        let mut lines = BufReader::new(child.take_stdout().expect("probe stdout")).lines();
        assert!(
            tokio::time::timeout(Duration::from_millis(50), lines.next_line())
                .await
                .is_err()
        );
        drop(child);
        assert!(
            tokio::time::timeout(Duration::from_secs(2), async {
                while descendants().contains(&pid) {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .is_ok(),
            "the sandboxed descendant still runs after cancellation"
        );
    });
}

#[cfg(target_os = "linux")]
#[test]
fn a_nonrenewing_bubblewrap_probe_ends_with_its_parent() {
    use nexus_workbench::agent_sandbox::ProbeEnd;
    use std::time::{Duration, Instant};

    const MARKER: &str = "NEXUS_PROBE_PARENT_TEST";
    if let Some(root) = std::env::var_os(MARKER).map(PathBuf::from) {
        let probe = Spawn {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "NEXUS_PROBE_PARENT_LEAF=$1 exec /bin/sleep 20".into(),
                "sh".into(),
                root.display().to_string(),
            ],
            env: Default::default(),
            cwd: root,
        };
        let wrapped = sandboxed_with(
            probe,
            &Plan::default(),
            tool(None).expect("bubblewrap"),
            None,
            false,
            None,
        )
        .expect("wrap probe");
        command(&bwrap_probe_lifetime(wrapped, Some(ProbeEnd::Immediate)))
            .status()
            .expect("run probe");
        return;
    }
    if !can_sandbox() {
        return;
    }
    let tree = Tree::new("probe-parent-exit");
    let (_, module) = module_path!().split_once("::").expect("test module");
    let mut parent = nexus_workbench::process::command(std::env::current_exe().expect("fixture executable"))
        .args([
            "--exact",
            &format!("{module}::a_nonrenewing_bubblewrap_probe_ends_with_its_parent"),
        ])
        .env(MARKER, &tree.root)
        .spawn()
        .expect("start probe parent");
    let alive = || {
        !nexus_process_tree::with_env("NEXUS_PROBE_PARENT_LEAF", |value| value == tree.root.to_string_lossy())
            .is_empty()
    };
    let wait_until = |expected| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while alive() != expected && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        alive() == expected
    };
    let started = wait_until(true);
    parent.kill().expect("end the probe parent");
    parent.wait().expect("reap the probe parent");
    assert!(started, "the probe started before its parent exited");
    assert!(
        wait_until(false),
        "Bubblewrap left the probe running after its parent exited"
    );
}

#[cfg(unix)]
#[test]
fn the_plan_excludes_local_service_credentials() {
    let plan = plan_with_install(Path::new("/home/test-user"), None);
    let data = crate::paths::data_dir().expect("test data directory");
    assert!(plan.files.contains(&data.join("token")));
    assert!(plan.files.contains(&data.join("outside-access.json")));
    let id = nexus_desktop_core::settings::APP_IDENTIFIER;
    for service in [
        nexus_desktop_core::service::socket_here(id, &data),
        data.join("run/service.sock"),
    ] {
        assert!(plan.files.contains(&service));
        let sessions = service.with_file_name("sessions.sock");
        assert!(!plan.files.contains(&sessions));
        assert!(
            !plan
                .closed
                .iter()
                .chain(&plan.runtime_dirs)
                .any(|dir| sessions.starts_with(dir))
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_linux_sandbox_drops_dbus_addresses_and_activation_variables() {
    let bus_env = [
        ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/fixture/bus"),
        ("DBUS_STARTER_ADDRESS", "unix:path=/fixture/starter"),
        ("DBUS_STARTER_BUS_TYPE", "session"),
    ];
    let spawn = Spawn {
        program: "/bin/true".into(),
        args: Vec::new(),
        env: bus_env
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect(),
        cwd: std::env::temp_dir(),
    };
    let wrapped = sandboxed_with(spawn, &Plan::default(), "/usr/bin/bwrap".into(), None, false, None)
        .expect("prepare Linux arguments");
    for (key, _) in bus_env {
        assert!(!wrapped.env.contains_key(key));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn bubblewrap_checks_the_file_and_both_directory_paths() {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::{PermissionsExt, symlink};

    let fixture = tempfile::tempdir().expect("fixture directory");
    let root = fixture.path().canonicalize().expect("resolve fixture directory");
    let store = root.join("store");
    let bin = store.join("package/bin");
    let launchers = root.join("launchers");
    fs::create_dir_all(&bin).expect("binary directory");
    fs::create_dir(&launchers).expect("launcher directory");
    let binary = bin.join("bwrap");
    fs::write(&binary, "").expect("fixture file");
    fs::set_permissions(&binary, Permissions::from_mode(0o755)).expect("fixture file permissions");
    fs::set_permissions(&store, Permissions::from_mode(0o1775)).expect("sticky ancestor");
    let launcher = launchers.join("bwrap");
    symlink(&binary, &launcher).expect("system launcher link");

    // Set fixture ownership for the decision without changing host ownership.
    assert_eq!(resolve_executable(&launcher, &|_, _| 0), Some(binary.clone()));
    for untrusted in [&binary, &launchers] {
        assert!(
            resolve_executable(&launcher, &|path, _| if path == untrusted { 1000 } else { 0 }).is_none(),
            "{} is user-owned",
            untrusted.display(),
        );
    }
    fs::set_permissions(&store, Permissions::from_mode(0o2775)).expect("group-writable ancestor");
    assert!(resolve_executable(&launcher, &|_, _| 0).is_none());
    fs::set_permissions(&store, Permissions::from_mode(0o1775)).expect("sticky ancestor");
    fs::set_permissions(&bin, Permissions::from_mode(0o1775)).expect("group-writable launcher directory");
    assert!(resolve_executable(&launcher, &|_, _| 0).is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn the_bus_address_list_closes_each_filesystem_socket() {
    use std::os::unix::net::UnixListener;

    let temp = tempfile::tempdir().expect("test runtime");
    let first = temp.path().join("one,1");
    let second = temp.path().join("two");
    let _first = UnixListener::bind(&first).expect("test listener");
    let _second = UnixListener::bind(&second).expect("test listener");
    let mut plan = Plan::default();
    let addresses = format!(
        "unix:path={}/one%2C1,guid=0123456789abcdef0123456789abcdef;unix:path={}",
        temp.path().display(),
        second.display(),
    );
    linux::add_session_bus_paths(&mut plan, &mut Vec::new(), addresses.as_ref(), true)
        .expect("both socket paths are covered");
    assert_eq!(plan.files, [first.clone(), second.clone()]);
}

#[cfg(target_os = "linux")]
#[test]
fn an_uncovered_bus_address_refuses_a_keyring_backed_launch() {
    use nexus_desktop_core::secrets::{Keyring, Vault};
    use std::os::unix::net::UnixListener;
    use std::sync::Arc;

    let temp = tempfile::tempdir().expect("test runtime");
    let missing = temp.path().join("missing");
    let real = temp.path().join("real");
    let _listener = UnixListener::bind(&real).expect("test socket");
    let link = temp.path().join("linked");
    std::os::unix::fs::symlink(&real, &link).expect("linked socket");
    let file = temp.path().join("vault.json");
    let keyring = Vault::Keyring(Arc::new(Keyring::new(
        Box::new(nexus_desktop_core::own_keychain::OsStore),
        "test",
        file.clone(),
    )));
    let spawn = Spawn {
        program: "/bin/true".into(),
        args: Vec::new(),
        env: Default::default(),
        cwd: temp.path().to_owned(),
    };
    for (address, problem) in [
        (
            "unix:abstract=nexus-fixture".into(),
            "without a filesystem socket path".into(),
        ),
        (
            format!("unix:path={}", missing.display()),
            format!("{} is missing", missing.display()),
        ),
        (
            format!("unix:path={}", link.display()),
            format!("cannot cover the session bus socket at {}", link.display()),
        ),
    ] {
        let launch = |vault| {
            sandboxed_with(
                spawn.clone(),
                &Plan::default(),
                "/usr/bin/bwrap".into(),
                Some(address.as_ref()),
                crate::keychain::uses_linux_keyring(vault),
                None,
            )
        };
        let error = launch(&keyring).expect_err("a keyring-backed launch needs a covered session bus");
        let error = error.to_string();
        assert!(
            error.contains("Nexus is set to use the Linux keyring") && error.contains(&problem),
            "{error}"
        );
        let error = launch(&Vault::Os).expect_err("the OS store also needs a covered session bus");
        assert!(error.to_string().contains("Nexus is set to use the Linux keyring"));
        launch(&Vault::File(file.clone())).expect("file vault launches may use an uncovered bus address");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_broken_link_at_an_optional_path_stops_the_launch() {
    let temp = tempfile::tempdir().expect("fixture");
    let link = temp.path().join("runtime");
    std::os::unix::fs::symlink(temp.path().join("missing"), &link).expect("fixture link");
    let plan = Plan {
        files: vec![link.join("bus")],
        ..Plan::default()
    };
    let error = linux::checked_mounts(&plan).expect_err("a broken parent link must stop the launch");
    assert!(error.to_string().contains("Restore this link's target"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_linked_data_folder_resolves_present_and_missing_files() {
    let temp = tempfile::tempdir().expect("fixture");
    let data = temp.path().join("data");
    std::fs::create_dir(&data).expect("data folder");
    let alias = temp.path().join("linked-data");
    std::os::unix::fs::symlink("data", &alias).expect("link to data folder");
    let token = data.join("token");
    std::fs::write(&token, "fixture").expect("token");
    let plan = Plan {
        files: vec![alias.join("token"), alias.join("outside-access.json")],
        ..Plan::default()
    };
    assert_eq!(
        linux::checked_mounts(&plan).expect("resolve data folder").files,
        [token]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn link_parents_must_be_root_owned_and_closed_to_writers() {
    assert!(linux::root_controls_link_parent(0, 0o755));
    assert!(!linux::root_controls_link_parent(1000, 0o700));
    assert!(!linux::root_controls_link_parent(0, 0o775));
    assert!(!linux::root_controls_link_parent(0, 0o1777));
}

#[cfg(target_os = "linux")]
#[test]
fn a_user_controlled_link_above_a_closed_folder_refuses_and_names_the_link() {
    let temp = tempfile::tempdir().expect("fixture");
    std::fs::create_dir(temp.path().join("elsewhere")).expect("link target");
    let link = temp.path().join("linked-config");
    std::os::unix::fs::symlink("elsewhere", &link).expect("linked config parent");
    let plan = Plan {
        closed: vec![link.join("xyz.nexus.desktop")],
        ..Plan::default()
    };
    let error = linux::prepare_owned(&plan).expect_err("refuse a mutable link above a closed folder");
    assert!(error.to_string().contains(&format!("{}.", link.display())), "{error}");
    assert!(!temp.path().join("elsewhere/xyz.nexus.desktop").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn a_non_utf8_protected_path_stops_the_launch() {
    use std::os::unix::ffi::OsStrExt;

    let temp = tempfile::tempdir().expect("fixture");
    let path = temp.path().join(std::ffi::OsStr::from_bytes(b"vault-\xff"));
    std::fs::create_dir(&path).expect("fixture directory");
    let plan = Plan {
        closed: vec![path],
        ..Plan::default()
    };
    let error = linux::checked_mounts(&plan).expect_err("a lossy mount path must stop the launch");
    assert!(error.to_string().contains("Use a path with valid UTF-8"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_prepared_config_folder_covers_files_created_during_the_session() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::process::Stdio;

    if !can_sandbox() {
        return;
    }
    let temp = tempfile::tempdir().expect("fixture home");
    let config = temp.path().join(".config/xyz.nexus.desktop");
    let vault = config.join("vault.json");
    let plan = Plan {
        closed: vec![config.clone()],
        ..Plan::default()
    };
    linux::prepare_owned(&plan).expect("prepare Linux config folder");
    assert_eq!(
        config.metadata().expect("config folder").permissions().mode() & 0o777,
        0o700
    );
    let spawn = Spawn {
        program: "/bin/sh".into(),
        args: [
            "-c",
            r#"printf 'ready\n'; read -r ready && test ! -e "$1""#,
            "fixture",
            vault.to_str().expect("UTF-8 fixture"),
            config.parent().expect("config parent").to_str().expect("UTF-8 fixture"),
        ]
        .map(String::from)
        .to_vec(),
        env: Default::default(),
        cwd: temp.path().to_owned(),
    };
    let mut child = command(&sandboxed(spawn, &plan))
        .stdout(Stdio::piped())
        .stdin(Stdio::piped())
        .spawn()
        .expect("start bubblewrap");
    let mut ready = String::new();
    BufReader::new(child.stdout.take().expect("stdout"))
        .read_line(&mut ready)
        .expect("read fixture readiness");
    assert_eq!(ready, "ready\n");
    std::fs::write(&vault, "new vault").expect("write vault while the sandbox runs");
    writeln!(child.stdin.take().expect("stdin"), "continue").expect("resume sandbox");
    assert!(child.wait().expect("wait for sandbox").success());
}

#[cfg(target_os = "linux")]
#[test]
fn a_linux_sandbox_blocks_the_runtime_bus_and_systemd_sockets() {
    use std::os::unix::net::{UnixListener, UnixStream};

    // Run this test again inside the sandbox to connect without any extra test tools.
    const RUNTIME: &str = "NEXUS_TEST_SANDBOX_RUNTIME";
    const NAME: &str = "agent_sandbox::tests::a_linux_sandbox_blocks_the_runtime_bus_and_systemd_sockets";
    const CHECKED: &str = "checked runtime sockets";
    let closed = ["bus", "systemd/private", "xyz.nexus.desktop/service.sock"];
    let open = "xyz.nexus.desktop/sessions.sock";
    if let Some(runtime) = std::env::var_os(RUNTIME) {
        let runtime = PathBuf::from(runtime);
        for socket in closed {
            assert!(
                UnixStream::connect(runtime.join(socket)).is_err(),
                "{socket} was reachable"
            );
        }
        UnixStream::connect(runtime.join(open)).expect("other runtime sockets stay reachable");
        println!("{CHECKED}");
        return;
    }

    if !can_sandbox() {
        return;
    }

    let temp = tempfile::tempdir().expect("test runtime parent");
    let runtime = temp.path().join("runtime");
    std::fs::create_dir_all(runtime.join("systemd")).expect("systemd folder");
    std::fs::create_dir(runtime.join("xyz.nexus.desktop")).expect("service runtime folder");
    let _listeners = closed
        .into_iter()
        .chain([open])
        .map(|socket| {
            let path = runtime.join(socket);
            let listener = UnixListener::bind(&path).expect("test listener");
            UnixStream::connect(&path).expect("socket is reachable before sandboxing");
            listener
        })
        .collect::<Vec<_>>();
    let vars = |name: &str| (name == "XDG_RUNTIME_DIR").then(|| runtime.display().to_string());
    let mut plan = policy::plan(Os::Linux, temp.path(), &vars, None, false, None, None);
    plan.files.push(runtime.join(closed[2]));
    linux::prepare_owned(&plan).expect("prepare Linux folders");
    let spawn = Spawn {
        program: std::env::current_exe().expect("test binary"),
        args: ["--exact", NAME, "--nocapture"].map(String::from).to_vec(),
        env: [(RUNTIME.into(), runtime.display().to_string())].into(),
        cwd: temp.path().to_path_buf(),
    };
    let wrapped = sandboxed(spawn, &plan);
    let output = command(&wrapped)
        .env_clear()
        .envs(&wrapped.env)
        .current_dir(&wrapped.cwd)
        .output()
        .expect("run the socket test inside bubblewrap");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains(CHECKED),
        "{stdout}\n{stderr}"
    );
}

#[cfg(windows)]
#[test]
fn a_sandboxed_terminal_refuses_to_start_on_windows() {
    let spawn = Spawn {
        program: "cmd.exe".into(),
        args: Vec::new(),
        env: Default::default(),
        cwd: std::env::temp_dir(),
    };
    let error = wrap(&spawn, SessionAgent::Claude, Some("terminal-fixture"), Use::Terminal)
        .expect_err("a release launcher cannot attach the sandboxed shell to ConPTY");
    assert!(
        error
            .to_string()
            .contains("Shared terminals are unavailable in sandboxed Windows sessions.")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn bubblewrap_keeps_nexus_agent_state_closed_with_its_parent() {
    if !can_sandbox() {
        return;
    }
    let temp = tempfile::tempdir().expect("home");
    let home = temp.path();
    let data = home.join("data");
    let mut agent = Spawn {
        program: "nexus".into(),
        args: vec!["__agent".into(), "--session".into(), "one".into()],
        env: Default::default(),
        cwd: home.into(),
    };
    nexus_workbench::agent_cli_config::desktop::prepare(&mut agent, home, &data, false)
        .expect("protected Desktop state");
    let config = Path::new(&agent.env["NEXUS_CONFIG"]);
    let session = config.with_file_name("agent-sessions").join("one.json");
    std::fs::write(&session, "earlier context").expect("saved conversation");
    let closed = home.join(".nexus");
    let plan = policy::plan(Os::Linux, home, &|_| None, None, false, None, None);
    linux::prepare_owned(&plan).expect("prepare Linux folders");
    let check = Spawn {
        program: "/bin/sh".into(),
        args: [
            "-c",
            r#"! (printf changed > "$1") &&
               ! (printf changed > "$2") &&
               ! mv "$3" "$3.old" &&
               ! mv "$4" "$4.old" &&
               touch "$5""#,
            "sh",
            config.to_str().expect("config path"),
            session.to_str().expect("session path"),
            config.parent().expect("state folder").to_str().expect("folder path"),
            closed.to_str().expect("parent path"),
            home.join("writable").to_str().expect("writable path"),
        ]
        .map(String::from)
        .to_vec(),
        env: Default::default(),
        cwd: home.into(),
    };
    assert!(run(&sandboxed(check, &plan)).0);
    assert!(home.join("writable").is_file());
    assert_eq!(std::fs::read_to_string(config).expect("config"), "{}\n");
    assert_eq!(std::fs::read_to_string(session).expect("session"), "earlier context");
}

#[cfg(unix)]
#[test]
fn a_sandboxed_process_cannot_connect_to_the_protected_desktop_service() {
    use nexus_workbench::desktop_service::ProtectedPaths;
    use std::os::unix::net::{UnixListener, UnixStream};

    const SOCKET: &str = "NEXUS_TEST_PROTECTED_SOCKET";
    const NAME: &str = "agent_sandbox::tests::a_sandboxed_process_cannot_connect_to_the_protected_desktop_service";
    if let Some(path) = std::env::var_os(SOCKET) {
        assert!(UnixStream::connect(path).is_err());
        return;
    }
    if !can_sandbox() {
        return;
    }
    let temp = tempfile::tempdir().expect("sandbox home");
    let home = temp.path();
    let paths = ProtectedPaths::new(home, &home.join("data")).expect("protected service paths");
    let service = paths.prepare().expect("protected service");
    let _listener = UnixListener::bind(&service.socket).expect("test listener");
    UnixStream::connect(&service.socket).expect("socket listens outside the sandbox");

    let plan = Plan {
        closed: vec![home.join(".nexus")],
        ..Plan::default()
    };
    let spawn = Spawn {
        program: std::env::current_exe().expect("test binary"),
        args: ["--exact", NAME, "--nocapture"].map(String::from).to_vec(),
        env: Default::default(),
        cwd: home.to_path_buf(),
    };
    let wrapped = sandboxed(spawn, &plan);
    let output = command(&wrapped)
        .env(SOCKET, &service.socket)
        .output()
        .expect("sandboxed socket test");
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
