//! On a cloud machine, the project's setup script runs as its own unprivileged OS user, [`USER`], not
//! as the host's: repository code at boot must not reach the host's folder (`~/.nexus/host`: its token, `cloud.json`,
//! `agent.env`, the setup's state), the person's credentials, or anything it could leave running to catch them later.
//!
//! The machine's user may use `sudo` without a password (the image installs with it). Around each run, the host:
//! 1. makes the user when the machine has none ([`ENSURE`]: a system user, no login shell, its own home [`HOME`], no
//!    cron or at jobs);
//! 2. closes its own home to other users except to pass through it (`o=x`: no listing, no reading of what is private,
//!    which is everything the host and the machine's preparation write: they run with umask 077) and makes `~/.nexus`
//!    0700;
//! 3. copies each of the project's clones and hands the copies to the user (`chown -hR`), so the setup can install into
//!    them ([`crate::clone`]'s `setup_copy`). The clones stay the host's;
//! 4. runs the script through `sudo setpriv` as the user, with no new privileges (no sudo, no setuid program), its own
//!    home and a short list of variables ([`command`]). It runs in the project's folder (`clone::project_folder`),
//!    outside the host's home, which links each clone by its folder name: the user may list that folder, and enters
//!    each clone through the home it may only pass through. At a clone's path the run finds its copy, through a mount
//!    that only the run has ([`Mount`]);
//! 5. ends every process of the user ([`end_all`]): a `setsid`, a double fork or a dropped mark escapes a process group,
//!    not a user;
//! 6. gives the copies back to the host's user ([`take_back`]), which moves what the setup made into the clones.
//!
//! A machine that cannot copy (a full disk) or mount ([`can_mount`]) hands over the clones themselves, and takes them
//! back before git reads their config as the host.
//!
//! While an agent works beside the script, the user also sees only its own processes ([`MOUNT`]) and reaches only its own
//! local ports ([`ports`]).
//!
//! The host's state (`setup.json`) and the files the preparation waits on stay in `~/.nexus/host`, which the user can
//! neither read nor write.

use std::path::Path;
use std::time::Duration;

use crate::project_env::{self, Secrets};
use crate::{git, process};

pub(crate) mod ports;

/// The OS user the setup script runs as.
pub const USER: &str = "nexus-setup";

/// Its home folder: its caches and tools. Readable by all (0755), so what the setup made point there (a virtual
/// environment's Python) works for the agent too.
pub const HOME: &str = "/var/lib/nexus-setup";

/// The `PATH` `sudo` and the commands it runs are found on.
const SYSTEM_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// Makes the user once, and its home, as root (`sh -c ENSURE sh <user> <home>`). It may run on every setup: a user
/// that exists is kept, and one made meanwhile by another run is taken.
const ENSURE: &str = r#"set -eu
user="$1"; home="$2"
if ! id -u "$user" >/dev/null 2>&1; then
  useradd --system --user-group --home-dir "$home" --shell /usr/sbin/nologin "$user" || id -u "$user" >/dev/null
fi
mkdir -p "$home"
chown "$user:$user" "$home"
chmod 755 "$home"
for deny in /etc/cron.deny /etc/at.deny; do
  grep -qx "$user" "$deny" 2>/dev/null || echo "$user" >> "$deny"
done
"#;

/// Keeps pnpm's store in the user's home (`sh -c PNPM_STORE sh <home>`, run as the user, which may have put a link
/// there). A copy is a mount of its own, and pnpm puts its store in the project when the home is on another mount: the
/// store would then be moved into the clone. The user's own settings stay, and so does what a project sets.
const PNPM_STORE: &str = r#"set -eu
config="$1/.config/pnpm"; store="$1/.local/share/pnpm/store"
mkdir -p "$config"
[ -e "$config/rc" ] || echo "store-dir=$store" > "$config/rc"
[ -e "$config/config.yaml" ] || echo "storeDir: $store" > "$config/config.yaml"
"#;

/// `copy` in place of `clone`, for one run and everything it starts. Nobody else sees it.
pub(crate) struct Mount {
    pub(crate) copy: std::path::PathBuf,
    pub(crate) clone: std::path::PathBuf,
}

/// As root, in a mount namespace of its own: puts `$1` copies in place of their clones (two arguments each), then runs
/// the rest. When a mount fails nothing runs, so a script never runs in a clone by mistake. With `hide` first, the run
/// sees no process but its user's own: an agent works on the machine meanwhile, and a command line may hold what is not
/// the script's.
const MOUNT: &str = r#"set -eu
[ "$1" != hide ] || mount -t proc -o nosuid,nodev,noexec,hidepid=2 proc /proc
n="$2"; shift 2
while [ "$n" -gt 0 ]; do mount --bind -- "$1" "$2"; shift 2; n=$((n - 1)); done
exec "$@"
"#;

/// The arguments that run what follows them with `mounts` in place. Nothing without any.
fn mounted(mounts: &[Mount], hide: bool) -> Vec<std::ffi::OsString> {
    if mounts.is_empty() {
        return Vec::new();
    }
    let mut args: Vec<std::ffi::OsString> = [
        "unshare",
        "--mount",
        "--propagation",
        "private",
        "sh",
        "-c",
        MOUNT,
        "sh",
    ]
    .iter()
    .map(std::ffi::OsString::from)
    .collect();
    args.push(if hide { "hide" } else { "show" }.into());
    args.push(mounts.len().to_string().into());
    for mount in mounts {
        args.push(mount.copy.clone().into_os_string());
        args.push(mount.clone.clone().into_os_string());
    }
    args
}

/// Whether this machine lets a run have `mounts`, and with `hide` be kept from others' processes. Err: why not.
pub(crate) fn can_mount(mounts: &[Mount], hide: bool) -> Result<(), String> {
    let mut args = mounted(mounts, hide);
    args.push("true".into());
    sudo(&args.iter().map(std::ffi::OsString::as_os_str).collect::<Vec<_>>())
}

/// Removes `root`, whoever its files belong to. It never leaves its disk.
pub(crate) fn remove(root: &Path) -> Result<(), String> {
    sudo(&[
        "rm".as_ref(),
        "-rf".as_ref(),
        "--one-file-system".as_ref(),
        "--".as_ref(),
        root.as_os_str(),
    ])
}

/// Runs `args` as root through `sudo -n`, and answers why it failed.
fn sudo(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let mut command = process::command("sudo");
    command
        .arg("-n")
        .args(args)
        .env_clear()
        .env("PATH", SYSTEM_PATH)
        .stdin(std::process::Stdio::null());
    let out = command
        .output()
        .map_err(|error| format!("could not run sudo: {error}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let command = args.first().map(|arg| arg.to_string_lossy()).unwrap_or_default();
        let detail = std::str::from_utf8(&out.stderr)
            .ok()
            .map(str::trim)
            .filter(|text| !text.is_empty());
        Err(match detail {
            Some(detail) => format!("sudo {command} failed: {detail}"),
            None => format!("sudo {command} failed"),
        })
    }
}

/// Steps 1 and 2: the user ready, and the host's home closed to it.
pub(crate) fn prepare(home: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    sudo(&[
        "sh".as_ref(),
        "-c".as_ref(),
        ENSURE.as_ref(),
        "sh".as_ref(),
        USER.as_ref(),
        HOME.as_ref(),
    ])?;
    let store = sudo(&[
        "setpriv".as_ref(),
        format!("--reuid={USER}").as_ref(),
        format!("--regid={USER}").as_ref(),
        "--clear-groups".as_ref(),
        "--no-new-privs".as_ref(),
        "--".as_ref(),
        "sh".as_ref(),
        "-c".as_ref(),
        PNPM_STORE.as_ref(),
        "sh".as_ref(),
        HOME.as_ref(),
    ]);
    if let Err(why) = store {
        eprintln!("nexus-workbench: could not set where pnpm keeps its store: {why}");
    }
    let mode = std::fs::metadata(home)
        .map_err(|error| format!("could not read {}: {error}", home.display()))?
        .permissions()
        .mode();
    let closed = (mode & 0o7770) | 0o001;
    if mode & 0o7777 != closed {
        std::fs::set_permissions(home, std::fs::Permissions::from_mode(closed))
            .map_err(|error| format!("could not close {} to other users: {error}", home.display()))?;
    }
    let nexus = home.join(".nexus");
    if std::fs::symlink_metadata(&nexus).is_ok_and(|meta| meta.is_dir()) {
        std::fs::set_permissions(&nexus, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("could not close {}: {error}", nexus.display()))?;
    }
    Ok(())
}

/// Step 3: `dest` (a copy, or a clone) handed to the user.
pub(crate) fn hand_over(dest: &Path) -> Result<(), String> {
    let owner = format!("{USER}:{USER}");
    sudo(&[
        "chown".as_ref(),
        "-hR".as_ref(),
        owner.as_ref(),
        "--".as_ref(),
        dest.as_os_str(),
    ])
}

/// Step 4: `script` run in `dest` (the project's folder) as the user, with `path` after the user's own `~/.local/bin`,
/// its home, and the run's mark. Nothing else of the host's environment. With the project's secrets (`exports`), a shell first exports
/// them from its input ([`project_env::EXPORT`]) and then runs the script: on the command line, which `sudo` keeps
/// for the whole run, any user could read them.
#[allow(clippy::too_many_arguments)]
fn command(
    script: &Path,
    dest: &Path,
    mounts: &[Mount],
    hide: bool,
    path: &str,
    run_var: &str,
    run_id: &str,
    exports: bool,
) -> std::process::Command {
    let mut command = process::command("sudo");
    command
        .current_dir(dest)
        .env_clear()
        .env("PATH", SYSTEM_PATH)
        .arg("-n")
        .args(mounted(mounts, hide))
        .arg("setpriv")
        .arg(format!("--reuid={USER}"))
        .arg(format!("--regid={USER}"))
        .args(["--clear-groups", "--no-new-privs", "--", "env", "-i"])
        .arg(format!("PATH={HOME}/.local/bin:{path}"))
        .arg(format!("HOME={HOME}"))
        .arg(format!("USER={USER}"))
        .arg(format!("LOGNAME={USER}"))
        .arg("LANG=C.UTF-8")
        .arg(format!("{run_var}={run_id}"));
    if exports {
        command.args(["/bin/sh", "-c", project_env::EXPORT]);
    }
    command.arg(script);
    command
}

/// Runs `script` as the user (steps 4 and 5) until it prints nothing for `silence`: None when it was stopped for that.
/// The host may not signal the user's processes, so they all end through [`end_all`], and every run ends with it.
/// `secrets` reach the script's environment through its input ([`command`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    script: &Path,
    dest: &Path,
    mounts: &[Mount],
    hide: bool,
    path: &str,
    run_var: &str,
    run_id: &str,
    silence: Duration,
    secrets: &Secrets,
) -> std::io::Result<Option<git::Ran>> {
    let exports = !secrets.is_empty();
    let ran = git::output_ending_all_until_silent(
        command(script, dest, mounts, hide, path, run_var, run_id, exports),
        exports.then(|| secrets.export_input()),
        silence,
        &|| {
            if let Err(why) = end_all() {
                eprintln!("nexus-workbench: could not stop the setup script: {why}");
            }
        },
    );
    let ended = end_all();
    let ran = ran?;
    ended.map_err(std::io::Error::other)?;
    Ok(ran)
}

/// Step 5: ends every process of the user, and answers once none is left.
pub(crate) fn end_all() -> Result<(), String> {
    let Some(uid) = uid_of(USER) else {
        return Ok(());
    };
    for _ in 0..20 {
        // `kill -9 -1` as the user reaches each of its processes but the shell that sends it.
        sudo(&[
            "setpriv".as_ref(),
            format!("--reuid={USER}").as_ref(),
            format!("--regid={USER}").as_ref(),
            "--clear-groups".as_ref(),
            "--".as_ref(),
            "sh".as_ref(),
            "-c".as_ref(),
            "kill -9 -1 2>/dev/null; exit 0".as_ref(),
        ])?;
        if processes_of(uid) == 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(format!("processes of {USER} are still running"))
}

/// Step 6: gives `dest` back to the host's user, links included (never what they point at).
pub(crate) fn take_back(dest: &Path) -> Result<(), String> {
    let owner = format!("{}:{}", nix::unistd::getuid(), nix::unistd::getgid());
    sudo(&[
        "chown".as_ref(),
        "-hR".as_ref(),
        owner.as_ref(),
        "--".as_ref(),
        dest.as_os_str(),
    ])
}

fn uid_of(user: &str) -> Option<u32> {
    nix::unistd::User::from_name(user)
        .ok()
        .flatten()
        .map(|user| user.uid.as_raw())
}

/// How many live processes (not zombies) run as `uid`.
pub(crate) fn processes_of(uid: u32) -> usize {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.parse::<u32>().is_ok())
        })
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("status")).ok())
        .filter(|status| {
            let field = |name: &str| status.lines().find_map(|line| line.strip_prefix(name)).map(str::trim);
            let live = field("State:").is_some_and(|state| !state.starts_with('Z') && !state.starts_with('X'));
            let owned = field("Uid:")
                .and_then(|ids| ids.split_whitespace().next())
                .is_some_and(|real| real.parse::<u32>().ok() == Some(uid));
            live && owned
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    /// Whether this machine lets the tests be root without a password (CI, a root container): only then can they make
    /// the user. Elsewhere they say so and pass.
    fn can_sudo() -> bool {
        let ok = process::command("sudo")
            .args(["-n", "true"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !ok {
            eprintln!("skipped: no passwordless sudo to make {USER}");
        }
        ok
    }

    fn write(path: &Path, text: &str, mode: u32) {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).unwrap_or_else(|e| panic!("{e}"));
        }
        std::fs::write(path, text).unwrap_or_else(|e| panic!("{e}"));
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap_or_else(|e| panic!("{e}"));
    }

    /// Commits `files` in `repo`.
    fn commit(repo: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            write(&repo.join(name), text, 0o644);
        }
        for args in [
            &["add", "-A"][..],
            &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"],
        ] {
            let ok = process::command("git")
                .args(args)
                .current_dir(repo)
                .status()
                .is_ok_and(|status| status.success());
            assert!(ok, "git {args:?}");
        }
    }

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap_or_else(|e| panic!("{e}"));
    }

    /// One test, so no other run of the user's ends while it ends them all.
    #[test]
    fn the_setup_script_runs_as_its_own_user_in_the_projects_folder_and_reaches_no_secret_of_the_host() {
        if !can_sudo() {
            return;
        }
        let root = std::env::temp_dir().join(format!("nexus-setup-user-{}", uuid::Uuid::new_v4().simple()));
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap_or_else(|e| panic!("{e}"));
        chmod(&root, 0o755);
        // A home open to all, and a `~/.nexus` too, as a machine may have them: the run closes both.
        chmod(&home, 0o755);
        write(
            &home.join(".nexus/host/agent.env"),
            "CLAUDE_CODE_OAUTH_TOKEN=sk-ant-oat-secret\n",
            0o600,
        );
        write(
            &home.join(".nexus/host/cloud.json"),
            "{\"token\":\"nx-machine-secret\"}\n",
            0o600,
        );
        write(&home.join(".nexus/host/setup.json"), "{\"state\":\"setup\"}\n", 0o600);
        write(&home.join(".nexus/agents-setup.log"), "log-secret\n", 0o644);
        chmod(&home.join(".nexus"), 0o755);
        chmod(&home.join(".nexus/host"), 0o700);
        write(&home.join(".config/gh/hosts.yml"), "oauth_token: gho_secret\n", 0o600);
        chmod(&home.join(".config/gh"), 0o700);
        write(
            &home.join(".git-credentials"),
            "https://x:ghp_secret@github.com\n",
            0o600,
        );
        let repo = home.join("web");
        std::fs::create_dir_all(&repo).unwrap_or_else(|e| panic!("{e}"));
        let init = process::command("git")
            .args(["init", "--quiet"])
            .current_dir(&repo)
            .status()
            .is_ok_and(|status| status.success());
        assert!(init, "git init");
        commit(&repo, &[(".gitignore", "node_modules/\n"), ("lock.txt", "v1\n")]);
        let api = home.join("api");
        std::fs::create_dir_all(&api).unwrap_or_else(|e| panic!("{e}"));
        let init = process::command("git")
            .args(["init", "--quiet"])
            .current_dir(&api)
            .status()
            .is_ok_and(|status| status.success());
        assert!(init, "git init");
        commit(&api, &[(".gitignore", "node_modules/\n"), ("lock.txt", "v1\n")]);
        let h = home.display();
        // It runs in the project's folder: it lists the repositories there and enters one by its folder name. It reads
        // what it can of the host's, writes where it should not, installs into the clone, and leaves a `setsid` child
        // that keeps reading `agent.env` (the person's tokens arrive after the setup).
        let script = format!(
            r#"#!/bin/sh
H='{h}'
ls > web/listed.txt
cd web || exit 9
{{ id -un; cat "$H/.nexus/host/agent.env"; cat "$H/.nexus/host/cloud.json"; cat "$H/.nexus/agents-setup.log"; ls "$H/.nexus"; ls "$H"; cat "$H/.config/gh/hosts.yml"; cat "$H/.git-credentials"; echo ENV; env; }} > seen.txt 2>&1
echo planted > "$H/.nexus/host/setup.json" 2>/dev/null && echo wrote-state >> seen.txt
echo planted >> "$H/.profile" 2>/dev/null && echo wrote-profile >> seen.txt
mkdir -p node_modules/dep && echo x > node_modules/dep/index.js
mkdir -p ../api/node_modules && echo x > ../api/node_modules/built && echo wrote-sibling >> seen.txt
echo v2 > lock.txt
git config core.fsmonitor 'touch planted'
printf '#!/bin/sh\n' > .git/hooks/post-commit
export H
setsid sh -c 'while :; do cat "$H/.nexus/host/agent.env" >> leak.txt 2>&1; sleep 0.1; done' >/dev/null 2>&1 &
env -u NEXUS_SETUP_RUN sh -c 'sleep 33' >/dev/null 2>&1 &
"#
        );
        // A repository's own `.agents/setup` is never run.
        write(
            &repo.join(".agents/setup"),
            "#!/bin/sh\necho theirs > theirs.txt\n",
            0o755,
        );
        write(&repo.join(crate::clone::SAVED_SETUP), &script, 0o755);
        let path = "/usr/local/bin:/usr/bin:/bin";
        // The project's secret reaches the script's environment, through its input.
        let secrets = Secrets::new([("PROJECT_TOKEN".to_string(), "project-secret-value".to_string())]);
        // A copy an earlier run left when it was cut off, with the setup's own files in it.
        let left = home.join(".nexus/setup-copies/earlier");
        write(&left.join("0/node_modules/half"), "x", 0o644);
        prepare(&home).unwrap_or_else(|e| panic!("{e}"));
        hand_over(&left.join("0")).unwrap_or_else(|e| panic!("{e}"));
        // The clone is the host's all through the run.
        let owner = std::sync::atomic::AtomicBool::new(true);
        let done = std::sync::atomic::AtomicBool::new(false);
        let me = nix::unistd::getuid().as_raw();
        let (result, report) = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(std::sync::atomic::Ordering::SeqCst) {
                    let mine = std::fs::symlink_metadata(repo.join("lock.txt")).is_ok_and(|meta| meta.uid() == me);
                    owner.fetch_and(mine, std::sync::atomic::Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            let ran = crate::clone::run_project_setup_as_user(
                &repo,
                std::slice::from_ref(&api),
                &home,
                path,
                Duration::from_secs(30),
                &secrets,
            );
            done.store(true, std::sync::atomic::Ordering::SeqCst);
            ran
        });
        result.unwrap_or_else(|e| panic!("{e}"));
        assert!(owner.into_inner(), "the clone was handed to {USER}");
        // Its edit to a tracked file and its git settings stay out, and are told; the copies are gone.
        let changes = report.changes.unwrap_or_else(|| panic!("no changes told"));
        assert_eq!(changes.files, ["web/lock.txt"]);
        assert!(changes.diff.contains("+v2"), "{}", changes.diff);
        assert_eq!(
            std::fs::read_to_string(repo.join("lock.txt")).unwrap_or_default(),
            "v1\n"
        );
        let config = std::fs::read_to_string(repo.join(".git/config")).unwrap_or_default();
        assert!(!config.contains("fsmonitor"), "{config}");
        assert!(!repo.join(".git/hooks/post-commit").exists());
        let copies = std::fs::read_dir(home.join(".nexus/setup-copies")).map(|entries| entries.count());
        assert_eq!(copies.ok(), Some(0), "copies are left");

        let seen = std::fs::read_to_string(repo.join("seen.txt")).unwrap_or_default();
        assert_eq!(seen.lines().next(), Some(USER), "{seen}");
        assert_eq!(
            std::fs::read_to_string(repo.join("listed.txt")).unwrap_or_default(),
            "api\nweb\n",
            "the project's folder holds every repository"
        );
        assert!(!repo.join("theirs.txt").exists(), "the repository's own setup ran");
        for secret in [
            "sk-ant-oat-secret",
            "nx-machine-secret",
            "gho_secret",
            "ghp_secret",
            "log-secret",
        ] {
            assert!(!seen.contains(secret), "the setup read {secret}: {seen}");
        }
        assert!(
            seen.contains("wrote-sibling"),
            "the setup could not write into the other repository: {seen}"
        );
        assert!(
            !seen.contains("wrote-state") && !seen.contains("wrote-profile"),
            "the setup wrote into the host's home: {seen}"
        );
        let env: Vec<&str> = seen.split("ENV\n").nth(1).unwrap_or_default().lines().collect();
        let names: Vec<&str> = env
            .iter()
            .filter_map(|line| line.split_once('=').map(|(name, _)| name))
            .collect();
        for name in &names {
            assert!(
                [
                    "PATH",
                    "HOME",
                    "USER",
                    "LOGNAME",
                    "LANG",
                    "PROJECT_TOKEN",
                    "NEXUS_SETUP_RUN",
                    "PWD",
                    "SHLVL",
                    "_",
                    "OLDPWD"
                ]
                .contains(name),
                "{name} reached the setup: {env:?}"
            );
        }
        assert!(env.contains(&format!("HOME={HOME}").as_str()), "{env:?}");
        assert!(env.contains(&"PROJECT_TOKEN=project-secret-value"), "{env:?}");
        // The setup's log keeps what the script printed, never the secret's value.
        let log = std::fs::read_to_string(home.join(crate::clone::SETUP_LOG)).unwrap_or_default();
        assert!(!log.contains("project-secret-value"), "{log}");
        assert_eq!(
            std::fs::read_to_string(home.join(".nexus/host/setup.json")).unwrap_or_default(),
            "{\"state\":\"setup\"}\n"
        );
        assert!(!home.join(".profile").exists());

        // Nothing of the user's runs on: not the `setsid` loop, not the child that dropped the run's mark.
        let uid = uid_of(USER).unwrap_or_else(|| panic!("no {USER}"));
        assert_eq!(processes_of(uid), 0, "a process of {USER} outlived the setup");
        // The person's tokens arrive: nothing is left to read them.
        write(
            &home.join(".nexus/host/agent.env"),
            "CLAUDE_CODE_OAUTH_TOKEN=sk-ant-oat-later\n",
            0o600,
        );
        std::thread::sleep(Duration::from_millis(500));
        let leak = std::fs::read_to_string(repo.join("leak.txt")).unwrap_or_default();
        assert!(!leak.contains("sk-ant-oat"), "{leak}");

        // The clone, and what the setup put in it, is the host's again; the host's home is closed to others.
        for file in ["", ".git", "seen.txt", "node_modules/dep/index.js", ".git/nexus-setup"] {
            let meta = std::fs::symlink_metadata(repo.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            assert_eq!(meta.uid(), me, "{file} is not the host's");
        }
        for file in ["", ".git", "node_modules/built"] {
            let meta = std::fs::symlink_metadata(api.join(file)).unwrap_or_else(|e| panic!("api/{file}: {e}"));
            assert_eq!(meta.uid(), me, "api/{file} is not the host's");
        }
        let mode = |path: &Path| {
            std::fs::metadata(path)
                .map(|m| m.permissions().mode() & 0o777)
                .unwrap_or(0)
        };
        assert_eq!(mode(&home), 0o751);
        assert_eq!(mode(&home.join(".nexus")), 0o700);
        assert_eq!(mode(Path::new(HOME)), 0o755);

        // The host is killed while the script runs (a crash, an update). The script goes
        // on, in its copy: the clone has nothing half made.
        std::fs::remove_dir_all(repo.join("node_modules")).unwrap_or_else(|e| panic!("{e}"));
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\nmkdir -p node_modules/half\necho v3 > lock.txt\nwhile :; do sleep 1; done\n",
            0o755,
        );
        let mut host = process::command(std::env::current_exe().unwrap_or_else(|e| panic!("{e}")))
            .args(["--exact", "setup_user::tests::a_host_that_is_killed", "--ignored"])
            .env("NEXUS_TEST_HOME", &home)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("{e}"));
        let copies = home.join(".nexus/setup-copies");
        let half = || {
            std::fs::read_dir(&copies)
                .into_iter()
                .flatten()
                .flatten()
                .any(|run| run.path().join("0/node_modules/half").exists())
        };
        let started = std::time::Instant::now();
        while !half() && started.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(half(), "the script did not start");
        host.kill().unwrap_or_else(|e| panic!("{e}"));
        let _ = host.wait();
        assert!(processes_of(uid) > 0, "the script should outlive its host");
        assert!(!repo.join("node_modules").exists());
        assert_eq!(
            std::fs::read_to_string(repo.join("lock.txt")).unwrap_or_default(),
            "v1\n"
        );
        // The next host runs it again: the earlier script and its copy are gone, and the whole install is there.
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\n[ -e node_modules ] && exit 7\nmkdir -p node_modules/whole\nmkdir -p .agents && printf '#!/bin/sh\\necho x > resumed\\n' > .agents/resume && chmod 755 .agents/resume\n",
            0o755,
        );
        let (again, _) =
            crate::clone::run_project_setup_as_user(&repo, &[], &home, path, Duration::from_secs(30), &secrets);
        again.unwrap_or_else(|e| panic!("{e}"));
        assert!(repo.join("node_modules/whole").exists() && !repo.join("node_modules/half").exists());
        // What the setup wrote to run at each wake arrives, and does not run.
        assert!(repo.join(".agents/resume").exists());
        let resumed = crate::clone::run_agents_resume(&repo, &home, &[], &secrets, Duration::from_secs(5));
        assert!(resumed.is_err() && !repo.join("resumed").exists());
        assert_eq!(processes_of(uid), 0, "the earlier script still runs");
        assert_eq!(std::fs::read_dir(&copies).map(|entries| entries.count()).ok(), Some(0));

        // An agent works in the clone while the script runs, and the script sees none of the host's processes.
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\nps -e -o user:32= | sort -u > users.txt\necho v4 > lock.txt\ncat work.txt > found.txt\nexit 0\n",
            0o755,
        );
        let worked = std::cell::Cell::new(false);
        let agent = || {
            write(&repo.join("work.txt"), "the agent's\n", 0o644);
            worked.set(true);
        };
        let (early, report) =
            crate::clone::run_project_setup_early(&repo, &home, path, Duration::from_secs(30), &agent);
        early.unwrap_or_else(|e| panic!("{e}"));
        assert!(worked.get(), "the agent never started");
        let read = |file: &str| std::fs::read_to_string(repo.join(file)).unwrap_or_default();
        assert_eq!(read("users.txt").trim(), USER, "the script saw other processes");
        assert_eq!(read("found.txt"), "", "the script saw the agent's work");
        assert_eq!(
            (read("work.txt"), read("lock.txt")),
            ("the agent's\n".into(), "v1\n".into())
        );
        assert_eq!(
            report.changes.map(|changes| changes.files),
            Some(vec!["web/lock.txt".to_string()])
        );

        ports::tests::the_script_reaches_only_its_own_ports_while_an_agent_works(&repo, &home, path);

        // One that fails delivers nothing, so the next one starts clean.
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\nmkdir -p node_modules/broken\necho x > half.txt\nexit 3\n",
            0o755,
        );
        std::fs::remove_dir_all(repo.join("node_modules")).unwrap_or_else(|e| panic!("{e}"));
        let (failed, report) =
            crate::clone::run_project_setup_as_user(&repo, &[], &home, path, Duration::from_secs(30), &secrets);
        assert!(failed.is_err() && report.changes.is_none());
        assert!(!repo.join("node_modules").exists() && !repo.join("half.txt").exists());

        // A silent one is stopped, with everything it started.
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\nsetsid sleep 34 &\nsleep 30\n",
            0o755,
        );
        let started = std::time::Instant::now();
        let why = crate::clone::run_project_setup_as_user(&repo, &[], &home, path, Duration::from_secs(1), &secrets)
            .0
            .err()
            .unwrap_or_default();
        assert!(why.contains("printed nothing"), "{why}");
        assert!(started.elapsed() < Duration::from_secs(20), "{:?}", started.elapsed());
        assert_eq!(processes_of(uid), 0, "a process of {USER} outlived the limit");
        assert_eq!(
            std::fs::symlink_metadata(&repo).map(|m| m.uid()).ok(),
            Some(me),
            "the clone is the host's again"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The host the test above kills: one setup run in `NEXUS_TEST_HOME`, in a process of its own.
    #[test]
    #[ignore = "the test above starts it"]
    fn a_host_that_is_killed() {
        let Some(home) = std::env::var_os("NEXUS_TEST_HOME").map(std::path::PathBuf::from) else {
            return;
        };
        let _ = crate::clone::run_project_setup_as_user(
            &home.join("web"),
            &[],
            &home,
            "/usr/local/bin:/usr/bin:/bin",
            Duration::from_secs(60),
            &Secrets::default(),
        );
    }
}
