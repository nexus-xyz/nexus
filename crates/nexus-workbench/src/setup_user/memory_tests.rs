//! What a setup script beside an agent can write in memory (`MOUNT`).

use std::cell::Cell;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::Duration;

use super::{HOME, end_all, sudo};

/// Made up: folders in memory that a machine may have and this one does not. The second is a file system of its own,
/// with a folder for everybody deeper in it.
const FOLDERS: [&str; 2] = ["/run/nexus-test/made-up", "/run/nexus-test/its own/deep/er"];

/// Made while the script runs.
const LATER: &str = "/run/nexus-test/later";

const MAKE: &str = r#"set -eu
mkdir -p "/run/nexus-test/its own"
mount -t tmpfs -o mode=755 tmpfs "/run/nexus-test/its own"
mkdir -p "/run/nexus-test/its own/deep"
for at in "$@"; do mkdir -m 1777 "$at"; done
echo theirs > "$1/theirs"
touch /run/nexus-test/file
chmod 666 /run/nexus-test/file
"#;

/// The script: in which of the folders it can write, and what it finds in the first.
const LOOK: &str = r#"#!/bin/sh
cd web
can() { if (echo x > "$1") 2>/dev/null; then echo "yes $1"; else echo "no $1"; fi; }
{
  ls -A /run/nexus-test/made-up
  for at in /dev/shm /run/lock "/run/nexus-test/made-up" "/run/nexus-test/its own/deep/er"; do can "$at/nexus-left"; done
  can /run/nexus-test/file
  touch "$HOME/memory-looked"
  tries=0
  while [ ! -d /run/nexus-test/later ] && [ "$tries" -lt 100 ]; do sleep 0.1; tries=$((tries + 1)); done
  can /run/nexus-test/later/nexus-left
} > "$FILE"
exit 0
"#;

fn root(args: &[&str]) {
    sudo(&args.iter().map(AsRef::as_ref).collect::<Vec<_>>()).unwrap_or_else(|e| panic!("{e}"));
}

struct Made;

impl Drop for Made {
    fn drop(&mut self) {
        let _ = sudo(&["umount", "/run/nexus-test/its own"].map(AsRef::as_ref));
        let _ = sudo(&["rm", "-rf", "/run/nexus-test"].map(AsRef::as_ref));
    }
}

/// Whether the agent worked beside a run of `script`, and what that left in `file`.
fn ran(repo: &Path, home: &Path, path: &str, script: &str, file: &str) -> (bool, String) {
    let setup = repo.join(crate::clone::SAVED_SETUP);
    std::fs::write(&setup, script.replace("$FILE", file)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&setup, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
    let worked = Cell::new(false);
    let agent = || worked.set(true);
    let (ran, _) = crate::clone::run_project_setup_early(repo, home, path, Duration::from_secs(30), &agent, end_all);
    ran.unwrap_or_else(|e| panic!("{e}"));
    (
        worked.get(),
        std::fs::read_to_string(repo.join(file)).unwrap_or_default(),
    )
}

/// Part of the one test that runs as the setup's user (`setup_user.rs`): two at once would end each other's processes.
pub(in crate::setup_user) fn the_script_leaves_nothing_in_memory(repo: &Path, home: &Path, path: &str) {
    let _made = Made;
    root(&["sh", "-c", MAKE, "sh", FOLDERS[0], FOLDERS[1]]);
    let looked = Path::new(HOME).join("memory-looked");
    let (worked, said) = std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..250 {
                if looked.exists() {
                    return root(&["mkdir", "-m", "1777", LATER]);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        ran(repo, home, path, LOOK, "folders.txt")
    });
    assert!(worked, "the agent waited");
    assert!(Path::new(LATER).exists(), "the script did not look");
    let [made_up, own] = FOLDERS;
    assert_eq!(
        said,
        format!(
            "yes /dev/shm/nexus-left\nyes /run/lock/nexus-left\nyes {made_up}/nexus-left\nyes {own}/nexus-left\n\
             no /run/nexus-test/file\nno {LATER}/nexus-left\n"
        )
    );
    for at in ["/dev/shm", "/run/lock", made_up, own, LATER] {
        assert!(!Path::new(at).join("nexus-left").exists(), "{at}");
    }
    assert!(Path::new(made_up).join("theirs").exists());
    root(&["rm", &looked.to_string_lossy()]);

    // A machine where the user's own home is in memory: what the script leaves there stays, so the agent waits, and the
    // script runs as it always did.
    root(&["mount", "-t", "tmpfs", "-o", "mode=755", "tmpfs", HOME]);
    let waits = std::panic::catch_unwind(|| ran(repo, home, path, "#!/bin/sh\necho ran > web/$FILE\n", "waits.txt"));
    root(&["umount", HOME]);
    assert_eq!(waits.ok(), Some((false, "ran\n".into())));
}
