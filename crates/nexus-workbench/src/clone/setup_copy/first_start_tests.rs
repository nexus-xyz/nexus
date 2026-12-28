use super::*;
use crate::setup_user::tests::{can_sudo, ensure_for_tests};

fn path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

fn run(program: &str, args: &[&std::ffi::OsStr]) {
    let out = process::command(program)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

macro_rules! run {
    ($program:literal $(, $arg:expr)*) => { run($program, &[$(std::ffi::OsStr::new(&$arg)),*]) };
}

/// Ends the mount at a folder with the test.
struct Shown(PathBuf);

impl Drop for Shown {
    fn drop(&mut self) {
        let _ = process::command("sudo")
            .args(["-n", "umount", "-l"])
            .arg(&self.0)
            .output();
    }
}

/// The home folder `top/user` and its clone `web`.
fn homes(top: &Path) -> (PathBuf, PathBuf) {
    let home = top.join("user");
    let web = home.join("web");
    std::fs::create_dir_all(web.join("src")).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(web.join("src/main.txt"), "main\n".repeat(4000)).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(web.join(".gitignore"), "node_modules/\n").unwrap_or_else(|e| panic!("{e}"));
    run!("git", "init", "-q", &web);
    run!("git", "-C", &web, "add", "-A");
    run!(
        "git",
        "-C",
        &web,
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-qm",
        "x"
    );
    (home, web)
}

/// A clone gets a layer below the home folder only when all of it is the same there.
#[test]
fn a_clone_that_differs_below_is_never_read_there() {
    if !can_sudo() {
        return;
    }
    let top = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let (home, web) = homes(top.path());
    let (shown, empty) = (top.path().join("shown"), top.path().join("empty"));
    std::fs::create_dir(&empty).unwrap_or_else(|e| panic!("{e}"));
    // Names that a line of the listing could cut in two.
    std::fs::create_dir_all(web.join("odd\tone\n/empty")).unwrap_or_else(|e| panic!("{e}"));
    std::os::unix::fs::symlink("no\twhere//else", web.join("a link")).unwrap_or_else(|e| panic!("{e}"));
    let kept = top.path().join("kept");
    run!("cp", "-a", &home, &shown);
    run!("cp", "-a", &home, &kept);
    run!("sudo", "-n", "mount", "--bind", &shown, &home);
    let _shown = Shown(home.clone());
    let same = || Below::same(&home, &web, &empty);
    let (_, held) = same().unwrap_or_else(|e| panic!("{e}"));
    let all = Root::open(&web).and_then(|web| web.all());
    assert_eq!(held, all.unwrap_or_else(|e| panic!("{e}")));
    assert_eq!(held.get(Path::new("odd\tone\n")), Some(&true));

    let file = web.join("src/main.txt");
    let (index, head) = (web.join(".git/index"), web.join(".git/HEAD"));
    // Each is changed in what people see, and put back.
    let changes: [(&str, &dyn Fn()); 8] = [
        ("a new file", &|| {
            std::fs::write(web.join("new"), "").unwrap_or_else(|e| panic!("{e}"))
        }),
        ("a file less", &|| {
            std::fs::remove_file(&file).unwrap_or_else(|e| panic!("{e}"))
        }),
        ("an empty folder", &|| {
            std::fs::create_dir(web.join("dir")).unwrap_or_else(|e| panic!("{e}"))
        }),
        ("its size", &|| {
            std::fs::write(&file, "main").unwrap_or_else(|e| panic!("{e}"))
        }),
        ("its time", &|| run!("touch", "-d", "2001-01-01", &file)),
        ("its rights", &|| run!("chmod", "755", &file)),
        ("the commit", &|| {
            run!(
                "sh",
                "-c",
                "t=$(stat -c %y \"$1\"); tr a-z b-za < \"$1\" > \"$1.x\" && cat \"$1.x\" > \"$1\"; rm \"$1.x\"; touch -d \"$t\" \"$1\"",
                "sh",
                &head
            )
        }),
        ("the index", &|| {
            run!(
                "sh",
                "-c",
                "t=$(stat -c %y \"$1\"); printf x | dd of=\"$1\" bs=1 seek=40 conv=notrunc 2>/dev/null; touch -d \"$t\" \"$1\"",
                "sh",
                &index
            )
        }),
    ];
    for (what, change) in changes {
        change();
        assert!(same().is_err(), "{what} was not seen");
        run!("rm", "-rf", &web);
        run!("cp", "-a", kept.join("web"), &web);
        same().unwrap_or_else(|e| panic!("after {what}: {e}"));
    }
    // A file whose content is not on the disk below yet, with the right size and time.
    run!("sudo", "-n", "umount", &home);
    run!(
        "sh",
        "-c",
        "t=$(stat -c %y \"$1\"); s=$(stat -c %s \"$1\"); truncate -s 0 \"$1\"; truncate -s $s \"$1\"; touch -d \"$t\" \"$1\"",
        "sh",
        &file
    );
    run!("sudo", "-n", "mount", "--bind", &shown, &home);
    let why = same().err().unwrap_or_default();
    assert!(why.contains("not all there"), "{why}");
    // A run beside an agent gets no copy from there either, and nothing of it stays.
    let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let made = Copies::make(&home, "r1", &[&web], How::CopyBelow(outside.path()), &path());
    let why = made.err().map(|error| error.to_string()).unwrap_or_default();
    assert!(why.contains("not all there"), "{why}");
    assert_eq!(
        std::fs::read_dir(outside.path()).map(|entries| entries.count()).ok(),
        Some(0)
    );
}

/// A copy that does not fit on the disk outside the home folder is not begun.
#[test]
fn a_disk_with_no_room_gets_no_copy() {
    if !can_sudo() {
        return;
    }
    let top = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let (home, web) = homes(top.path());
    let small = top.path().join("small");
    std::fs::create_dir(&small).unwrap_or_else(|e| panic!("{e}"));
    run!(
        "sudo",
        "-n",
        "mount",
        "-t",
        "tmpfs",
        "-o",
        "size=64m,mode=1777",
        "tmpfs",
        &small
    );
    let _small = Shown(small.clone());
    let made = Copies::make(&home, "r1", &[&web], How::CopyBelow(&small), &path());
    let why = made.err().map(|error| error.to_string()).unwrap_or_default();
    assert_eq!(why, "the disk has no room for a copy");
    assert_eq!(std::fs::read_dir(&small).map(|entries| entries.count()).ok(), Some(0));
}

/// Stops the `cp` that writes in `outside`, does `change`, and lets it go on.
fn in_the_middle_of_the_copy(outside: &Path, change: impl FnOnce()) {
    use nix::sys::signal::{Signal, kill};
    use std::os::unix::ffi::OsStrExt;
    let outside = outside.as_os_str().as_bytes();
    let copies = |process: &Path| {
        std::fs::read(process.join("cmdline"))
            .is_ok_and(|line| line.starts_with(b"cp\0") && line.windows(outside.len()).any(|part| part == outside))
    };
    let began = std::time::Instant::now();
    let id: i32 = loop {
        let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
        let mut found = all.filter(|entry| copies(&entry.path()));
        if let Some(entry) = found.next() {
            break entry
                .file_name()
                .to_string_lossy()
                .parse()
                .unwrap_or_else(|e| panic!("{e}"));
        }
        assert!(began.elapsed().as_secs() < 60, "no copy began");
    };
    let copy = nix::unistd::Pid::from_raw(id);
    kill(copy, Signal::SIGSTOP).unwrap_or_else(|e| panic!("the copy ended too early: {e}"));
    change();
    // `sudo` stops itself with the program it runs, and only root may wake it.
    let mut above = id.to_string();
    let mut all = Vec::new();
    while above != std::process::id().to_string() && above != "1" {
        let status = std::fs::read_to_string(format!("/proc/{above}/status")).unwrap_or_else(|e| panic!("{e}"));
        let parent = status.lines().find_map(|line| line.strip_prefix("PPid:"));
        all.push(std::mem::replace(&mut above, parent.unwrap_or("1").trim().to_string()));
    }
    let mut args: Vec<&std::ffi::OsStr> = ["-n", "kill", "-CONT"].map(AsRef::as_ref).to_vec();
    args.extend(all.iter().map(std::ffi::OsStr::new));
    run("sudo", &args);
}

/// The home folder is on FUSE at first and changes while the host brings in what the script made. All of it arrives, in
/// both places, whenever that is, with a layer and with the whole copy of a run beside an agent. That copy is the clone as
/// it was before the agent began, and what the agent wrote stays. Needs `bindfs`, which the Linux job installs; elsewhere the test
/// says so and passes without it.
#[test]
fn a_home_folder_that_changes_loses_nothing() {
    let has = process::command("bindfs")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success());
    if !has || !can_sudo() {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none(), "the runner has no bindfs");
        eprintln!("skipped: no bindfs");
        return;
    }
    ensure_for_tests();
    let moments = [
        "never",
        "in the middle of the copy",
        "after the check",
        "while it runs",
        "before the move",
        "after it was opened",
    ];
    for (moment, whole) in moments.iter().flat_map(|moment| [(*moment, false), (*moment, true)]) {
        // A layer copies nothing.
        if moment == "in the middle of the copy" && !whole {
            continue;
        }
        let top = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        run!("chmod", "755", top.path());
        let home = top.path().join("user");
        let retired = top.path().join("retired");
        std::fs::create_dir_all(&home).unwrap_or_else(|e| panic!("{e}"));
        std::fs::create_dir_all(&retired).unwrap_or_else(|e| panic!("{e}"));
        // Moving a mount needs a parent that is not shared.
        run!("sudo", "-n", "mount", "--bind", top.path(), top.path());
        let _top = Shown(top.path().to_path_buf());
        run!("sudo", "-n", "mount", "--make-private", top.path());
        run!("sudo", "-n", "bindfs", "-o", "allow_other,nonempty", &home, &home);
        let _home = Shown(home.clone());
        let _retired = Shown(retired.clone());
        let change = |now: &str| {
            if now == moment {
                run!("sudo", "-n", "mount", "--move", &home, &retired);
            }
        };
        // The clone is made through FUSE.
        let (_, web) = homes(top.path());
        if moment == "in the middle of the copy" {
            for at in 0..6000 {
                std::fs::write(web.join(format!("src/{at}")), "x").unwrap_or_else(|e| panic!("{e}"));
            }
        }
        let how = if whole {
            How::CopyBelow(outside.path())
        } else {
            How::Below(outside.path())
        };
        let copies = std::thread::scope(|scope| {
            if moment == "in the middle of the copy" {
                scope.spawn(|| in_the_middle_of_the_copy(outside.path(), || change(moment)));
            }
            Copies::make(&home, "r1", &[&web], how, &path())
        });
        let copies = copies.unwrap_or_else(|e| panic!("{moment}: {e}"));
        if whole {
            // The agent's first edits.
            std::fs::write(web.join("src/main.txt"), "the agent's\n").unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(web.join("made.txt"), "the agent's\n").unwrap_or_else(|e| panic!("{e}"));
        }
        change("after the check");
        let repo = &copies.repos[0];
        crate::setup_user::can_mount(
            &[crate::setup_user::Mount {
                copy: repo.copy.clone(),
                clone: repo.clone.clone(),
                layer: repo.layer,
                below: repo.below.clone(),
            }],
            whole,
        )
        .unwrap_or_else(|e| panic!("{moment}: {e}"));
        change("while it runs");
        let made = repo.written().join("node_modules/dep");
        std::fs::create_dir_all(&made).unwrap_or_else(|e| panic!("{e}"));
        for at in 0..300 {
            std::fs::write(made.join(at.to_string()), "x").unwrap_or_else(|e| panic!("{e}"));
        }
        if whole {
            let copied = |name: &str| std::fs::read_to_string(repo.copy.join(name)).ok();
            assert_eq!(copied("src/main.txt"), Some("main\n".repeat(4000)), "{moment}");
            assert_eq!(copied("made.txt"), None, "{moment}");
            std::fs::write(repo.copy.join("made.txt"), "the script's\n").unwrap_or_else(|e| panic!("{e}"));
            if moment == "in the middle of the copy" {
                let files = std::fs::read_dir(repo.copy.join("src")).map(|files| files.count());
                assert_eq!(files.ok(), Some(6001));
            }
        }
        change("before the move");
        if moment == "after it was opened" {
            let mut staged = Staged::bring(
                &Root::open(&repo.written()).unwrap_or_else(|e| panic!("{e}")),
                &copies.stage.join("web.in"),
                &[Path::new("node_modules")],
            )
            .unwrap_or_else(|e| panic!("{e}"));
            change(moment);
            let clone = staged.beside(&web).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(clone.disk().ok(), staged.root.disk().ok());
            let moved = clone.take(&staged.root, Path::new("node_modules"));
            assert_eq!(moved.unwrap_or_else(|e| panic!("{e}")), Moved::Done);
        } else {
            let changes = copies.deliver(&path(), &Secrets::default());
            let left: &[&str] = if whole {
                &["web/made.txt: not moved, the folder already has one"]
            } else {
                &[]
            };
            assert_eq!(changes.left, left, "{moment}");
        }
        if whole {
            for file in ["src/main.txt", "made.txt"] {
                let kept = std::fs::read_to_string(web.join(file));
                assert_eq!(kept.ok().as_deref(), Some("the agent's\n"), "{moment}: {file}");
            }
        }
        let arrived = |home: &Path| std::fs::read_dir(home.join("web/node_modules/dep")).map(|files| files.count());
        assert_eq!(arrived(&home).ok(), Some(300), "{moment}");
        if moment != "never" {
            assert_eq!(arrived(&retired).ok(), Some(300), "{moment}");
        }
    }
}
