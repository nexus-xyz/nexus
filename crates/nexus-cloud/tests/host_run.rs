//! Where the image puts nexus-host's sockets and locks: outside the home folder, which boat changes under a running
//! host. The script comes from the install's host stage, as the image gets it, and runs as its unit runs it on a boot.
#![cfg(target_os = "linux")]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use common::{Scratch, script};

struct Machine {
    dir: Scratch,
}

impl Machine {
    /// Runs the install's host stage into a throwaway home and system root.
    fn new(tag: &str) -> Machine {
        let dir = Scratch::new(tag);
        let bin = dir.path().join("bin");
        script(&bin.join("sudo"), "[ \"$1\" = -n ] && shift; exec \"$@\"");
        script(&bin.join("loginctl"), "echo yes");
        let host = dir.path().join("stand-in/nexus-host");
        script(&host, "[ \"$1\" = version ] && echo 'nexus-host 0.1.0-test'");
        let output = nexus_workbench::process::command("sh")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/cloud-image-install.sh"))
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
        let machine = Machine { dir };
        std::fs::create_dir_all(machine.runtime()).unwrap_or_else(|e| panic!("{e}"));
        machine
    }

    fn units(&self) -> PathBuf {
        self.dir.path().join("home/.config/systemd/user")
    }

    fn runtime(&self) -> PathBuf {
        self.dir.path().join("runtime")
    }

    /// Where the sockets and locks are.
    fn outside(&self) -> PathBuf {
        self.runtime().join("nexus-host/run")
    }

    /// Where everything looks for them.
    fn run(&self) -> PathBuf {
        self.dir.path().join("home/.nexus/host/run")
    }

    /// An earlier host's real folder.
    fn real_folder(&self) {
        std::fs::create_dir_all(self.run()).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(self.run().join("host.lock"), "1").unwrap_or_else(|e| panic!("{e}"));
    }

    /// What the unit does on a boot; whether it succeeded.
    fn boot(&self) -> bool {
        nexus_workbench::process::command(self.dir.path().join("root/usr/local/libexec/nexus-host-run"))
            .current_dir("/")
            .env("HOME", self.dir.path().join("home"))
            .env("NEXUS_HOST_DIR", self.dir.path().join("home/.nexus/host"))
            .env("XDG_RUNTIME_DIR", self.runtime())
            .status()
            .unwrap_or_else(|e| panic!("{e}"))
            .success()
    }

    fn assert_outside(&self) {
        assert_eq!(std::fs::read_link(self.run()).ok(), Some(self.outside()));
        let mode = std::fs::metadata(self.run()).map(|m| m.permissions().mode() & 0o7777);
        assert_eq!(mode.ok(), Some(0o700), "only the person can reach the sockets");
    }
}

#[test]
fn the_unit_runs_on_each_boot_before_any_other_user_unit() {
    let machine = Machine::new("host-run-unit");
    let unit = std::fs::read_to_string(machine.units().join("nexus-host-run.service")).unwrap_or_default();
    for line in [
        "DefaultDependencies=no",
        "Before=basic.target",
        "Type=oneshot",
        "WorkingDirectory=/",
        "ExecStart=/usr/local/libexec/nexus-host-run",
    ] {
        assert!(unit.lines().any(|l| l == line), "{line}: {unit}");
    }
    assert!(
        machine
            .units()
            .join("basic.target.wants/nexus-host-run.service")
            .is_file()
    );
    // `DefaultDependencies=no` here would let the host start before the folder is there.
    let host = std::fs::read_to_string(machine.units().join("nexus-host.service")).unwrap_or_default();
    assert!(
        host.contains("ExecStart=") && !host.contains("DefaultDependencies"),
        "{host}"
    );
    // Also when basic.target was reached before the units were there.
    for line in ["Wants=nexus-host-run.service", "After=nexus-host-run.service"] {
        assert!(host.lines().any(|l| l == line), "{line}: {host}");
    }
}

#[test]
fn each_boot_makes_the_folder_again_and_the_link_stays() {
    let machine = Machine::new("host-run-boots");
    assert!(machine.boot());
    machine.assert_outside();
    // A stop empties the runtime folder; the link is on the disk.
    std::fs::remove_dir_all(machine.runtime().join("nexus-host")).unwrap_or_else(|e| panic!("{e}"));
    assert!(machine.boot());
    machine.assert_outside();
}

#[test]
fn a_boot_puts_the_link_in_place_of_an_earlier_hosts_real_folder() {
    let machine = Machine::new("host-run-real");
    machine.real_folder();
    assert!(machine.boot());
    machine.assert_outside();
}

#[test]
fn a_real_folder_that_a_host_runs_in_stays() {
    let machine = Machine::new("host-run-held");
    machine.real_folder();
    let lock = std::fs::File::open(machine.run().join("host.lock")).unwrap_or_else(|e| panic!("{e}"));
    lock.lock().unwrap_or_else(|e| panic!("{e}"));
    assert!(machine.boot());
    assert!(!machine.run().is_symlink() && machine.run().join("host.lock").is_file());
}

#[test]
fn without_a_runtime_folder_no_dead_link_keeps_the_host_from_starting() {
    let machine = Machine::new("host-run-none");
    assert!(machine.boot());
    std::fs::remove_dir_all(machine.runtime()).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(machine.runtime(), "not a folder").unwrap_or_else(|e| panic!("{e}"));
    assert!(!machine.boot());
    assert!(!machine.run().is_symlink(), "the host makes a real folder here");
}
