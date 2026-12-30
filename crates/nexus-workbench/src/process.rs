//! Starting an agent as a child process and stopping it, with everything it started. On Unix the agent leads its own
//! process group, so a stop reaches its MCP servers and shells too (they otherwise outlive it).
//!
//! Every process the app starts is built by [`command`] or [`async_command`], which open no console window on
//! Windows. clippy.toml refuses `Command::new` elsewhere; a process that should have a console allows it and says why.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Child;

/// A command for `program` that opens no console window on Windows. The app has no console of its own, so Windows
/// gives each console program it starts (git, gh, an agent, taskkill) a new window, which flashes up on the screen.
pub fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    #[allow(clippy::disallowed_methods)]
    let mut command = std::process::Command::new(program);
    hide_console(&mut command);
    command
}

/// Test helper. Writes an executable script (mode 755) from a child shell, so this process never holds the file open
/// for writing. Written here, a test thread that forks (any spawn) between the write and the close hands the open file
/// to its child until that child execs, and running the script then fails with "Text file busy" (ETXTBSY).
#[cfg(unix)]
#[doc(hidden)]
pub fn write_fake_script(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;

    let written = command("/bin/sh")
        .args(["-c", r#"printf '%s' "$2" > "$1" && chmod 755 "$1""#, "sh"])
        .arg(path)
        .arg(body)
        .status()
        .unwrap_or_else(|e| panic!("could not run sh to write {}: {e}", path.display()));
    assert!(written.success(), "could not write {}", path.display());
    let mode = std::fs::metadata(path)
        .unwrap_or_else(|e| panic!("could not read {} back: {e}", path.display()))
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755, "{} is not mode 755", path.display());
}

/// [`command`] for tokio.
pub fn async_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    tokio::process::Command::from(command(program))
}

#[cfg(windows)]
fn hide_console(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

mod temp_dir;
pub(crate) use temp_dir::child_temp_dir;

/// A child gets no window of its own outside Windows.
#[cfg(not(windows))]
fn hide_console(_: &mut std::process::Command) {}

/// What to run: the program and its arguments, its whole environment and its folder.
#[derive(Clone, PartialEq)]
pub struct Spawn {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub cwd: PathBuf,
}

impl Spawn {
    pub(crate) fn with_working_directory(&self, directory: Option<&Path>) -> Cow<'_, Self> {
        let Some(directory) = directory else {
            return Cow::Borrowed(self);
        };
        let mut spawn = self.clone();
        if spawn.program.is_relative() && spawn.program.parent().is_some_and(|path| !path.as_os_str().is_empty()) {
            spawn.program = spawn.cwd.join(&spawn.program);
        }
        spawn.cwd = directory.into();
        Cow::Owned(spawn)
    }
}

/// The environment carries the Nexus token: debug output shows its names, never its values.
impl std::fmt::Debug for Spawn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&String> = self.env.keys().collect();
        names.sort();
        f.debug_struct("Spawn")
            .field("program", &self.program)
            .field("args", &self.args)
            .field("env", &names)
            .field("cwd", &self.cwd)
            .finish()
    }
}

/// Why Windows can't start `spec`, when its program is a batch file (`claude.cmd`, as npm installs Claude Code) and an
/// argument has a line break: cmd.exe would end the command there, so Rust refuses it (CVE-2024-24576) with only
/// "batch file arguments are invalid". This names the argument instead. None for any other program.
pub fn batch_line_break(spec: &Spawn) -> Option<String> {
    let batch = spec
        .program
        .extension()
        .and_then(OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat"));
    if !batch {
        return None;
    }
    let at = spec.args.iter().position(|arg| arg.contains(['\r', '\n']))?;
    // The option it belongs to, when it is a value: the value itself may hold a secret or a page of text.
    let arg = &spec.args[at];
    let name = if arg.starts_with('-') {
        arg.split('=').next().unwrap_or_default()
    } else {
        at.checked_sub(1)
            .and_then(|before| spec.args.get(before))
            .filter(|before| before.starts_with('-'))
            .map_or("an argument", String::as_str)
    };
    Some(format!(
        "{} is a batch file, and Windows can't pass it an argument with a line break ({name}). Install the agent's \
         native build, or update Nexus.",
        spec.program.display()
    ))
}

/// The niceness agents run at, and everything they start inherits: their builds, tests and MCP servers. The app's
/// window stays at the default, 0, so the scheduler gives it the CPU first. Under a 32-process load in one CPU group,
/// a 60 fps thread missed 40% of its frames against load at 0, and 4% against load at 10.
pub const AGENT_NICENESS: &str = "10";

/// The program and the arguments before the command's own that start `program` at [`AGENT_NICENESS`]:
/// `nice -n 10 program`. `program` alone on Windows, where there is no `nice`, and where `program` is not an
/// executable file at an absolute path: started without `nice`, it fails as before (a missing agent is still
/// `NotFound`), where `nice` would turn that into its own exit code.
pub fn below_the_app(program: &Path) -> (PathBuf, Vec<OsString>) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let executable = |path: &Path| {
            path.metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        };
        let nice = ["/usr/bin/nice", "/bin/nice"]
            .into_iter()
            .map(Path::new)
            .find(|nice| executable(nice));
        if let Some(nice) = nice
            && program.is_absolute()
            && executable(program)
        {
            return (
                nice.to_path_buf(),
                vec!["-n".into(), AGENT_NICENESS.into(), program.into()],
            );
        }
    }
    (program.to_path_buf(), Vec::new())
}

pub fn spawn(spec: &Spawn) -> std::io::Result<Child> {
    start(spec, prepare(spec)?)
}

/// The command [`spawn`] runs for `spec`, to change before [`start`]. Refuses what Windows can't start.
pub(crate) fn prepare(spec: &Spawn) -> std::io::Result<std::process::Command> {
    if cfg!(windows)
        && let Some(why) = batch_line_break(spec)
    {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, why));
    }
    let (program, before) = below_the_app(&spec.program);
    Ok(pipe_command(spec, &program, &before))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn prepare_exact(spec: &Spawn) -> std::process::Command {
    pipe_command(spec, &spec.program, &[])
}

fn pipe_command(spec: &Spawn, program: &Path, before: &[OsString]) -> std::process::Command {
    let mut command = self::command(program);
    command.args(before);
    #[cfg(windows)]
    if is_cmd(program) {
        // cmd reads its own command line, not a C runtime's quoting: `\"` would reach the script as written.
        for arg in &spec.args {
            std::os::windows::process::CommandExt::raw_arg(&mut command, arg);
        }
    } else {
        command.args(&spec.args);
    }
    #[cfg(not(windows))]
    command.args(&spec.args);
    command
        .env_clear()
        .envs(&spec.env)
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

/// `cmd` or `cmd.exe`, by name or at a path.
#[cfg(windows)]
fn is_cmd(program: &Path) -> bool {
    let named = |part: Option<&OsStr>, name: &str| {
        part.and_then(OsStr::to_str)
            .is_some_and(|part| part.eq_ignore_ascii_case(name))
    };
    named(program.file_stem(), "cmd") && (program.extension().is_none() || named(program.extension(), "exe"))
}

/// Starts `command`, which [`prepare`] built for `spec`.
pub(crate) fn start(spec: &Spawn, command: std::process::Command) -> std::io::Result<Child> {
    #[cfg(windows)]
    if spec
        .args
        .first()
        .is_some_and(|arg| arg == nexus_process_tree::restricted::LAUNCHER_ARG)
    {
        return start_in_job(spec, command);
    }
    start_command(spec, command)
}

#[cfg(windows)]
pub(crate) fn start_in_job(spec: &Spawn, mut command: std::process::Command) -> std::io::Result<Child> {
    nexus_process_tree::Job::suspend(&mut command);
    let child = start_command(spec, command)?;
    let pid = child
        .id()
        .ok_or_else(|| std::io::Error::other("The agent stopped before it started."))?;
    // kill_on_drop is active if assignment or resume fails.
    crate::run_job::hold_suspended(pid)?;
    Ok(child)
}

fn start_command(spec: &Spawn, command: std::process::Command) -> std::io::Result<Child> {
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    command.spawn().map_err(|error| {
        // Windows says "The directory name is invalid" (ERROR_DIRECTORY) for a missing folder.
        let folder_gone = matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
        );
        if folder_gone && !spec.cwd.is_dir() {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("The folder {} does not exist.", spec.cwd.display()),
            )
        } else {
            error
        }
    })
}

/// Asks the agent's process group to end (SIGTERM).
pub fn terminate(pid: Option<u32>) {
    signal(pid, false);
}

/// Ends the agent's process group at once (SIGKILL).
pub fn kill(pid: Option<u32>) {
    signal(pid, true);
}

/// The agent exited and was just reaped: ends what it left running in its process group (MCP servers, shells), which
/// would otherwise live on as orphans and could keep its output open. Call it right after the reap: a group with a
/// process left in it keeps its id from being reused, and an empty one leaves only an instant for a new process to
/// take the id and lead a group under it. On Windows it closes the agent's job ([`crate::run_job`]); an agent with no
/// job is left alone there, since a dead process's id is soon reused, and `taskkill /T` could reach someone else's
/// processes.
pub fn end_leftovers(pid: Option<u32>) {
    #[cfg(unix)]
    signal(pid, true);
    #[cfg(not(unix))]
    if let Some(pid) = pid {
        crate::run_job::release(pid);
    }
}

#[cfg(unix)]
fn signal(pid: Option<u32>, force: bool) {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    let Some(pid) = pid.and_then(|pid| i32::try_from(pid).ok()) else {
        return;
    };
    let _ = killpg(
        Pid::from_raw(pid),
        if force { Signal::SIGKILL } else { Signal::SIGTERM },
    );
}

#[cfg(not(unix))]
fn signal(pid: Option<u32>, _force: bool) {
    // Windows: the agent's job holds its whole tree ([`crate::run_job`]). An agent with no job falls
    // back to `taskkill /T /F`, which ends the tree its pid still leads.
    if let Some(pid) = pid
        && !crate::run_job::end(pid)
    {
        let _ = command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// How long a stop waits after closing stdin, then after SIGTERM, before the next step.
pub const GRACE: Duration = Duration::from_secs(5);
pub const TERM_GRACE: Duration = Duration::from_secs(2);
/// After the agent exited, how long its output is still read: what it wrote last, unless a process it left behind
/// (out of reach of [`end_leftovers`]) holds the pipe open.
pub const DRAIN: Duration = Duration::from_secs(2);

/// Directories where `claude` and `codex` are usually installed, for an app started from the dock or the launcher,
/// which does not get the login shell's `PATH`.
pub fn usual_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home {
        for dir in [
            ".local/bin",
            ".claude/local",
            ".npm-global/bin",
            ".bun/bin",
            ".volta/bin",
            "bin",
        ] {
            dirs.push(home.join(dir));
        }
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
        dirs.push(PathBuf::from(dir));
    }
    dirs
}

/// The shell that runs terminal commands and gives the agents their `PATH`. The apps use [`Shell::Login`]; tests pass
/// [`Shell::sh`], so they never read `$SHELL` or start the person's login shell, which reads their startup files (a
/// zsh profile can start tmux).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Shell {
    /// The person's login shell: `$SHELL`, else `/bin/sh`.
    #[default]
    Login,
    /// This program, never the login shell. A command runs with `-c` (no login, so no startup files), an interactive
    /// terminal starts it with no arguments, and the agents' `PATH` is not asked of any shell. On Windows, terminal
    /// commands keep `%COMSPEC%`.
    Plain(PathBuf),
}

impl Shell {
    /// `/bin/sh` as [`Shell::Plain`]: what tests pass.
    pub fn sh() -> Shell {
        Shell::Plain(PathBuf::from("/bin/sh"))
    }
}

/// `PATH` for the agents: the login shell's (asked only for [`Shell::Login`]; it can take a moment), then the usual
/// install folders.
pub fn agent_path(current: Option<&str>, home: Option<&Path>, shell: &Shell) -> String {
    let separator = if cfg!(windows) { ";" } else { ":" };
    let mut parts: Vec<String> = Vec::new();
    let mut add = |dir: String| {
        if !dir.is_empty() && !parts.contains(&dir) {
            parts.push(dir);
        }
    };
    if *shell == Shell::Login
        && let Some(shell) = nexus_local_agents::login_shell_path(&|name| std::env::var(name).ok())
    {
        shell.split(separator).for_each(|d| add(d.to_string()));
    }
    if let Some(current) = current {
        current.split(separator).for_each(|d| add(d.to_string()));
    }
    for dir in usual_dirs(home) {
        add(dir.to_string_lossy().to_string());
    }
    parts.join(separator)
}

pub use nexus_local_agents::{stdout_before, stdout_within};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A retired run that never ends by itself is still stopped once its grace is over.
    #[cfg(unix)]
    #[test]
    fn a_retired_run_that_outlives_its_grace_is_stopped() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let spawn = Spawn {
            program: PathBuf::from("/bin/sleep"),
            args: vec!["30".into()],
            env: std::env::vars().collect(),
            cwd: std::env::temp_dir(),
        };
        let entered = runtime.enter();
        let mut probe = tokio::process::Command::from(prepare(&spawn).expect("prepare"));
        let child = nexus_local_agents::probe::spawn(
            &mut probe,
            std::time::Instant::now() + Duration::from_secs(5),
            nexus_local_agents::probe::End::RenewLogin,
        )
        .expect("probe");
        let pid = child.id().and_then(|pid| i32::try_from(pid).ok()).expect("pid");
        child.retire_after(Duration::from_millis(200));
        drop(entered);
        drop(runtime);
        let alive = || nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok();
        assert!(alive(), "not stopped before its grace");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while alive() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!alive(), "still running after its grace");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_login_shell_reads_its_profile_from_a_foreground_terminal() {
        const FIXTURE: &str = "NEXUS_LOGIN_PATH_PTY_FIXTURE";
        if std::env::var_os(FIXTURE).is_some() {
            let path = nexus_local_agents::login_shell_path(&|name| (name == "SHELL").then(|| "/bin/bash".into()));
            assert_eq!(path.as_deref(), Some("/fixture/bin"));
            return;
        }

        let home = tempfile::tempdir().expect("test home");
        std::fs::write(home.path().join(".bash_profile"), "export PATH=/fixture/bin\n").expect("login profile");
        let pty = portable_pty::native_pty_system()
            .openpty(portable_pty::PtySize::default())
            .expect("test PTY");
        let (_, module) = module_path!().split_once("::").expect("test module");
        let mut command = portable_pty::CommandBuilder::new(std::env::current_exe().expect("test executable"));
        command.args([
            "--exact",
            &format!("{module}::a_login_shell_reads_its_profile_from_a_foreground_terminal"),
        ]);
        command.env(FIXTURE, "1");
        command.env("HOME", home.path());
        let mut child = pty.slave.spawn_command(command).expect("start foreground test");
        drop(pty.slave);
        assert!(
            child.wait().expect("foreground test status").success(),
            "the login shell did not read its profile"
        );
    }

    #[test]
    fn a_line_break_for_a_batch_file_names_its_option_never_its_value() {
        let spawn = |program: &str, args: &[&str]| Spawn {
            program: PathBuf::from(program),
            args: args.iter().map(|arg| arg.to_string()).collect(),
            env: HashMap::new(),
            cwd: PathBuf::from("."),
        };
        let why = batch_line_break(&spawn(
            r"C:\Users\me\AppData\Roaming\npm\claude.CMD",
            &["-p", "--append-system-prompt", "one\n\ntwo"],
        ));
        assert!(
            why.as_deref()
                .is_some_and(|why| why.contains("(--append-system-prompt)") && !why.contains("one"))
        );
        let why = batch_line_break(&spawn("codex.bat", &["--settings={\"a\":\"x\r\ny\"}"]));
        assert!(why.as_deref().is_some_and(|why| why.contains("(--settings)")));
        assert!(batch_line_break(&spawn("codex.cmd", &["-p", "one\ntwo"])).is_some_and(|why| why.contains("(-p)")));
        // A native build takes any argument, and a batch file any single-line one.
        assert_eq!(
            batch_line_break(&spawn("claude.exe", &["--append-system-prompt", "one\ntwo"])),
            None
        );
        assert_eq!(
            batch_line_break(&spawn("claude", &["--append-system-prompt", "one\ntwo"])),
            None
        );
        assert_eq!(
            batch_line_break(&spawn("claude.cmd", &["--append-system-prompt-file", "x.md"])),
            None
        );
    }

    /// The niceness `nice` prints in this test's process, plus `more`, capped at 19 as the kernel caps it.
    #[cfg(unix)]
    pub(crate) fn niceness_plus(more: i32) -> String {
        let out = command("nice").output().expect("run nice");
        let own: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().expect("a niceness");
        (own + more).min(19).to_string()
    }

    /// an agent runs below the app, and so does what it starts. A missing agent still fails to start as
    /// `NotFound`, not as `nice`'s exit code.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_agent_runs_below_the_app_and_a_missing_one_still_is_not_found() {
        let spawn = |program: &str| Spawn {
            program: PathBuf::from(program),
            args: vec!["-c".into(), "nice; sh -c nice".into()],
            env: HashMap::new(),
            cwd: PathBuf::from("/"),
        };
        let child = super::spawn(&spawn("/bin/sh")).expect("start the agent");
        let out = child.wait_with_output().await.expect("the agent's output");
        let lowered = niceness_plus(AGENT_NICENESS.parse().expect("a number"));
        assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{lowered}\n{lowered}\n"));

        let missing = super::spawn(&spawn("/no/such/agent")).expect_err("no agent there");
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
        assert!(!missing.to_string().contains("folder"), "{missing}");
        // A bare name is found on PATH by the OS, as before.
        assert_eq!(below_the_app(Path::new("sh")), (PathBuf::from("sh"), Vec::new()));
    }

    /// A session whose folder was deleted names the folder, not the agent that is still installed.
    #[tokio::test]
    async fn a_missing_folder_is_named_as_the_folder() {
        let gone = std::env::temp_dir().join(format!("nexus-no-such-folder-{}", std::process::id()));
        let (program, flag) = if cfg!(windows) {
            ("cmd", "/C")
        } else {
            ("/bin/sh", "-c")
        };
        let spawn = Spawn {
            program: PathBuf::from(program),
            args: vec![flag.into(), "exit 0".into()],
            env: HashMap::new(),
            cwd: gone.clone(),
        };
        let error = super::spawn(&spawn).expect_err("no folder there");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(
            error.to_string(),
            format!("The folder {} does not exist.", gone.display())
        );
    }

    /// A process left running with the output open (as a shell profile's daemon) does not hold the reader: what was
    /// printed before the exit comes back soon after it.
    #[cfg(unix)]
    #[test]
    fn output_held_open_by_a_process_left_behind_does_not_hold_the_caller() {
        let mut shell = command("/bin/sh");
        shell.args(["-c", r#"sleep 10 & printf '%s' "$!""#]);
        let started = std::time::Instant::now();
        let (status, stdout) = stdout_within(shell, Duration::from_millis(300)).expect("the leader exited");
        let pid = nix::unistd::Pid::from_raw(stdout.parse().expect("descendant PID"));
        let alive = command("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .expect("descendant state");
        let _ = nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGKILL);
        assert!(status.success());
        assert!(alive.status.success() && !String::from_utf8_lossy(&alive.stdout).trim_start().starts_with('Z'));
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }

    /// More than a pipe holds is read as it comes, so the command finishes; one that runs over is killed.
    #[cfg(unix)]
    #[test]
    fn reads_long_output_and_stops_a_command_that_runs_over() {
        let mut long = command("/bin/sh");
        long.args(["-c", "head -c 300000 /dev/zero | tr '\\0' x"]);
        let (_, stdout) = stdout_within(long, Duration::from_secs(10)).unwrap_or_else(|| panic!("ran over"));
        assert_eq!(stdout.len(), 300_000);
        let mut slow = command("/bin/sh");
        slow.args(["-c", "exec sleep 30"]);
        let started = std::time::Instant::now();
        assert!(stdout_within(slow, Duration::from_millis(200)).is_none());
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }
}
