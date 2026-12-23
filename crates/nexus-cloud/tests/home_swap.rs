//! The image's nexus-host-home watch (#2327) against a home swap made here: boat's restore moves the home folder
//! the boot host runs in and puts another folder at its path. The watch comes from the install's host stage, as the
//! image gets it, and runs against stand-in hosts: shell scripts named `nexus-host` that open their lock and stay in
//! the home folder. The test plays systemd's part: it starts the host again after the watch ends it. Needs `/proc`
//! and `pgrep`.
#![cfg(target_os = "linux")]

mod common;

use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use common::{Scratch, script};

/// The stand-in host. `version` answers as the install expects; `serve` stays in the home folder holding the lock
/// of `FAKE_DIR` (default `NEXUS_HOST_DIR`), or no lock with `NO_LOCK`, as a host that is still starting.
const HOST: &str = r#"[ "$1" = version ] && { echo 'nexus-host 0.1.0-test'; exit 0; }
d="${FAKE_DIR:-$NEXUS_HOST_DIR}"
cd "$HOME" || exit 1
[ -n "${NO_LOCK:-}" ] || exec 9>>"$d/run/host.lock"
while :; do sleep 0.1; done"#;

/// A child process killed when dropped, so a failed assertion leaves no stand-in host or watch running.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Machine {
    dir: Scratch,
    watch: PathBuf,
    host: PathBuf,
}

impl Machine {
    /// Runs the install's host stage into a throwaway home and system root, and checks the watch is enabled.
    fn new(tag: &str) -> Machine {
        let dir = Scratch::new(tag);
        let bin = dir.path().join("bin");
        script(&bin.join("sudo"), "[ \"$1\" = -n ] && shift; exec \"$@\"");
        script(&bin.join("loginctl"), "echo yes");
        let host = dir.path().join("stand-in/nexus-host");
        script(&host, HOST);
        let install = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/cloud-image-install.sh");
        let output = nexus_workbench::process::command("sh")
            .arg(&install)
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .env("HOME", dir.path().join("home"))
            .env("SYSTEM_ROOT", dir.path().join("root"))
            .env("STAGE", "host")
            .env("HOST_DIR", "slug")
            .env("HOST_FILE", &host)
            .env("CLAUDE_CODE_VERSION", "1")
            .env("CODEX_VERSION", "1")
            .env("OPENCODE_VERSION", "1")
            .env("PLAYWRIGHT_MCP", "@playwright/mcp@1")
            .env("UV_VERSION", "1")
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let units = dir.path().join("home/.config/systemd/user");
        let unit = std::fs::read_to_string(units.join("nexus-host-home.service")).unwrap_or_default();
        assert!(
            unit.contains("ExecStart=/usr/local/libexec/nexus-host-home-watch")
                && unit.contains("WorkingDirectory=/")
                && unit.contains("WantedBy=default.target"),
            "{unit}"
        );
        assert!(units.join("default.target.wants/nexus-host-home.service").is_symlink());
        let watch = dir.path().join("root/usr/local/libexec/nexus-host-home-watch");
        assert!(watch.is_file());
        let machine = Machine { dir, watch, host };
        std::fs::create_dir_all(machine.host_dir().join("run")).unwrap_or_else(|e| panic!("{e}"));
        machine
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn host_dir(&self) -> PathBuf {
        self.home().join(".nexus/host")
    }

    /// A stand-in `nexus-host serve` of this home, with extra environment.
    fn serve(&self, more: &[(&str, &Path)]) -> Running {
        nexus_workbench::process::command(&self.host)
            .arg("serve")
            .env("HOME", self.home())
            .env("NEXUS_HOST_DIR", self.host_dir())
            .envs(more.iter().copied())
            .stdin(Stdio::null())
            .spawn()
            .map(Running)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn watch(&self) -> Running {
        let log = std::fs::File::create(self.dir.path().join("watch.log")).unwrap_or_else(|e| panic!("{e}"));
        let err = log.try_clone().unwrap_or_else(|e| panic!("{e}"));
        nexus_workbench::process::command(&self.watch)
            .current_dir("/")
            .env("HOME", self.home())
            .env("NEXUS_HOST_DIR", self.host_dir())
            .env("NEXUS_HOME_WATCH_EVERY_S", "0.1")
            .stdin(Stdio::null())
            .stdout(log)
            .stderr(err)
            .spawn()
            .map(Running)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("watch.log")).unwrap_or_default()
    }

    /// boat's swap: the home folder moves away with the processes in it, and a new folder takes its path.
    fn swap(&self) -> PathBuf {
        let retired = self.dir.path().join("retired-home");
        std::fs::rename(self.home(), &retired).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(self.host_dir().join("run")).unwrap_or_else(|e| panic!("{e}"));
        retired
    }
}

/// How the child ended within `limit`, or None while it still runs.
fn ended(child: &mut Running, limit: Duration) -> Option<std::process::ExitStatus> {
    let child = &mut child.0;
    let start = Instant::now();
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Some(status);
        }
        if start.elapsed() >= limit {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_host_on_a_replaced_home_is_ended_and_its_start_in_the_live_home_is_kept() {
    let machine = Machine::new("home-swap");
    let mut boot = machine.serve(&[]);
    let mut starting = machine.serve(&[("NO_LOCK", Path::new("1"))]);
    // A host of another folder, such as the person's own host on this computer, holds a lock the swap does not move.
    let other_dir = machine.dir.path().join("other");
    std::fs::create_dir_all(other_dir.join("run")).unwrap_or_else(|e| panic!("{e}"));
    let mut other = machine.serve(&[("NEXUS_HOST_DIR", &other_dir)]);
    let mut watch = machine.watch();
    std::thread::sleep(Duration::from_millis(500));
    machine.swap();

    let status = ended(&mut boot, Duration::from_secs(5));
    assert_eq!(status.and_then(|s| s.signal()), Some(9), "{}", machine.log());
    let log = machine.log();
    assert!(log.contains("the home folder was replaced"), "{log}");
    assert!(log.contains(&format!("ended nexus-host {}:", boot.0.id())), "{log}");
    // A host with no lock open yet is not a target.
    assert!(ended(&mut starting, Duration::ZERO).is_none(), "{log}");
    assert!(ended(&mut other, Duration::ZERO).is_none(), "{log}");

    // systemd's restart: the host starts again in the live home, and the watch keeps it.
    let mut again = machine.serve(&[]);
    assert!(ended(&mut again, Duration::from_secs(1)).is_none(), "{}", machine.log());
    let cwd = std::fs::read_link(format!("/proc/{}/cwd", again.0.id())).unwrap_or_default();
    assert_eq!(cwd, machine.home());
    assert!(ended(&mut watch, Duration::ZERO).is_none(), "{}", machine.log());
}

#[test]
fn a_home_that_is_never_replaced_ends_no_host() {
    let machine = Machine::new("home-kept");
    let mut host = machine.serve(&[]);
    let _watch = machine.watch();
    assert!(
        ended(&mut host, Duration::from_millis(1500)).is_none(),
        "{}",
        machine.log()
    );
    let log = machine.log();
    assert!(log.contains("watching") && !log.contains("ended"), "{log}");
}

#[test]
fn hosts_that_keep_starting_on_the_replaced_home_stop_the_watch_after_three() {
    let machine = Machine::new("home-loop");
    let mut watch = machine.watch();
    std::thread::sleep(Duration::from_millis(300));
    let retired = machine.swap().join(".nexus/host");
    for n in 1..=3 {
        let mut stale = machine.serve(&[("FAKE_DIR", &retired)]);
        let status = ended(&mut stale, Duration::from_secs(5));
        assert_eq!(status.and_then(|s| s.signal()), Some(9), "kill {n}: {}", machine.log());
    }
    let mut fourth = machine.serve(&[("FAKE_DIR", &retired)]);
    let status = ended(&mut watch, Duration::from_secs(5));
    assert_eq!(status.and_then(|s| s.code()), Some(1), "{}", machine.log());
    assert!(machine.log().contains("error: ended 3 hosts"), "{}", machine.log());
    assert!(
        ended(&mut fourth, Duration::ZERO).is_none(),
        "the fourth is left running"
    );
}
