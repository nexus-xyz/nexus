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
}

/// The home folder is on FUSE at first and changes while the host brings in what the script made. All of it arrives, in
/// both places, whenever that is. Needs `bindfs`, which the Linux job installs; elsewhere the test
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
    for moment in [
        "never",
        "after the check",
        "while it runs",
        "before the move",
        "after it was opened",
    ] {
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
        let copies = Copies::make(&home, "r1", &[&web], How::Below(outside.path()), &path());
        let copies = copies.unwrap_or_else(|e| panic!("{moment}: {e}"));
        change("after the check");
        let repo = &copies.repos[0];
        crate::setup_user::can_mount(
            &[crate::setup_user::Mount {
                copy: repo.copy.clone(),
                clone: repo.clone.clone(),
                layer: true,
                below: repo.below.clone(),
            }],
            false,
        )
        .unwrap_or_else(|e| panic!("{moment}: {e}"));
        change("while it runs");
        let made = repo.written().join("node_modules/dep");
        std::fs::create_dir_all(&made).unwrap_or_else(|e| panic!("{e}"));
        for at in 0..300 {
            std::fs::write(made.join(at.to_string()), "x").unwrap_or_else(|e| panic!("{e}"));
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
            assert!(changes.left.is_empty(), "{moment}: {:?}", changes.left);
        }
        let arrived = |home: &Path| std::fs::read_dir(home.join("web/node_modules/dep")).map(|files| files.count());
        assert_eq!(arrived(&home).ok(), Some(300), "{moment}");
        if moment != "never" {
            assert_eq!(arrived(&retired).ok(), Some(300), "{moment}");
        }
    }
}
