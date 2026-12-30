//! On a cloud machine, the project's setup script runs as its own unprivileged OS user, [`USER`], not
//! as the host's: repository code at boot must not reach the host's folder (`~/.nexus/host`: its token, `cloud.json`,
//! `agent.env`, the setup's state), the person's credentials, or anything it could leave running to catch them later.
//!
//! The machine's user may use `sudo` without a password (the image installs with it). Around each run, the host:
//! 1. makes the user when the machine has none ([`ENSURE`]: a system user, no login shell, expired, so it is
//!    for `setpriv` alone, its own home [`HOME`], no cron or at jobs), and gives it no service manager ([`without_services`]);
//! 2. closes its own home to other users except to pass through it (`o=x`: no listing, no reading of what is private,
//!    which is everything the host and the machine's preparation write: they run with umask 077) and makes `~/.nexus`
//!    0700;
//! 3. gives the user a layer over each of the project's clones ([`Layer`]), or a copy of it (`chown -hR`), so the setup
//!    can install there ([`crate::clone`]'s `setup_copy`). The clones stay the host's;
//! 4. runs the script through `sudo setpriv` as the user, with no new privileges (no sudo, no setuid program), its own
//!    home and a short list of variables ([`command`]). It runs in the project's folder (`clone::project_folder`),
//!    outside the host's home, which links each clone by its folder name: the user may list that folder, and enters
//!    each clone through the home it may only pass through. At a clone's path the run finds its copy, through a mount
//!    that only the run has ([`Mount`]). Where the machine has systemd, the script gets a control group of its own, with
//!    a limit on its processes ([`GROUP`]): however many it starts, the host can still start its own;
//! 5. ends every process of the user ([`end_all`]): a `setsid`, a double fork or a dropped mark escapes a process group,
//!    not a user;
//! 6. gives the copies back to the host's user ([`take_back`]), who alone may write in them from then on, and who moves
//!    what the setup made into the clones. Only when step 5 left no process.
//!
//! A machine that cannot copy (a full disk) or mount ([`can_mount`]) hands over the clones themselves, and takes them
//! back in step 6 before git reads their config as the host. Until step 5 left no process, they stay the user's.
//!
//! While an agent works beside the script, the user also sees only its own processes and no system bus ([`MOUNT`]),
//! reaches only its own local ports ([`ports`]), and has a limit on its memory ([`MOST_MEMORY`]). What it writes in memory
//! is its own, counts for that limit and ends with it.
//!
//! The host's state (`setup.json`) and the files the preparation waits on stay in `~/.nexus/host`, which the user can
//! neither read nor write.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::project_env::{self, Secrets};
use crate::{git, process};

#[cfg(all(test, target_os = "linux"))]
mod memory_tests;
pub(crate) mod ports;

/// The OS user the setup script runs as.
pub const USER: &str = "nexus-setup";

/// Its home folder: its caches and tools. Readable by all (0755), so what the setup made point there (a virtual
/// environment's Python) works for the agent too.
pub const HOME: &str = "/var/lib/nexus-setup";

/// The `PATH` `sudo` and the commands it runs are found on.
const SYSTEM_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// Makes the user once, and its home, as root (`sh -c ENSURE sh <user> <home>`). It may run on every setup: a user
/// that exists is kept, and one made meanwhile by another run is taken. Its account is expired (day 1): `setpriv`, which
/// runs the script, asks no account, and nothing else has to work with it. One made before that rule gets it here.
const ENSURE: &str = r#"set -eu
user="$1"; home="$2"
if ! id -u "$user" >/dev/null 2>&1; then
  useradd --system --user-group --home-dir "$home" --shell /usr/sbin/nologin --expiredate 1970-01-02 "$user" ||
    id -u "$user" >/dev/null
fi
expired() { [ "$(getent shadow "$user" | cut -d: -f8)" = 1 ]; }
expired || usermod --expiredate 1 "$user" || { sleep 1; expired; }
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
    /// `copy` names a layer ([`Layer`]) over the clone, not a whole copy.
    pub(crate) layer: bool,
    /// Where the layer reads the clone, when that is not at the clone's path.
    pub(crate) below: Option<Below>,
}

/// A clone in the folder below the file system that is mounted at the home folder. A cloud machine's home folder starts
/// on a file system that a process serves (FUSE), over the folder on the disk that takes its place about a minute later.
/// What is written through the home folder is in the folder below at once. A layer that reads there is on the disk from
/// the start, and the change of the home folder does not touch it.
#[derive(Debug, Clone)]
pub(crate) struct Below {
    /// The home folder.
    home: std::path::PathBuf,
    /// The clone's folder there, as `stat` numbers it.
    id: String,
}

/// Lists the folder `$1`: its commit and index, then the name, kind, rights, owner, size, time and link of all in it.
const LISTED: &str = r#"set -eu
cd -- "$1"
sha256sum .git/HEAD .git/index
find . -printf '%y\t%m\t%U:%G\t%s\t%T@\t%P//%l\0'
"#;

/// As root, in a mount namespace of its own (`sh -c LISTED_BELOW sh <home> <clone, from there> <an empty folder>
/// <LISTED>`): the same for the clone in the folder below the home folder, after a line with that folder's number. The
/// folder above the home folder is shown without what is mounted in it. A file with less on the disk than its size is
/// not all there.
const LISTED_BELOW: &str = r#"set -eu
mount --bind -- "$(dirname "$1")" "$3"
at="$3/$(basename "$1")/$2"
if [ ! -d "$at" ] || [ -L "$at" ]; then echo "it is not there" >&2; exit 1; fi
short="$(find "$at" -type f -printf '%b %s\n' | awk '$1 * 512 < $2 { n++ } END { print n + 0 }')"
[ "$short" = 0 ] || { echo "$short files are not all there" >&2; exit 1; }
stat -c %d:%i -- "$at"
exec sh -c "$4" sh "$at"
"#;

/// As root, in a mount namespace of its own (`sh -c SIZED_BELOW sh <home> <an empty folder> <clones, from there>`): what
/// the clones take in the folder below the home folder, as `du` tells it.
const SIZED_BELOW: &str = r#"set -eu
mount --bind -- "$(dirname "$1")" "$2"
cd -- "$2/$(basename "$1")"
shift 2
exec du -sxcB1 -- "$@"
"#;

/// As root, in a mount namespace of its own (`sh -c COPIED_BELOW sh <home> <clone, from there> <an empty folder> <the
/// clone's number> <to> <user> <group>`): copies the clone in the folder below the home folder, as the host's user.
const COPIED_BELOW: &str = r#"set -eu
mount --bind -- "$(dirname "$1")" "$3"
at="$3/$(basename "$1")/$2"
[ "$(stat -c %d:%i -- "$at")" = "$4" ] || { echo "the clone below is another one" >&2; exit 1; }
exec setpriv --reuid="$6" --regid="$7" --clear-groups -- cp -a --reflink=auto -T -- "$at" "$5"
"#;

impl Below {
    /// `clone` below `home`, when it is the same there in all that [`LISTED`] tells. `empty`: a folder to mount on.
    /// Err: why not. Also all that is in the clone, but its git folder: a folder that holds something is true.
    pub(crate) fn same(home: &Path, clone: &Path, empty: &Path) -> Result<(Below, Held), String> {
        let inside = clone.strip_prefix(home).map_err(|_| "it is not in the home folder")?;
        let shown = process::command("sh")
            .args(["-c", LISTED, "sh"])
            .arg(clone)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|error| format!("it could not be listed: {error}"))?;
        if !shown.status.success() {
            return Err("it could not be listed".into());
        }
        let below = sudo_output(&[
            "unshare".as_ref(),
            "--mount".as_ref(),
            "--propagation".as_ref(),
            "private".as_ref(),
            "--".as_ref(),
            "sh".as_ref(),
            "-c".as_ref(),
            LISTED_BELOW.as_ref(),
            "sh".as_ref(),
            home.as_os_str(),
            inside.as_os_str(),
            empty.as_os_str(),
            LISTED.as_ref(),
        ])?;
        let end = below
            .iter()
            .position(|byte| *byte == b'\n')
            .ok_or("it could not be listed")?;
        let (id, below) = (&below[..end], &below[end + 1..]);
        // Two file systems list a folder in different orders.
        let sorted = |listing: &[u8]| {
            let mut all: Vec<Vec<u8>> = listing.split(|byte| *byte == 0).map(<[u8]>::to_vec).collect();
            // The first entry stands after the lines on the commit and the index.
            let head = all.first_mut().map(std::mem::take).unwrap_or_default();
            all.extend(head.split(|byte| *byte == b'\n').map(<[u8]>::to_vec));
            all.sort_unstable();
            all
        };
        let shown = sorted(&shown.stdout);
        if shown != sorted(below) {
            return Err("it is not the same there".into());
        }
        let below = Below {
            home: home.to_path_buf(),
            id: String::from_utf8_lossy(id).into_owned(),
        };
        Ok((below, held(&shown)))
    }

    /// What `du` tells of `clones` in the folder below `home`. They are not checked: ask [`Below::same`] of each before it
    /// is read. `empty`: a folder to mount on.
    pub(crate) fn sizes(home: &Path, clones: &[&Path], empty: &Path) -> Result<Vec<u8>, String> {
        let mut args: Vec<&std::ffi::OsStr> = [
            "unshare",
            "--mount",
            "--propagation",
            "private",
            "--",
            "sh",
            "-c",
            SIZED_BELOW,
            "sh",
        ]
        .map(AsRef::as_ref)
        .to_vec();
        args.extend([home.as_os_str(), empty.as_os_str()]);
        for clone in clones {
            let inside = clone.strip_prefix(home).map_err(|_| "it is not in the home folder")?;
            args.push(inside.as_os_str());
        }
        sudo_output(&args)
    }

    /// Copies the clone at `clone` from the folder below to `to`, a new folder that the host's user owns. `empty`: a
    /// folder to mount on. The copy goes on in one place when the home folder changes meanwhile.
    pub(crate) fn copy(&self, clone: &Path, empty: &Path, to: &Path) -> Result<(), String> {
        let inside = clone
            .strip_prefix(&self.home)
            .map_err(|_| "it is not in the home folder")?;
        let (user, group) = (nix::unistd::getuid().to_string(), nix::unistd::getgid().to_string());
        sudo(&[
            "unshare".as_ref(),
            "--mount".as_ref(),
            "--propagation".as_ref(),
            "private".as_ref(),
            "--".as_ref(),
            "sh".as_ref(),
            "-c".as_ref(),
            COPIED_BELOW.as_ref(),
            "sh".as_ref(),
            self.home.as_os_str(),
            inside.as_os_str(),
            empty.as_os_str(),
            self.id.as_ref(),
            to.as_os_str(),
            user.as_ref(),
            group.as_ref(),
        ])
    }
}

/// What a clone holds, and for each whether it is a folder with something in it.
pub(crate) type Held = std::collections::HashMap<std::path::PathBuf, bool>;

/// The names in the lines of [`LISTED`], but the clone's git folder.
fn held(lines: &[Vec<u8>]) -> Held {
    use std::os::unix::ffi::OsStrExt;
    let mut held = Held::new();
    for line in lines {
        // No name from `find` has two slashes together.
        let Some(name) = line.splitn(6, |byte| *byte == b'\t').nth(5) else {
            continue;
        };
        let end = name.windows(2).position(|two| two == b"//").unwrap_or(name.len());
        let path = Path::new(std::ffi::OsStr::from_bytes(&name[..end]));
        if path.as_os_str().is_empty() || path.starts_with(".git") {
            continue;
        }
        held.entry(path.to_path_buf()).or_insert(false);
        if let Some(folder) = path.parent().filter(|folder| !folder.as_os_str().is_empty()) {
            held.insert(folder.to_path_buf(), true);
        }
    }
    held
}

/// The folders of a layer over a clone, beside each other and with one name: all that a run writes at the clone's path
/// goes in the first, and the clone itself is only read.
pub(crate) struct Layer(std::path::PathBuf);

impl Layer {
    pub(crate) fn at(copy: &Path) -> Layer {
        Layer(copy.to_path_buf())
    }

    fn named(&self, end: &str) -> std::path::PathBuf {
        let mut name = self.0.clone().into_os_string();
        name.push(end);
        name.into()
    }

    /// What the run wrote, and nothing else. What it removed is a mark there.
    pub(crate) fn written(&self) -> std::path::PathBuf {
        self.named(".new")
    }

    /// Makes its folders, for a layer over `clone`. They are empty, so this takes no time whatever the clone holds.
    pub(crate) fn make(&self, clone: &Path) -> std::io::Result<()> {
        for end in ["", ".new", ".work", ".seen", ".under"] {
            crate::private_fs::create_dir(&self.named(end))?;
        }
        std::os::unix::fs::symlink(clone, self.named(".clone"))?;
        // The run finds this folder in place of the clone's own.
        std::fs::set_permissions(self.written(), std::fs::metadata(clone)?.permissions())
    }

    /// Shows the host the clone with what the run wrote, at the layer's own name. Call it once none of the run's
    /// processes is left and what it wrote is the host's again.
    pub(crate) fn show(&self) -> Result<(), String> {
        sudo(&[
            "sh".as_ref(),
            "-c".as_ref(),
            SHOW_LAYER.as_ref(),
            "sh".as_ref(),
            self.0.as_os_str(),
        ])
    }

    /// Ends [`Layer::show`]. Nothing to do when nothing is shown.
    pub(crate) fn hide(&self) -> Result<(), String> {
        use std::os::unix::fs::MetadataExt;
        let disk = |path: &Path| std::fs::symlink_metadata(path).map(|meta| meta.dev()).ok();
        if self.0.parent().and_then(disk) == disk(&self.0) {
            return Ok(());
        }
        // A process that starts just now holds every open file for a moment: the folder is empty at once all the same.
        const HIDE: &str = r#"umount -- "$1" 2>/dev/null || umount --lazy -- "$1""#;
        sudo(&[
            "sh".as_ref(),
            "-c".as_ref(),
            HIDE.as_ref(),
            "sh".as_ref(),
            self.0.as_os_str(),
        ])
    }
}

/// How a layer is mounted. `redirect_dir`, `metacopy`: each folder and file in it is whole, never a note about the
/// clone's, so it can be moved. `volatile`: without it, the end of each mount waits until the disk has written all that
/// anybody left to write, a new clone for one. After a hard stop such a layer cannot be trusted, and none is used again:
/// what a run made is written to the disk before it is moved out (`setup_copy`). Such a mount needs a work folder that
/// no other had: each makes its own in the layer's (`$w`).
macro_rules! layer_options {
    () => {
        "index=off,metacopy=off,redirect_dir=off,xino=off,volatile"
    };
}

/// As root (`sh -c SHOW_LAYER sh <layer>`). The folders are named from their own folder: a path may hold what a mount
/// option cannot.
const SHOW_LAYER: &str = concat!(
    r#"set -eu
cd "$(dirname "$1")"; n="$(basename "$1")"; w="$(mktemp -d "$n.work/XXXXXX")"
mount -t overlay -o "nosuid,nodev,noexec,lowerdir=$n.clone,upperdir=$n.new,workdir=$w,"#,
    layer_options!(),
    r#"" overlay "$1"
"#
);

/// As root, in a mount namespace of its own: puts `$6` copies in place of their clones (five arguments each: its kind, the copy, the clone, and for
/// a layer that reads the clone below the home folder, [`Below`]'s two), then runs
/// the rest. When a mount fails nothing runs, so a script never runs in a clone by mistake. A layer shows the clone's
/// files as the user's own (`$3`; they are `$4:$5`'s on the disk), which changes nothing in the clone. With `hide` first, the run
/// sees no process but its user's own, has no system bus, and has shared memory of its own that ends with it: an agent
/// works on the machine meanwhile.
///
/// For that, each file system in memory is looked for as the run starts. The run can write in none of them, and has an
/// empty folder of its own at each folder there that everybody may write in. A folder that somebody makes there later
/// is not one of its own, so it cannot write in that one. No run where `$2` (the user's home), a copy, a clone or a
/// folder for temporary files is in memory: those stay.
const MOUNT: &str = concat!(
    r#"set -eu
hide="$1"
on_disk() {
  on="$(stat -f -c %T -- "$1")"
  case "$on" in tmpfs | ramfs) echo "$1 is in memory" >&2; exit 1 ;; esac
}
if [ "$hide" = hide ]; then
  mount -t proc -o nosuid,nodev,noexec,hidepid=2 proc /proc
  for bus in /run/dbus /var/run/dbus; do
    [ ! -d "$bus" ] || mount -t tmpfs -o ro,nosuid,nodev,noexec,size=4k,mode=755 tmpfs "$bus"
    [ ! -e "$bus/system_bus_socket" ]
  done
  for socket in /run/systemd/private /run/systemd/io.systemd.*; do
    [ ! -S "$socket" ] || mount --bind /dev/null "$socket"
  done
  for stays in /tmp /var/tmp "$2"; do on_disk "$stays"; done
  mounts="$(cat /proc/self/mountinfo)"
  while read -r id _ _ _ at options rest; do
    case "${rest#*- }" in "tmpfs "* | "ramfs "* | "devtmpfs "* | "hugetlbfs "*) ;; *) continue ;; esac
    at="$(printf '%b' "$at")"
    [ -d "$at" ] || [ -f "$at" ] || continue
    # Another mount is over this one: nobody reaches it.
    [ "$(sed -n 's/^mnt_id:[[:space:]]*//p' /proc/self/fdinfo/3 3< "$at")" = "$id" ] || continue
    case ",$options," in *,ro,*) ;; *) mount -o "remount,bind,$options,ro" "$at" ;; esac
    [ -d "$at" ] || continue
    find "$at" -xdev -type d -perm -0002 -prune -print 2>/dev/null | while IFS= read -r shared; do
      mount -t tmpfs -o nosuid,nodev,mode=1777 tmpfs "$shared" || [ ! -d "$shared" ]
    done
  done <<MOUNTS
$mounts
MOUNTS
  [ ! -d /dev/mqueue ] || mount -t mqueue -o nosuid,nodev,noexec mqueue /dev/mqueue
fi
user="$3"; uid="$4"; gid="$5"; n="$6"; shift 6
while [ "$n" -gt 0 ]; do
  if [ "$hide" = hide ]; then on_disk "$2"; on_disk "$3"; fi
  if [ "$1" = layer ]; then (
    cd "$(dirname "$2")"; l="$(basename "$2")"; w="$(mktemp -d "$l.work/XXXXXX")"
    from="$3"
    if [ -n "$4" ]; then
      mount --bind -- "$(dirname "$4")" "$l.under"
      from="$l.under/$(basename "$4")/${3#"$4"/}"
      [ "$(stat -c %d:%i -- "$from")" = "$5" ] || { echo "the clone below is another one" >&2; exit 1; }
    fi
    mount --bind -o "X-mount.idmap=u:$uid:$(id -u "$user"):1 g:$gid:$(id -g "$user"):1" -- "$from" "$l.seen"
    # The run never has the folder above the home folder.
    [ -z "$4" ] || umount -- "$l.under"
    mount -t overlay -o "lowerdir=$l.seen,upperdir=$l.new,workdir=$w,"#,
    layer_options!(),
    r#"" overlay "$3"
  ); else
    mount --bind -- "$2" "$3"
  fi
  shift 5; n=$((n - 1))
done
exec "$@"
"#
);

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
        if hide { "--ipc" } else { "--" },
        "sh",
        "-c",
        MOUNT,
        "sh",
    ]
    .iter()
    .map(std::ffi::OsString::from)
    .collect();
    args.push(if hide { "hide" } else { "show" }.into());
    args.push(HOME.into());
    args.push(USER.into());
    args.push(nix::unistd::getuid().to_string().into());
    args.push(nix::unistd::getgid().to_string().into());
    args.push(mounts.len().to_string().into());
    for mount in mounts {
        args.push(if mount.layer { "layer" } else { "copy" }.into());
        args.push(mount.copy.clone().into_os_string());
        args.push(mount.clone.clone().into_os_string());
        let (home, id) = match &mount.below {
            Some(below) => (below.home.clone().into_os_string(), below.id.clone().into()),
            None => Default::default(),
        };
        args.push(home);
        args.push(id);
    }
    args
}

/// Whether this machine lets a run have `mounts`, and with `hide` be kept from others' processes. Err: why not.
pub(crate) fn can_mount(mounts: &[Mount], hide: bool) -> Result<(), String> {
    let mut args = mounted(mounts, hide);
    args.push("true".into());
    sudo(&args.iter().map(std::ffi::OsString::as_os_str).collect::<Vec<_>>())
}

/// As root (`sh -c NO_SERVICES sh <user>`): masks the user's systemd manager, stops it, and forgets that it was to start
/// with the machine. Nothing to do on a machine without systemd.
const NO_SERVICES: &str = r#"set -eu
user="$1"; unit="user@$(id -u "$1").service"
[ -d /run/systemd/system ] || exit 0
systemctl --quiet mask --now "$unit"
rm -f "/var/lib/systemd/linger/$user"
"#;

/// Leaves the user without a systemd manager of its own, so what a script starts ends with its run and nothing of it
/// starts with the machine. Before each setup, and when a host starts: a machine may have the user from an older host.
/// Nothing to do while the machine has no such user.
pub fn without_services() -> Result<(), String> {
    if uid_of(USER)?.is_none() {
        return Ok(());
    }
    sudo(&["sh", "-c", NO_SERVICES, "sh", USER].map(AsRef::as_ref))
}

/// The start of the name of a script's control group, a systemd scope. The run's id follows.
const GROUP: &str = "nexus-setup-run-";

/// The most processes and threads of a script, as systemd counts it: half of what the machine can have.
const MOST_PROCESSES: &str = "TasksMax=50%";

/// The most memory of a script beside an agent, of what the machine has. The host and the agent keep the rest.
const MOST_MEMORY: &str = "MemoryMax=75%";

/// It does not move to the disk what is over that.
const NO_SWAP: &str = "MemorySwapMax=0";

/// One process that runs out of memory ends alone, as under the host's own service: the script goes on.
const OUT_OF_MEMORY: &str = "OOMPolicy=continue";

/// How long [`end_all`] tries.
const END_LIMIT: Duration = Duration::from_secs(10);

/// As root (`sh -c END sh <user> <group>`): kills what the scripts' control groups hold, then each process of the user.
/// `kill -9 -1` as the user reaches each of its processes but the shell that sends it.
const END: &str = r#"for group in /sys/fs/cgroup/*.slice/"$2"*.scope; do
  [ ! -e "$group/cgroup.kill" ] || echo 1 > "$group/cgroup.kill"
done
exec setpriv --reuid="$1" --regid="$1" --clear-groups -- sh -c 'kill -9 -1 2>/dev/null; exit 0'
"#;

/// Runs `args` as root through `sudo -n`, and answers why it failed.
fn sudo(args: &[&std::ffi::OsStr]) -> Result<(), String> {
    sudo_output(args).map(drop)
}

/// [`sudo`], with what it printed.
fn sudo_output(args: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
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
        Ok(out.stdout)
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
    without_services()?;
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
    grouped: bool,
) -> std::process::Command {
    let mut command = process::command("sudo");
    command.current_dir(dest).env_clear().env("PATH", SYSTEM_PATH).arg("-n");
    if grouped {
        command
            .args(["systemd-run", "--scope", "--quiet", "--collect"])
            .args(limits(hide))
            .arg(format!("--unit={GROUP}{run_id}"))
            .arg("--");
    }
    command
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

/// What a script's control group may have; `hide`: beside an agent.
fn limits(hide: bool) -> Vec<&'static str> {
    let mut limits = vec!["-p", MOST_PROCESSES, "-p", OUT_OF_MEMORY];
    if hide {
        limits.extend(["-p", MOST_MEMORY, "-p", NO_SWAP]);
    }
    limits
}

/// Whether the group that runs this has a limit on its memory: a kernel may not keep one. One with no file for swap has
/// no swap.
const MEMORY_IS_LIMITED: &str = r#"group="/sys/fs/cgroup$(cut -d: -f3- /proc/self/cgroup)"
most="$(cat "$group/memory.max")" && [ "$most" != max ] || exit 1
[ ! -e "$group/memory.swap.max" ] || [ "$(cat "$group/memory.swap.max")" = 0 ]"#;

/// Whether this machine gives a script a control group of its own, with the [`limits`] it has beside an agent when
/// `hide`. Err: why not.
pub(crate) fn can_group(hide: bool) -> Result<(), String> {
    if !Path::new("/run/systemd/system").is_dir() {
        return Err("the machine has no systemd".into());
    }
    let mut args = vec!["systemd-run", "--scope", "--quiet", "--collect"];
    args.extend(limits(hide));
    args.extend(["--", "sh", "-c", if hide { MEMORY_IS_LIMITED } else { "true" }]);
    sudo(&args.into_iter().map(AsRef::as_ref).collect::<Vec<_>>())
}

/// How `end` ended a run's processes, and how the script went.
pub(crate) struct Run {
    pub(crate) ran: std::io::Result<Option<git::Ran>>,
    pub(crate) ended: Result<(), String>,
}

/// Runs `script` as the user (steps 4 and 5) until it prints nothing for `silence`: None when it was stopped for that.
/// The host may not signal the user's processes, so they all end through `end` ([`end_all`]), and every run ends with it.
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
    end: fn() -> Result<(), String>,
) -> Run {
    let exports = !secrets.is_empty();
    // Asked before with `hide`.
    let grouped = hide
        || can_group(false)
            .inspect_err(|why| eprintln!("nexus-workbench: the setup script gets no limit on its processes: {why}"))
            .is_ok();
    let ran = git::output_ending_all_until_silent(
        command(script, dest, mounts, hide, path, run_var, run_id, exports, grouped),
        exports.then(|| secrets.export_input()),
        silence,
        &|| {
            if let Err(why) = end() {
                eprintln!("nexus-workbench: could not stop the setup script: {why}");
            }
        },
    );
    Run { ran, ended: end() }
}

/// Step 5: ends every process of the user, and answers once none is left. It tries for some seconds: the machine may be
/// so full that `sudo` cannot start.
pub(crate) fn end_all() -> Result<(), String> {
    let Some(uid) = uid_of(USER)? else {
        return Ok(());
    };
    until_none_left(END_LIMIT, &kill_all, &|| left(uid))
}

/// Whether no process of the user is left after one try to end them.
pub(crate) fn end_once() -> bool {
    match uid_of(USER) {
        Ok(None) => true,
        Ok(Some(uid)) => kill_all().is_ok() && left(uid) == Ok(0),
        Err(_) => false,
    }
}

/// [`end_once`], which also takes the port rules away once none is left.
pub(crate) fn end_once_and_open() -> bool {
    let ended = end_once();
    if ended {
        ports::open();
    }
    ended
}

/// Whether a process of the user lives, or that cannot be known.
pub(crate) fn lives() -> bool {
    match uid_of(USER) {
        Ok(None) => false,
        Ok(Some(uid)) => left(uid) != Ok(0),
        Err(_) => true,
    }
}

fn until_none_left(
    limit: Duration,
    kill: &dyn Fn() -> Result<(), String>,
    left: &dyn Fn() -> Result<usize, String>,
) -> Result<(), String> {
    let since = Instant::now();
    loop {
        let why = match kill().and_then(|()| left()) {
            Ok(0) => return Ok(()),
            Ok(_) => format!("processes of {USER} are still running"),
            Err(why) => why,
        };
        if since.elapsed() >= limit {
            return Err(why);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn kill_all() -> Result<(), String> {
    sudo(&["sh", "-c", END, "sh", USER, GROUP].map(AsRef::as_ref))
}

/// Step 6: gives `dest` back to the host's user, links included (never what they point at), with no right to write for
/// anyone else ([`only_the_owner_writes`]).
pub(crate) fn take_back(dest: &Path) -> Result<(), String> {
    let owner = format!("{}:{}", nix::unistd::getuid(), nix::unistd::getgid());
    sudo(&[
        "chown".as_ref(),
        "-hR".as_ref(),
        owner.as_ref(),
        "--".as_ref(),
        dest.as_os_str(),
    ])?;
    only_the_owner_writes(dest).map_err(|error| format!("could not set the rights in {}: {error}", dest.display()))
}

/// Leaves the right to write in `dest`, and in all that is in it, to its owner: a clone's files are the host's user's
/// alone. Access lists go whole, also the ones that new files in a folder would get. Links are neither changed nor
/// entered.
fn only_the_owner_writes(dest: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    const LISTS: [&str; 2] = ["system.posix_acl_access", "system.posix_acl_default"];
    let mut left = vec![dest.to_path_buf()];
    while let Some(path) = left.pop() {
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.is_symlink() {
            continue;
        }
        for list in LISTS.iter().take(if meta.is_dir() { 2 } else { 1 }) {
            match rustix::fs::lremovexattr(&path, *list) {
                // Without one, or on a file system that has none.
                Ok(()) | Err(rustix::io::Errno::NODATA | rustix::io::Errno::OPNOTSUPP) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let mode = meta.permissions().mode() & 0o7777;
        // A folder is listed below, so its owner must be able to.
        let own = (mode & !0o022) | if meta.is_dir() { 0o500 } else { 0 };
        if own != mode {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(own))?;
        }
        if meta.is_dir() {
            for entry in std::fs::read_dir(&path)? {
                left.push(entry?.path());
            }
        }
    }
    Ok(())
}

/// Removes the folder `dest`, whatever its folders allow. `rm` enters no link.
pub(crate) fn remove(dest: &Path) -> Result<(), String> {
    sudo(&[
        "rm".as_ref(),
        "-rf".as_ref(),
        "--one-file-system".as_ref(),
        "--".as_ref(),
        dest.as_os_str(),
    ])
}

/// Whether something of `dest` is the setup user's: its run did not give the clone back. It looks at the clone, its git
/// folder and what is right in them; `chown -R` changes a folder after what is in it, so one that was cut shows there.
/// What another user made in the clone does not count.
pub(crate) fn is_handed_over(dest: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let uid = match uid_of(USER) {
        Ok(None) => return false,
        Ok(Some(uid)) => uid,
        // Not known: it may still be.
        Err(_) => return true,
    };
    let theirs = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.uid() == uid);
    let git_dir = dest.join(".git");
    [dest, &git_dir].into_iter().any(|folder| {
        // A linked `.git` is not entered.
        let real = std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir());
        theirs(folder)
            || real
                && std::fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|entry| theirs(&entry.path())))
    })
}

/// None when the machine has no such user.
fn uid_of(user: &str) -> Result<Option<u32>, String> {
    use nix::errno::Errno;
    match nix::unistd::User::from_name(user) {
        Ok(found) => Ok(found.map(|user| user.uid.as_raw())),
        // Some machines say it like this.
        Err(Errno::ENOENT | Errno::ESRCH) => Ok(None),
        Err(error) => Err(format!("could not look up {user}: {error}")),
    }
}

/// How many live processes (not zombies) run as `uid`, or will: a `sudo` that has not changed to the user yet is still
/// root's, and says so on its command line.
fn left(uid: u32) -> Result<usize, String> {
    let becomes = format!("--reuid={USER}");
    let entries = std::fs::read_dir("/proc").map_err(|error| format!("could not read /proc: {error}"))?;
    Ok(entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.parse::<u32>().is_ok())
        })
        // One that is gone meanwhile has no files.
        .filter(|entry| {
            let status = match std::fs::read_to_string(entry.path().join("status")) {
                Ok(status) => status,
                // Not known for another reason: it counts.
                Err(error) => return !matches!(error.raw_os_error(), Some(nix::libc::ENOENT | nix::libc::ESRCH)),
            };
            let field = |name: &str| status.lines().find_map(|line| line.strip_prefix(name)).map(str::trim);
            let live = field("State:").is_some_and(|state| !state.starts_with('Z') && !state.starts_with('X'));
            let owned = field("Uid:")
                .and_then(|ids| ids.split_whitespace().next())
                .is_some_and(|real| real.parse::<u32>().ok() == Some(uid));
            let soon = || {
                std::fs::read(entry.path().join("cmdline"))
                    .is_ok_and(|args| args.split(|byte| *byte == 0).any(|arg| arg == becomes.as_bytes()))
            };
            live && (owned || soon())
        })
        .count())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    /// A layer that reads the clone below the home folder gives the run that clone and nothing else from there, and no
    /// mount of it is left.
    #[test]
    fn a_run_never_has_the_folder_above_the_home_folder() {
        if !can_sudo() {
            return;
        }
        ensure_for_tests();
        let top = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let (home, layers) = (top.path().join("user"), top.path().join("layers"));
        let clone = home.join("web");
        for folder in [clone.join(".git"), layers.clone()] {
            std::fs::create_dir_all(folder).unwrap_or_else(|e| panic!("{e}"));
        }
        for file in [".git/HEAD", ".git/index", "mine"] {
            std::fs::write(clone.join(file), "x").unwrap_or_else(|e| panic!("{e}"));
        }
        let layer = Layer::at(&layers.join("0"));
        layer.make(&clone).unwrap_or_else(|e| panic!("{e}"));
        let (below, _) = Below::same(&home, &clone, &layers.join("0")).unwrap_or_else(|e| panic!("{e}"));
        let mounts = [Mount {
            copy: layers.join("0"),
            clone: clone.clone(),
            layer: true,
            below: Some(below),
        }];
        let mut args = mounted(&mounts, false);
        args.extend(
            [
                "sh",
                "-c",
                "cat \"$1/mine\" /proc/self/mountinfo; ls -A \"$2.under\" >&2",
                "sh",
            ]
            .map(Into::into),
        );
        args.push(clone.clone().into_os_string());
        args.push(layers.join("0").into_os_string());
        let out = process::command("sudo")
            .arg("-n")
            .args(&args)
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        let told = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success() && told.starts_with('x'), "{told}");
        assert!(told.contains("0.seen") && !told.contains("0.under"), "{told}");
        assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
        let here = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
        assert!(!here.contains(&layers.display().to_string()), "{here}");

        // Another folder at that place: no run.
        std::fs::rename(&clone, home.join("old")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir(&clone).unwrap_or_else(|e| panic!("{e}"));
        assert!(can_mount(&mounts, false).is_err());
        let _ = remove(&layers);
    }

    /// The day the user's account ends, as the machine keeps it.
    fn account_end() -> String {
        let line = process::command("sudo")
            .args(["-n", "getent", "shadow", USER])
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        let line = String::from_utf8_lossy(&line.stdout).into_owned();
        line.split(':')
            .nth(7)
            .unwrap_or_else(|| panic!("no account: {line}"))
            .to_string()
    }

    pub(crate) fn ensure_for_tests() {
        let made = sudo(&["sh", "-c", ENSURE, "sh", USER, HOME].map(AsRef::as_ref));
        made.unwrap_or_else(|e| panic!("{e}"));
    }

    /// Whether this machine lets the tests be root without a password (CI, a root container): only then can they make
    /// the user. Elsewhere they say so and pass.
    pub(crate) fn can_sudo() -> bool {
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

    /// An access list that lets the user `uid` read, write and enter, as the kernel keeps it.
    fn list_for(uid: u32) -> Vec<u8> {
        let mut list = 2_u32.to_le_bytes().to_vec();
        for (tag, id) in [
            (1_u16, u32::MAX),
            (2, uid),
            (4, u32::MAX),
            (0x10, u32::MAX),
            (0x20, u32::MAX),
        ] {
            list.extend(tag.to_le_bytes());
            list.extend(if tag == 0x20 { 0_u16 } else { 7 }.to_le_bytes());
            list.extend(id.to_le_bytes());
        }
        list
    }

    /// Gives the user `uid` that list on `path`, and on what is made in it later when it is a folder.
    fn give_list(path: &Path, uid: u32) {
        let lists = ["system.posix_acl_access", "system.posix_acl_default"];
        for name in lists.into_iter().take(if path.is_dir() { 2 } else { 1 }) {
            rustix::fs::lsetxattr(path, name, &list_for(uid), rustix::fs::XattrFlags::empty())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }

    #[test]
    fn only_the_owner_writes_in_a_clone_that_came_back() {
        let root = std::env::temp_dir().join(format!("nexus-rights-{}", uuid::Uuid::new_v4().simple()));
        let clone = root.join("clone");
        write(&clone.join("sub/shared.txt"), "text\n", 0o666);
        write(&clone.join("sub/run.sh"), "#!/bin/sh\n", 0o775);
        write(&clone.join("closed/file"), "text\n", 0o600);
        chmod(&clone.join("closed"), 0o077);
        let outside = root.join("outside.txt");
        write(&outside, "text\n", 0o666);
        std::os::unix::fs::symlink(&outside, clone.join("link")).unwrap_or_else(|e| panic!("{e}"));
        for path in ["", "sub", "sub/shared.txt"] {
            give_list(&clone.join(path), 12_345);
        }

        only_the_owner_writes(&clone).unwrap_or_else(|e| panic!("{e}"));
        let mode = |path: &Path| {
            std::fs::metadata(path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .permissions()
                .mode()
                & 0o777
        };
        for (path, right) in [("sub/run.sh", 0o755), ("closed", 0o555), ("closed/file", 0o600)] {
            assert_eq!(mode(&clone.join(path)), right, "{path}");
        }
        // Made later, it takes nothing from its folder.
        write(&clone.join("sub/later.txt"), "text\n", 0o644);
        for path in ["", "sub", "sub/shared.txt", "sub/later.txt"] {
            let path = clone.join(path);
            assert_eq!(mode(&path) & 0o022, 0, "{}", path.display());
            let mut names = [0_u8; 512];
            let long = rustix::fs::llistxattr(&path, &mut names[..]).unwrap_or_else(|e| panic!("{e}"));
            let names = String::from_utf8_lossy(&names[..long]).into_owned();
            assert!(!names.contains("posix_acl"), "{}: {names}", path.display());
        }
        assert_eq!(mode(&outside), 0o666, "what a link points at");
        let _ = std::fs::remove_dir_all(&root);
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
        // The account of an earlier version had no end.
        ensure_for_tests();
        sudo(&["usermod", "--expiredate", "", USER].map(AsRef::as_ref)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(account_end(), "");
        prepare(&home).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(account_end(), "1", "the run below is of an expired account");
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
        assert!(!lives(), "a process of {USER} outlived the setup");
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
        // on, in its layer: the clone has nothing half made.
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
                .any(|run| run.path().join("0.new/node_modules/half").exists())
        };
        let started = std::time::Instant::now();
        while !half() && started.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(half(), "the script did not start");
        host.kill().unwrap_or_else(|e| panic!("{e}"));
        let _ = host.wait();
        assert!(lives(), "the script should outlive its host");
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
        assert!(!lives(), "the earlier script still runs");
        assert_eq!(std::fs::read_dir(&copies).map(|entries| entries.count()).ok(), Some(0));

        // An agent works in the clone while the script runs, and the script sees none of the host's processes.
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\nps -e -o user:32= | sort -u > users.txt\necho v4 > lock.txt\ncat work.txt > found.txt\n\
             ls /run/dbus > bus.txt\ngroup=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)\ncat $group/memory.max > memory.txt\n\
             cat $group/memory.swap.max > swap.txt\n\
             head -c 50000000 /dev/zero > /dev/shm/nexus-left && ipcmk -M 1000000\n\
             echo yes > kept.txt\n\
             sed -n 's/^shmem //p' $group/memory.stat > shared.txt\nexit 0\n",
            0o755,
        );
        let worked = std::cell::Cell::new(false);
        let agent = || {
            write(&repo.join("work.txt"), "the agent's\n", 0o644);
            worked.set(true);
        };
        let (early, report) =
            crate::clone::run_project_setup_early(&repo, &home, path, Duration::from_secs(30), &agent, end_all);
        early.unwrap_or_else(|e| panic!("{e}"));
        assert!(worked.get(), "the agent never started");
        let read = |file: &str| std::fs::read_to_string(repo.join(file)).unwrap_or_default();
        assert_eq!(read("users.txt").trim(), USER, "the script saw other processes");
        assert_eq!(read("found.txt"), "", "the script saw the agent's work");
        assert_eq!(read("bus.txt"), "", "the script has a system bus");
        assert!(
            read("memory.txt").trim().parse::<u64>().is_ok(),
            "{}",
            read("memory.txt")
        );
        // Its shared memory counts for the limit while it runs, and is gone after it.
        let shared = read("shared.txt").trim().parse::<u64>().unwrap_or(0);
        assert!(shared >= 50_000_000, "{shared}");
        assert!(["", "0"].contains(&read("swap.txt").trim()), "{}", read("swap.txt"));
        assert_eq!(read("kept.txt"), "yes\n");
        assert!(!Path::new("/dev/shm/nexus-left").exists());
        let segments = std::fs::read_to_string("/proc/sysvipc/shm").unwrap_or_default();
        let uid = uid_of(USER).ok().flatten().unwrap_or_else(|| panic!("no {USER}"));
        let theirs = |line: &&str| line.split_whitespace().nth(7) == Some(&uid.to_string());
        assert!(
            segments
                .lines()
                .next()
                .is_some_and(|names| names.split_whitespace().nth(7) == Some("uid"))
        );
        assert_eq!(segments.lines().skip(1).filter(theirs).count(), 0, "{segments}");
        assert_eq!(
            (read("work.txt"), read("lock.txt")),
            ("the agent's\n".into(), "v1\n".into())
        );
        assert_eq!(
            report.changes.map(|changes| changes.files),
            Some(vec!["web/lock.txt".to_string()])
        );

        a_cut_setup_runs_again_from_where_it_began(&repo, &home, path);
        super::memory_tests::the_script_leaves_nothing_in_memory(&repo, &home, path);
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
        assert!(!lives(), "a process of {USER} outlived the limit");
        assert_eq!(
            std::fs::symlink_metadata(&repo).map(|m| m.uid()).ok(),
            Some(me),
            "the clone is the host's again"
        );

        a_run_that_adds_hooks_ends_well_without_them(&repo, &home, path);
        a_run_that_did_not_end_keeps_its_clone(&repo, &home, path);
        a_cut_setup_is_taken_back(&root, &home, &repo, path, &secrets);
        the_user_has_no_service_manager(&repo, &home, path);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The host stopped while the script ran beside the agent. It runs again from where it began: it sees
    /// nothing of the agent's work, and that stays. Part of the one test above.
    fn a_cut_setup_runs_again_from_where_it_began(repo: &Path, home: &Path, path: &str) {
        let began = crate::clone::as_they_are(&[repo], path);
        assert_eq!(began.len(), 1);
        commit(repo, &[("agent.txt", "committed\n"), ("lock.txt", "the agent's\n")]);
        write(&repo.join("draft.txt"), "draft\n", 0o644);
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\nls > again.txt\ncat lock.txt >> again.txt\ngit log --format=%s | wc -l >> again.txt\n\
             id -un >> again.txt\nexit 0\n",
            0o755,
        );
        let mut report = crate::clone::RunReport::default();
        let name = crate::clone::SAVED_SETUP_NAME;
        let secrets = Secrets::default();
        // That it began cannot be saved: it does not begin.
        let no = || false;
        let none = crate::clone::setup_again(repo, &[], name, home, path, &secrets, &began, &no, &mut report);
        assert!(none.is_none() && !repo.join("again.txt").exists());
        // Asked once, with the repositories ready and before the script did anything.
        let asked = std::cell::Cell::new(0);
        let begins = || {
            asked.set(asked.get() + 1);
            !repo.join("again.txt").exists()
        };
        let mut report = crate::clone::RunReport::default();
        crate::clone::setup_again(repo, &[], name, home, path, &secrets, &began, &begins, &mut report)
            .unwrap_or_else(|| panic!("this machine cannot keep the run apart"))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(asked.get(), 1);
        let read = |file: &str| std::fs::read_to_string(repo.join(file)).unwrap_or_default();
        assert_eq!(read("again.txt"), format!("again.txt\nlock.txt\nv1\n1\n{USER}\n"));
        assert_eq!(
            (read("agent.txt"), read("lock.txt"), read("draft.txt")),
            ("committed\n".into(), "the agent's\n".into(), "draft\n".into())
        );
        assert!(report.changes.is_none());
        let back = process::command("git")
            .args(["reset", "--quiet", "--hard", &began[0].commit])
            .current_dir(repo)
            .status();
        assert!(back.is_ok_and(|status| status.success()));
        for file in ["again.txt", "draft.txt"] {
            std::fs::remove_file(repo.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        }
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

    /// What an install adds to git does not stay in the clone, and the setup ends well. Part of the one test above.
    fn a_run_that_adds_hooks_ends_well_without_them(repo: &Path, home: &Path, path: &str) {
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\ngit config core.hooksPath .husky/_\n\
             printf '#!/bin/sh\\n' > .git/hooks/pre-push\nchmod 700 .git/hooks/pre-push\n",
            0o755,
        );
        for copied in [true, false] {
            let limit = Duration::from_secs(30);
            let (ran, report) = crate::clone::run_project_setup_ending(repo, home, path, limit, copied, end_all);
            ran.unwrap_or_else(|e| panic!("{e}"));
            let log = std::fs::read_to_string(home.join(crate::clone::SETUP_LOG)).unwrap_or_default();
            assert!(log.starts_with("done\n"), "{log}");
            if copied {
                let left = report.changes.map(|changes| changes.left).unwrap_or_default();
                assert!(left.iter().any(|line| line.contains("settings and hooks")), "{left:?}");
            } else {
                assert!(log.contains("(core.hookspath, hook pre-push)"), "{log}");
            }
            let config = std::fs::read_to_string(repo.join(".git/config")).unwrap_or_default();
            assert!(!config.contains("husky"), "{config}");
            assert!(!repo.join(".git/hooks/pre-push").exists());
        }
    }

    /// Part of the one test above. A machine starts a user's manager as `systemctl start` does here.
    fn the_user_has_no_service_manager(repo: &Path, home: &Path, path: &str) {
        if !Path::new("/run/systemd/system").is_dir() {
            eprintln!("skipped: no systemd");
            return;
        }
        let uid = uid_of(USER).ok().flatten().unwrap_or_else(|| panic!("no {USER}"));
        let unit = format!("user@{uid}.service");
        let systemctl = |args: &[&str]| {
            let args: Vec<_> = ["systemctl", "--quiet"].iter().chain(args).map(AsRef::as_ref).collect();
            sudo(&args)
        };
        assert!(systemctl(&["start", &unit]).is_err(), "it has one after a setup");

        // A machine of an older host: the account has no end, and the manager runs, and starts with the machine.
        sudo(&["usermod", "--expiredate", "", USER].map(AsRef::as_ref)).unwrap_or_else(|e| panic!("{e}"));
        systemctl(&["unmask", &unit]).unwrap_or_else(|e| panic!("{e}"));
        systemctl(&["start", &unit]).unwrap_or_else(|e| panic!("{e}"));
        let starts = Path::new("/var/lib/systemd/linger").join(USER);
        sudo(&["loginctl", "enable-linger", USER].map(AsRef::as_ref)).unwrap_or_else(|e| panic!("{e}"));
        assert!(starts.exists() && lives());
        without_services().unwrap_or_else(|e| panic!("{e}"));
        assert!(!starts.exists() && !lives());
        assert!(
            systemctl(&["start", &unit]).is_err(),
            "it has one after the host started"
        );

        // A script cannot change that.
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            &format!("#!/bin/sh\nloginctl enable-linger {USER}\nsystemctl unmask {unit}\nexit 0\n"),
            0o755,
        );
        crate::clone::run_project_setup_as_user(repo, &[], home, path, Duration::from_secs(30), &Secrets::default())
            .0
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(systemctl(&["start", &unit]).is_err(), "a script gave it one");
        assert_eq!(account_end(), "1", "the next setup ends the account");
    }

    /// While a process of the script lives, a clone it ran in stays the setup user's, and git does not read it as the
    /// host's. One it had a copy of gets nothing. Part of the one test above.
    fn a_run_that_did_not_end_keeps_its_clone(repo: &Path, home: &Path, path: &str) {
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\ncd web\ngit config alias.st '!true'\ngroup=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)\n\
             echo $group > group.txt\ncat $group/pids.max > most.txt\nsetsid sleep 37 >/dev/null 2>&1 &\n",
            0o755,
        );
        let limit = Duration::from_secs(30);
        let run = |copied| {
            let end = || Err("one is still running".into());
            let (ran, report) = crate::clone::run_project_setup_ending(repo, home, path, limit, copied, end);
            let why = ran.err().unwrap_or_default();
            assert!(why.contains("one is still running"), "{why}");
            assert!(lives() && report.changes.is_none());
        };
        run(true);
        assert!(!repo.join("group.txt").exists(), "a copy was moved beside its script");
        assert!(!is_handed_over(repo));
        end_all().unwrap_or_else(|e| panic!("{e}"));

        run(false);
        let read = |file: &str| std::fs::read_to_string(repo.join(file)).unwrap_or_default();
        assert!(
            read(".git/config").contains("[alias]"),
            "git's config was changed beside the script"
        );
        let owner = std::fs::symlink_metadata(repo.join(".git")).map(|meta| meta.uid());
        assert_eq!(
            owner.ok(),
            uid_of(USER).ok().flatten(),
            "the clone was taken back beside the script"
        );
        // The script had a group of its own, with a limit.
        assert!(read("group.txt").contains(GROUP), "{}", read("group.txt"));
        assert!(read("most.txt").trim().parse::<u32>().is_ok(), "{}", read("most.txt"));
        // One process out of memory does not end the others.
        let group = read("group.txt");
        let unit = group.trim().rsplit('/').next().unwrap_or_default();
        let policy = process::command("systemctl")
            .args(["show", "--property=OOMPolicy", "--value", unit])
            .output()
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(String::from_utf8_lossy(&policy.stdout).trim(), "continue", "{unit}");

        end_all().unwrap_or_else(|e| panic!("{e}"));
        assert!(!lives());
        take_back(repo).unwrap_or_else(|e| panic!("{e}"));
    }

    #[test]
    fn ending_the_processes_goes_on_after_a_try_that_fails_and_gives_up_in_time() {
        let tries = std::cell::Cell::new(0);
        let kill = || {
            tries.set(tries.get() + 1);
            if tries.get() == 1 {
                Err("no room to start sudo".to_string())
            } else {
                Ok(())
            }
        };
        let left = || Ok(usize::from(tries.get() < 3));
        assert_eq!(until_none_left(Duration::from_secs(5), &kill, &left), Ok(()));
        assert_eq!(tries.get(), 3);

        let unknown = || Err("could not read /proc".to_string());
        assert_eq!(
            until_none_left(Duration::ZERO, &|| Ok(()), &unknown),
            unknown().map(|_: usize| ())
        );
        assert!(until_none_left(Duration::ZERO, &|| Ok(()), &|| Ok(1)).is_err());
    }

    /// Hands `repo` over and starts `script` in it, as a host does that then dies: nobody takes the clone back.
    fn cut_off(home: &Path, repo: &Path, path: &str, script: &str) {
        prepare(home)
            .and_then(|()| hand_over(repo))
            .unwrap_or_else(|e| panic!("{e}"));
        let began = Path::new(HOME).join("began");
        let file = Path::new("/bin/sh");
        let mut command = command(file, repo, &[], false, path, "NEXUS_SETUP_RUN", "cut", false, true);
        let mut host = command
            .arg("-c")
            .arg(format!(
                "{script}\ntouch {}\nsetsid sleep 35 &\nsleep 36",
                began.display()
            ))
            .spawn()
            .unwrap_or_else(|e| panic!("{e}"));
        let since = std::time::Instant::now();
        while !began.exists() {
            assert!(since.elapsed() < Duration::from_secs(20), "the script did not begin");
            std::thread::sleep(Duration::from_millis(20));
        }
        let gone = sudo(&["rm".as_ref(), "-f".as_ref(), began.as_os_str()]);
        gone.unwrap_or_else(|e| panic!("{e}"));
        // Its own `sudo` ends with the script, later.
        std::thread::spawn(move || host.wait());
    }

    /// A host died in the middle of the setup. The next one stops the script and takes the clone back with nothing in it
    /// that a clone does not have, and touches nothing outside; the setup then runs again. Part of the one test above.
    fn a_cut_setup_is_taken_back(root: &Path, home: &Path, repo: &Path, path: &str, secrets: &Secrets) {
        use crate::clone::{TakenBack, take_back_after_cut_setup, take_back_with};
        let uid = uid_of(USER).ok().flatten().unwrap_or_else(|| panic!("no {USER}"));
        let me = nix::unistd::getuid().as_raw();
        let owner = |path: &Path| {
            std::fs::symlink_metadata(path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .uid()
        };
        let as_root = |args: &[&std::ffi::OsStr]| sudo(args).unwrap_or_else(|e| panic!("{e}"));
        let clones = [repo.to_path_buf()];

        // A folder and a file outside, which are neither user's.
        let outside = root.join("outside");
        write(&outside.join("kept.txt"), "kept\n", 0o644);
        as_root(&[
            "chown".as_ref(),
            "-R".as_ref(),
            "root:root".as_ref(),
            outside.as_os_str(),
        ]);

        // What a third user left in a clone does not make it the setup user's.
        let data = repo.join("data");
        as_root(&["mkdir".as_ref(), data.as_os_str()]);
        assert!(!is_handed_over(repo), "root's folder is not the setup user's");
        as_root(&["rmdir".as_ref(), data.as_os_str()]);

        let o = outside.display();
        cut_off(
            home,
            repo,
            path,
            &format!(
                "ln -s {o} out; ln -s {o}/kept.txt out.txt; mkdir half; \
                 echo open > kept-open.txt; chmod 666 kept-open.txt .git/config; chmod 777 half; \
                 echo 'touch planted' > .git/hooks/post-commit; chmod 755 .git/hooks/post-commit; \
                 chmod 311 .git/hooks; git config alias.st '!touch planted'"
            ),
        );
        assert!(is_handed_over(repo));
        // While a process is left, the clone stays the setup user's.
        let why = take_back_with(&clones, home, path, &|| Err("one is still running".into()));
        assert!(
            why.as_ref().is_err_and(|why| why.contains("could not be stopped")),
            "{why:?}"
        );
        assert_eq!(owner(repo), uid);
        assert!(lives());
        // One that is there only after the clone is back: nothing looks at the files, or cleans them.
        let ends = std::cell::Cell::new(0);
        let why = take_back_with(&clones, home, path, &|| {
            ends.set(ends.get() + 1);
            if ends.get() == 1 {
                end_all()
            } else {
                Err("one began".into())
            }
        });
        assert!(
            why.as_ref().is_err_and(|why| why.contains("could not be stopped")),
            "{why:?}"
        );
        let config = std::fs::read_to_string(repo.join(".git/config")).unwrap_or_default();
        assert!(config.contains("touch planted"), "{config}");

        assert_eq!(take_back_after_cut_setup(&clones, home, path), Ok(TakenBack::Ready));
        // The setup user cannot write there any more.
        let user = format!("--reuid={USER}");
        let group = format!("--regid={USER}");
        for file in ["kept-open.txt", "half/new.txt", ".git/config"] {
            let tried = sudo(&[
                "setpriv".as_ref(),
                user.as_ref(),
                group.as_ref(),
                "--clear-groups".as_ref(),
                "--".as_ref(),
                "sh".as_ref(),
                "-c".as_ref(),
                "echo more >> \"$1\"".as_ref(),
                "sh".as_ref(),
                repo.join(file).as_os_str(),
            ]);
            assert!(tried.is_err(), "{file}");
        }
        assert!(!lives(), "the first run goes on");
        assert!(!is_handed_over(repo));
        for file in ["", ".git", ".git/config", ".git/hooks", "half", "out", "out.txt"] {
            assert_eq!(owner(&repo.join(file)), me, "{file}");
        }
        for file in [outside.clone(), outside.join("kept.txt")] {
            assert_eq!(owner(&file), 0, "{} changed hands", file.display());
        }
        let hooks = std::fs::read_dir(repo.join(".git/hooks")).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(hooks.count(), 0, "a hook stayed");
        let config = std::fs::read_to_string(repo.join(".git/config")).unwrap_or_default();
        assert!(!config.contains("touch planted"), "{config}");
        write(&repo.join(crate::clone::SAVED_SETUP), "#!/bin/sh\necho again\n", 0o755);
        crate::clone::run_project_setup_as_user(repo, &[], home, path, Duration::from_secs(30), secrets)
            .0
            .unwrap_or_else(|e| panic!("{e}"));

        // Two hosts' runs at once: the second ends the first before it begins.
        cut_off(home, repo, path, "true");
        take_back(repo).unwrap_or_else(|e| panic!("{e}"));
        write(
            &repo.join(crate::clone::SAVED_SETUP),
            "#!/bin/sh\nps -eo args | grep -c '^sleep 3[56]' > web/left.txt\ntrue\n",
            0o755,
        );
        crate::clone::run_project_setup_as_user(repo, &[], home, path, Duration::from_secs(30), secrets)
            .0
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            std::fs::read_to_string(repo.join("left.txt")).unwrap_or_default(),
            "0\n"
        );

        unlike_a_clone_is_moved_aside(root, home, &outside, path);
        as_root(&["rm".as_ref(), "-rf".as_ref(), "--".as_ref(), outside.as_os_str()]);
    }

    /// Clones whose git folder is not like a clone's are moved whole, and the log says where. Nothing outside changes.
    fn unlike_a_clone_is_moved_aside(root: &Path, home: &Path, outside: &Path, path: &str) {
        use crate::clone::{TakenBack, take_back_after_cut_setup};
        let me = nix::unistd::getuid().as_raw();
        let o = outside.display();
        // The host's own file.
        let own = root.join("own");
        let text = "[alias]\n\tst = status\n";
        write(&own, text, 0o644);
        let own_at = own.display();
        // In the last one, only the other repository has lost its git folder.
        let beside_without = "true";
        let mut used = Vec::new();
        for script in [
            format!("rm .git/config; ln -s {own_at} .git/config"),
            "rm .git/config; mkfifo .git/config".to_string(),
            format!("printf '[include]\\n\\tpath = {own_at}\\n' >> .git/config"),
            format!("echo {o} > .git/commondir"),
            format!("mv .git away; ln -s {o} .git"),
            format!("ln -s {own_at} .git/FETCH_HEAD"),
            format!("mkdir -p .git/logs/refs; ln -s {o} .git/logs/refs/remotes"),
            "mkdir .git/worktrees".to_string(),
            "rm -rf .git; chmod 500 .".to_string(),
            beside_without.to_string(),
        ] {
            let clones = [home.join("cut"), home.join("beside")];
            for clone in &clones {
                let made = process::command("git")
                    .args(["init", "--quiet"])
                    .arg(clone)
                    .status()
                    .is_ok_and(|status| status.success());
                assert!(made, "git init");
            }
            write(&clones[1].join("work.txt"), "work\n", 0o644);
            if script == beside_without {
                std::fs::remove_dir_all(clones[1].join(".git")).unwrap_or_else(|e| panic!("{e}"));
            }
            // The other repository is with the setup user too.
            hand_over(&clones[1]).unwrap_or_else(|e| panic!("{e}"));
            cut_off(home, &clones[0], path, &format!("echo work > work.txt; {script}"));
            let taken = take_back_after_cut_setup(&clones, home, path);
            let Ok(TakenBack::SetAside(why)) = taken else {
                used.push((script, taken));
                for clone in &clones {
                    remove(clone).unwrap_or_else(|e| panic!("{e}"));
                }
                continue;
            };
            let log = std::fs::read_to_string(home.join(crate::clone::SETUP_LOG)).unwrap_or_default();
            assert!(log.contains(&why), "{script}: {log}");
            let aside = home.join("set-aside");
            let moved: Vec<_> = std::fs::read_dir(&aside)
                .unwrap_or_else(|e| panic!("{script}: {e}"))
                .flatten()
                .map(|entry| entry.path())
                .collect();
            for folder in [&aside, &moved[0]] {
                let meta = std::fs::symlink_metadata(folder).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(meta.permissions().mode() & 0o777, 0o700, "{}", folder.display());
            }
            assert!(
                moved.len() == 1 && why.contains(&moved[0].display().to_string()),
                "{why}"
            );
            for (clone, name) in clones.iter().zip(["cut", "beside"]) {
                assert!(!clone.exists(), "{script}: {name}");
                let kept = moved[0].join(name);
                assert_eq!(
                    std::fs::read_to_string(kept.join("work.txt")).unwrap_or_default(),
                    "work\n",
                    "{script}: {name}"
                );
                let meta = std::fs::symlink_metadata(kept).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(meta.uid(), me, "{script}: {name}");
            }
            assert_eq!(std::fs::read_to_string(&own).unwrap_or_default(), text, "{script}");
            for file in [outside.to_path_buf(), outside.join("kept.txt")] {
                let meta = std::fs::symlink_metadata(file).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(meta.uid(), 0, "{script}");
            }
            remove(&aside).unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(used.is_empty(), "not moved aside: {used:#?}");

        // One that an earlier try moved, or the script: the others do not go on without it.
        let clones = [home.join("cut"), home.join("moved")];
        let made = process::command("git")
            .args(["init", "--quiet"])
            .arg(&clones[0])
            .status()
            .is_ok_and(|status| status.success());
        assert!(made, "git init");
        cut_off(home, &clones[0], path, "true");
        let taken = take_back_after_cut_setup(&clones, home, path);
        assert!(matches!(taken, Ok(TakenBack::SetAside(_))), "{taken:?}");
        assert!(!clones[0].exists());
    }
}
