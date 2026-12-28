use std::os::unix::fs::PermissionsExt;

use super::*;

/// This file is four modules of `setup_copy.rs`.
fn layers() -> bool {
    !module_path!().contains("::copied") && crate::setup_user::tests::can_sudo()
}

fn write(path: &Path, text: &str) {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).unwrap_or_else(|e| panic!("{e}"));
    }
    std::fs::write(path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

fn path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn git(repo: &Path, args: &[&str]) -> String {
    let out = process::command("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A home with a clone `web` that ignores `node_modules` and tracks `lock.txt`, and `dist`, a link out of the clone.
struct Rig {
    home: tempfile::TempDir,
    /// Where the layers of a home folder on FUSE are kept.
    outside: tempfile::TempDir,
    web: PathBuf,
}

impl Rig {
    fn new() -> Rig {
        let home = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let web = home.path().join("web");
        write(&web.join(".gitignore"), "node_modules/\n*.env\n");
        write(&web.join("lock.txt"), "v1\n");
        write(&web.join("src/main.txt"), "main\n");
        std::fs::create_dir_all(home.path().join("outside")).unwrap_or_else(|e| panic!("{e}"));
        std::os::unix::fs::symlink("../outside", web.join("dist")).unwrap_or_else(|e| panic!("{e}"));
        git(&web, &["init", "-q"]);
        git(&web, &["add", "-A"]);
        git(&web, &["commit", "-qm", "x"]);
        let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        Rig { home, outside, web }
    }

    fn copies(&self, id: &str) -> Copies {
        let how = match layers() {
            false if module_path!().ends_with("::copied_below") && crate::setup_user::tests::can_sudo() => {
                How::CopyBelow(self.outside.path())
            }
            false => How::Copy,
            true if module_path!().ends_with("::below") => How::Below(self.outside.path()),
            true => How::Layer,
        };
        Copies::make(self.home.path(), id, &[&self.web], how, &path()).unwrap_or_else(|e| panic!("{e}"))
    }

    /// One run: `script` changes the copy, `agent` the clone meanwhile. The rest is what a machine does.
    fn run(&self, id: &str, script: impl FnOnce(&Path), agent: impl FnOnce(&Path)) -> Changes {
        let copies = self.copies(id);
        works(&copies, script);
        agent(&self.web);
        let secrets = Secrets::new([("TOKEN".to_string(), "project-secret-value".to_string())]);
        copies.deliver(&path(), &secrets)
    }
}

/// `script` changes the copy. A layer is mounted for it, as the host's user sees it.
fn works(copies: &Copies, script: impl FnOnce(&Path)) {
    let repo = &copies.repos[0];
    let layer = Layer::at(&repo.copy);
    if repo.layer {
        layer.show().unwrap_or_else(|e| panic!("{e}"));
    }
    script(&repo.copy);
    layer.hide().unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn what_the_script_makes_reaches_the_clone_and_its_edits_wait_as_a_patch() {
    let rig = Rig::new();
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("node_modules/dep/index.js"), "x");
            write(&copy.join("local.env"), "A=1");
            write(&copy.join("src/generated/schema.txt"), "new");
            write(&copy.join("lock.txt"), "v2 project-secret-value\n");
        },
        |clone| write(&clone.join("src/main.txt"), "the agent's\n"),
    );
    assert_eq!(read(&rig.web.join("node_modules/dep/index.js")), "x");
    assert_eq!(read(&rig.web.join("local.env")), "A=1");
    assert_eq!(read(&rig.web.join("src/generated/schema.txt")), "new");
    assert_eq!(read(&rig.web.join("lock.txt")), "v1\n");
    assert_eq!(read(&rig.web.join("src/main.txt")), "the agent's\n");
    assert_eq!(
        changes.files,
        ["web/lock.txt"],
        "the agent's own edit is not the script's"
    );
    assert!(changes.diff.contains("+v2 [secret]"), "{}", changes.diff);
    // The one command that takes the edit over does, beside the agent's.
    let ok = process::command("sh")
        .args(["-c", &changes.apply.join("\n")])
        .status()
        .is_ok_and(|status| status.success());
    assert!(ok, "{:?}", changes.apply);
    assert_eq!(read(&rig.web.join("lock.txt")), "v2 project-secret-value\n");
    assert_eq!(read(&rig.web.join("src/main.txt")), "the agent's\n");
}

#[test]
fn nothing_the_agent_has_is_replaced() {
    let rig = Rig::new();
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("node_modules/dep/index.js"), "the script's");
            write(&copy.join("notes.txt"), "the script's");
            write(&copy.join("docs/a.txt"), "the script's");
            write(&copy.join("docs/b.txt"), "the script's");
        },
        |clone| {
            write(&clone.join("node_modules/other/index.js"), "the agent's");
            write(&clone.join("notes.txt"), "the agent's");
            write(&clone.join("docs/a.txt"), "the agent's");
        },
    );
    // Two installs are never mixed.
    assert!(!rig.web.join("node_modules/dep").exists());
    assert_eq!(read(&rig.web.join("node_modules/other/index.js")), "the agent's");
    assert_eq!(read(&rig.web.join("notes.txt")), "the agent's");
    assert_eq!(read(&rig.web.join("docs/a.txt")), "the agent's");
    assert_eq!(read(&rig.web.join("docs/b.txt")), "the script's");
    assert_eq!(changes.left.len(), 3, "{:?}", changes.left);
}

#[test]
fn nothing_of_git_and_nothing_through_a_link_is_moved() {
    let rig = Rig::new();
    let ran = rig.home.path().join("planted");
    let changes = rig.run(
        "r1",
        |copy| {
            let plant = format!("touch '{}'", ran.display());
            git(copy, &["config", "core.fsmonitor", &plant]);
            write(&copy.join(".git/hooks/post-commit"), "#!/bin/sh\n");
            write(&copy.join("node_modules/dep/.git/config"), "[core]\n");
            write(&copy.join("node_modules/dep/index.js"), "x");
            // The clone's `dist` leads out of it; the copy has a real folder there.
            std::fs::remove_file(copy.join("dist")).unwrap_or_else(|e| panic!("{e}"));
            write(&copy.join("dist/out.txt"), "x");
            // A link of the script's own arrives as a link.
            std::os::unix::fs::symlink("/usr/bin/env", copy.join("tool")).unwrap_or_else(|e| panic!("{e}"));
        },
        |_| {},
    );
    let config = read(&rig.web.join(".git/config"));
    assert!(!config.contains("fsmonitor"), "{config}");
    assert!(!rig.web.join(".git/hooks/post-commit").exists());
    assert!(rig.web.join("node_modules/dep/index.js").exists());
    assert!(!rig.web.join("node_modules/dep/.git").exists());
    assert!(!rig.home.path().join("outside/out.txt").exists());
    assert_eq!(
        std::fs::read_link(rig.web.join("tool")).ok(),
        Some(PathBuf::from("/usr/bin/env"))
    );
    assert!(!ran.exists(), "git ran what the script planted");
    assert!(
        changes.left.iter().any(|left| left.contains("dist/out.txt")),
        "{:?}",
        changes.left
    );
    assert!(
        changes.left.iter().any(|left| left.contains("hooks")),
        "{:?}",
        changes.left
    );
}

/// A folder's own time says nothing about a change deeper inside.
#[test]
fn a_run_again_replaces_nothing_that_somebody_worked_in() {
    let rig = Rig::new();
    let install = |text: &'static str| {
        move |copy: &Path| {
            let _ = std::fs::remove_dir_all(copy.join("node_modules"));
            write(&copy.join("node_modules/dep/index.js"), text);
            write(&copy.join("made.txt"), text);
            write(&copy.join("more.txt"), text);
        }
    };
    rig.run("r1", install("first"), |_| {});
    write(&rig.web.join("node_modules/dep/index.js"), "patched");
    write(&rig.web.join("node_modules/dep/added.js"), "added");
    std::fs::remove_file(rig.web.join("more.txt")).unwrap_or_else(|e| panic!("{e}"));
    let changes = rig.run("r2", install("second"), |_| {});
    assert_eq!(read(&rig.web.join("node_modules/dep/index.js")), "patched");
    assert_eq!(read(&rig.web.join("node_modules/dep/added.js")), "added");
    assert_eq!(read(&rig.web.join("made.txt")), "first");
    assert_eq!(read(&rig.web.join("more.txt")), "second");
    assert_eq!(changes.left.len(), 2, "{:?}", changes.left);
}

/// The agent makes the same files while they are moved: each keeps what the agent wrote.
#[test]
fn a_file_made_during_the_move_stays() {
    const FILES: usize = 3000;
    let rig = Rig::new();
    let file = |folder: &Path, at: usize| folder.join(format!("f{at:04}.txt"));
    let copies = rig.copies("r1");
    works(&copies, |copy| {
        for at in 0..FILES {
            write(&file(copy, at), "the script's");
        }
    });
    let made = std::thread::scope(|scope| {
        let agent = scope.spawn(|| {
            // Backwards and forwards, so the two meet.
            let mut made = HashSet::new();
            for at in (0..FILES).rev().chain(0..FILES) {
                let new = std::fs::File::create_new(file(&rig.web, at));
                if new.is_ok_and(|mut file| std::io::Write::write_all(&mut file, b"the agent's").is_ok()) {
                    made.insert(at);
                }
            }
            made
        });
        copies.deliver(&path(), &Secrets::default());
        agent.join().unwrap_or_default()
    });
    for at in 0..FILES {
        let expected = if made.contains(&at) {
            "the agent's"
        } else {
            "the script's"
        };
        assert_eq!(read(&file(&rig.web, at)), expected, "file {at}");
    }
}

/// The index names `x/host`, and the script makes `x` a link to a folder of the host's.
#[test]
fn a_link_in_the_copy_never_leads_the_move_to_another_folder() {
    let rig = Rig::new();
    let host = rig.home.path().join(".nexus/host");
    write(&host.join("token"), "secret");
    write(&host.join(".git"), "kept");
    let commit = git(&rig.web, &["rev-parse", "HEAD"]);
    let entry = format!("160000,{},x/host", commit.trim());
    git(&rig.web, &["update-index", "--add", "--cacheinfo", &entry]);
    let link = |copy: &Path| {
        let _ = std::fs::remove_dir_all(copy.join("x"));
        std::os::unix::fs::symlink(rig.home.path().join(".nexus"), copy.join("x")).unwrap_or_else(|e| panic!("{e}"));
    };
    rig.run("r1", link, |_| {});
    assert_eq!(read(&host.join("token")), "secret");
    assert_eq!(read(&host.join(".git")), "kept");
    // The link itself is a new file like any other.
    assert!(rig.web.join("x").is_symlink());
}

/// Opening a pipe waits for a writer that never comes.
#[test]
fn a_pipe_or_a_socket_in_the_copy_holds_nothing_up() {
    let rig = Rig::new();
    let (done, ended) = std::sync::mpsc::channel();
    let web = rig.web.clone();
    std::thread::spawn(move || {
        let changes = rig.run(
            "r1",
            |copy| {
                for name in [".git/config", ".gitignore", ".gitattributes", "node_modules/pipe"] {
                    let path = copy.join(name);
                    let _ = std::fs::remove_file(&path);
                    std::fs::create_dir_all(path.parent().unwrap_or(copy)).unwrap_or_else(|e| panic!("{e}"));
                    let made = process::command("mkfifo").arg(&path).status();
                    assert!(made.is_ok_and(|status| status.success()));
                }
                let _ = std::os::unix::net::UnixListener::bind(copy.join("socket"));
                write(&copy.join("made.txt"), "x");
            },
            |_| {},
        );
        let _ = done.send((changes, rig));
    });
    let (changes, _rig) = ended
        .recv_timeout(std::time::Duration::from_secs(30))
        .unwrap_or_else(|_| panic!("the move hangs"));
    assert_eq!(read(&web.join("made.txt")), "x");
    assert!(!web.join("socket").exists() && !web.join("node_modules/pipe").exists());
    assert!(
        changes.left.iter().any(|left| left.contains("settings")),
        "{:?}",
        changes.left
    );
}

#[test]
fn one_bad_folder_does_not_stop_the_rest() {
    let rig = Rig::new();
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("node_modules/locked/index.js"), "x");
            let locked = std::fs::Permissions::from_mode(0o000);
            std::fs::set_permissions(copy.join("node_modules/locked"), locked).unwrap_or_else(|e| panic!("{e}"));
            // Longer than any path the system takes.
            let name = "d".repeat(200);
            let mut folder = rustix::fs::open(copy, rustix::fs::OFlags::RDONLY, rustix::fs::Mode::empty())
                .unwrap_or_else(|e| panic!("{e}"));
            for at in 0..30 {
                let name = if at == 0 { "deep" } else { name.as_str() };
                rustix::fs::mkdirat(&folder, name, rustix::fs::Mode::RWXU).unwrap_or_else(|e| panic!("{e}"));
                folder = rustix::fs::openat(&folder, name, rustix::fs::OFlags::RDONLY, rustix::fs::Mode::empty())
                    .unwrap_or_else(|e| panic!("{e}"));
            }
            rustix::fs::symlinkat("x", &folder, "last").unwrap_or_else(|e| panic!("{e}"));
            write(&copy.join("deep/file.txt"), "x");
            write(&copy.join("made.txt"), "x");
            write(&copy.join("lock.txt"), "v2\n");
        },
        |_| {},
    );
    assert_eq!(read(&rig.web.join("node_modules/locked/index.js")), "x");
    assert_eq!(read(&rig.web.join("made.txt")), "x");
    assert_eq!(changes.files, ["web/lock.txt"], "{:?}", changes.left);
}

#[test]
fn an_empty_folder_arrives_but_never_in_a_folder_that_stays_out() {
    let rig = Rig::new();
    rig.run(
        "r1",
        |copy| {
            for folder in ["var/log", "node_modules/empty", "dist-real"] {
                std::fs::create_dir_all(copy.join(folder)).unwrap_or_else(|e| panic!("{e}"));
            }
            write(&copy.join("node_modules/dep/index.js"), "x");
        },
        |clone| write(&clone.join("node_modules/other/index.js"), "the agent's"),
    );
    assert!(rig.web.join("var/log").is_dir() && rig.web.join("dist-real").is_dir());
    assert!(!rig.web.join("node_modules/empty").exists());
}

/// git sees no difference between a large file and its pointer.
#[test]
fn large_files_the_script_fetched_are_told() {
    let rig = Rig::new();
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 7\n";
    let clean = format!("cat >/dev/null; printf '%s' '{pointer}'");
    git(&rig.web, &["config", "filter.lfs.clean", &clean]);
    write(&rig.web.join(".gitattributes"), "*.bin filter=lfs\n");
    write(&rig.web.join("model.bin"), pointer);
    write(&rig.web.join("other.bin"), pointer);
    git(&rig.web, &["add", "-A"]);
    git(&rig.web, &["commit", "-qm", "large"]);
    let changes = rig.run("r1", |copy| write(&copy.join("model.bin"), "content"), |_| {});
    assert_eq!(read(&rig.web.join("model.bin")), pointer);
    assert_eq!(changes.fetch, [format!("git -C {} lfs pull", rig.web.display())]);
    assert!(changes.files.is_empty(), "{:?}", changes.files);
    assert!(rig.run("r2", |_| {}, |_| {}).is_empty());
}

#[test]
fn commits_and_tags_the_script_made_are_told() {
    let rig = Rig::new();
    let changes = rig.run(
        "r1",
        |copy| {
            git(copy, &["tag", "v1"]);
        },
        |clone| {
            git(clone, &["branch", "the-agents"]);
        },
    );
    assert_eq!(changes.left.len(), 1, "{:?}", changes.left);
    assert!(changes.left[0].contains("tags"), "{:?}", changes.left);
    assert_eq!(git(&rig.web, &["tag"]), "");
}

/// A list that lets user 1 write stays when the owner changes.
#[test]
fn no_access_list_arrives() {
    const LISTS: [&str; 2] = ["system.posix_acl_access", "system.posix_acl_default"];
    let entry = |tag: u16, permissions: u16, id: u32| {
        let mut bytes = tag.to_le_bytes().to_vec();
        bytes.extend(permissions.to_le_bytes());
        bytes.extend(id.to_le_bytes());
        bytes
    };
    let mut list = 2u32.to_le_bytes().to_vec();
    for (tag, permissions, id) in [
        (1, 7, u32::MAX),
        (2, 7, 1),
        (4, 5, u32::MAX),
        (16, 7, u32::MAX),
        (32, 5, u32::MAX),
    ] {
        list.extend(entry(tag, permissions, id));
    }
    let rig = Rig::new();
    rig.run(
        "r1",
        |copy| {
            write(&copy.join("node_modules/dep/index.js"), "x");
            let set = |name: &str, kind: &str| {
                rustix::fs::setxattr(copy.join(name), kind, &list, rustix::fs::XattrFlags::empty())
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            };
            for kind in LISTS {
                set("node_modules", kind);
                set("node_modules/dep", kind);
            }
            set("node_modules/dep/index.js", LISTS[0]);
        },
        |_| {},
    );
    for name in ["node_modules", "node_modules/dep", "node_modules/dep/index.js"] {
        for kind in LISTS {
            let left = rustix::fs::getxattr(rig.web.join(name), kind, &mut [0u8; 0]);
            assert_eq!(left.err(), Some(rustix::io::Errno::NODATA), "{name} {kind}");
        }
    }
}

#[test]
fn a_copy_leaves_room_for_what_the_script_installs() {
    assert!(fits(1 << 30, 7 << 30));
    assert!(!fits(3 << 30, 7 << 30));
}

#[test]
fn a_submodule_the_script_filled_arrives_without_its_git_folder() {
    let rig = Rig::new();
    let commit = git(&rig.web, &["rev-parse", "HEAD"]);
    let entry = format!("160000,{},vendor/lib", commit.trim());
    git(&rig.web, &["update-index", "--add", "--cacheinfo", &entry]);
    std::fs::create_dir_all(rig.web.join("vendor/lib")).unwrap_or_else(|e| panic!("{e}"));
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("vendor/lib/lib.txt"), "x");
            write(&copy.join("vendor/lib/.git"), "gitdir: ../../.git/modules/lib\n");
        },
        |_| {},
    );
    assert_eq!(read(&rig.web.join("vendor/lib/lib.txt")), "x");
    assert!(!rig.web.join("vendor/lib/.git").exists());
    assert!(
        changes.left.iter().any(|left| left.contains("submodule")),
        "{:?}",
        changes.left
    );
}

/// A Go or Nix cache makes its folders read-only.
#[test]
fn a_folder_nobody_may_write_in_is_moved_and_keeps_its_mode() {
    let rig = Rig::new();
    let closed = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap_or_else(|e| panic!("{e}"));
    };
    rig.run(
        "r1",
        |copy| {
            write(&copy.join("node_modules/dep/index.js"), "x");
            closed(&copy.join("node_modules/dep"), 0o555);
            closed(&copy.join("node_modules"), 0o555);
        },
        |_| {},
    );
    let made = rig.web.join("node_modules");
    assert_eq!(read(&made.join("dep/index.js")), "x");
    assert_eq!(
        std::fs::metadata(&made).map(|m| m.permissions().mode() & 0o777).ok(),
        Some(0o555)
    );
    closed(&made, 0o755);
    closed(&made.join("dep"), 0o755);
}

/// Settings of the clone, also ones the agent adds while the script runs, name a program that would be the script's.
#[test]
fn the_move_starts_no_program_that_a_setting_names() {
    let rig = Rig::new();
    let ran = rig.home.path().join("ran");
    let program = format!("#!/bin/sh\ntouch '{}'\ncat\n", ran.display());
    write(&rig.web.join(".gitattributes"), "*.txt filter=own diff=own\n");
    git(&rig.web, &["add", "-A"]);
    git(&rig.web, &["commit", "-qm", "attributes"]);
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("tool"), &program);
            let all = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(copy.join("tool"), all).unwrap_or_else(|e| panic!("{e}"));
            write(&copy.join("lock.txt"), "v2\n");
        },
        |clone| {
            for key in [
                "filter.own.clean",
                "filter.own.process",
                "diff.own.textconv",
                "diff.own.command",
            ] {
                git(clone, &["config", key, "./tool"]);
            }
        },
    );
    assert!(!ran.exists(), "git started it");
    assert_eq!(changes.files, ["web/lock.txt"]);
    assert!(changes.diff.contains("+v2"), "{}", changes.diff);
}

/// A filter's files are on the disk as the filter made them. They count only when the script changed them.
#[test]
fn a_file_that_differed_before_the_run_is_not_the_scripts() {
    let rig = Rig::new();
    write(&rig.web.join("src/main.txt"), "the person's\n");
    write(&rig.web.join("lock.txt"), "the person's\n");
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("src/main.txt"), "the person's\n");
            write(&copy.join("lock.txt"), "the script's\n");
        },
        |clone| write(&clone.join("src/main.txt"), "the person's, later\n"),
    );
    assert_eq!(changes.files, ["web/lock.txt"]);
}

#[test]
fn what_was_removed_while_the_script_ran_does_not_come_back() {
    let rig = Rig::new();
    for file in ["node_modules/dep/index.js", "notes.txt", "drafts/a.txt", "local.env"] {
        write(&rig.web.join(file), "from before");
    }
    std::fs::create_dir_all(rig.web.join("var/log")).unwrap_or_else(|e| panic!("{e}"));
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("node_modules/dep/index.js"), "the script's");
            write(&copy.join("made.txt"), "the script's");
        },
        |clone| {
            for folder in ["node_modules/dep", "drafts", "var"] {
                std::fs::remove_dir_all(clone.join(folder)).unwrap_or_else(|e| panic!("{e}"));
            }
            for file in ["notes.txt", "local.env"] {
                std::fs::remove_file(clone.join(file)).unwrap_or_else(|e| panic!("{e}"));
            }
        },
    );
    for gone in ["node_modules/dep", "notes.txt", "drafts", "local.env", "var"] {
        assert!(!rig.web.join(gone).exists(), "{gone} came back");
    }
    assert_eq!(read(&rig.web.join("made.txt")), "the script's");
    // Of a layer, only what the script changed there is told.
    let told = if layers() { 1 } else { 5 };
    assert_eq!(changes.left.len(), told, "{:?}", changes.left);
    assert!(
        changes.left.iter().all(|left| left.contains("removed")),
        "{:?}",
        changes.left
    );
}

/// A run changes nothing that is in the clone, whatever it does there.
#[test]
fn what_the_script_removes_or_renames_stays_in_the_clone_and_waits_as_a_patch() {
    let rig = Rig::new();
    write(&rig.web.join("node_modules/old/index.js"), "old");
    let changes = rig.run(
        "r1",
        |copy| {
            std::fs::remove_file(copy.join("lock.txt")).unwrap_or_else(|e| panic!("{e}"));
            write(&copy.join("src2/main.txt"), "main\n");
            std::fs::remove_dir_all(copy.join("src")).unwrap_or_else(|e| panic!("{e}"));
            write(&copy.join("src/other.txt"), "other");
            write(&copy.join("node_modules/new/index.js"), "new");
        },
        |_| {},
    );
    assert_eq!(read(&rig.web.join("lock.txt")), "v1\n");
    assert_eq!(read(&rig.web.join("src/main.txt")), "main\n");
    assert_eq!(read(&rig.web.join("src/other.txt")), "other");
    assert_eq!(read(&rig.web.join("src2/main.txt")), "main\n");
    assert_eq!(changes.files, ["web/lock.txt", "web/src/main.txt"]);
    // The folder that was there is not mixed with the script's.
    assert!(!rig.web.join("node_modules/new").exists() && rig.web.join("node_modules/old").exists());
    assert_eq!(
        changes.left,
        ["web/node_modules: not moved, the folder already has one"]
    );
}

/// A host that is killed while it looks at a layer leaves it mounted. The next run removes it, and nothing of the clone.
#[test]
fn a_copy_that_was_left_goes_and_the_clone_stays() {
    let rig = Rig::new();
    let copies = rig.copies("r1");
    if copies.repos[0].layer {
        Layer::at(&copies.repos[0].copy)
            .show()
            .unwrap_or_else(|e| panic!("{e}"));
    }
    write(&copies.repos[0].copy.join("made.txt"), "x");
    // It was killed while it brought in what the run made.
    write(&copies.stage.join("web.in/node_modules/half"), "x");
    std::mem::forget(copies);
    // Another home folder's run stays.
    write(&rig.outside.path().join("nexus-setup-other/kept"), "x");
    clear_left(rig.home.path(), rig.outside.path());
    assert!(!rig.web.join("node_modules").exists());
    let outside = std::fs::read_dir(rig.outside.path()).map(|entries| entries.count());
    assert_eq!(outside.ok(), Some(1));
    let left = std::fs::read_dir(rig.home.path().join(COPIES)).map(|entries| entries.count());
    assert_eq!(left.ok(), Some(0));
    assert_eq!(git(&rig.web, &["status", "--porcelain"]), "");
    assert_eq!(read(&rig.web.join("src/main.txt")), "main\n");
}

/// The repositories as a run that begins now finds them.
fn now(repo: &Path) -> Vec<Began> {
    let began = crate::clone::as_they_are(&[repo], &path());
    assert_eq!(began.len(), 1);
    began
}

/// The copies of a run again, or why there are none.
fn again(rig: &Rig, id: &str, began: &[Began]) -> std::io::Result<Copies> {
    Copies::make(rig.home.path(), id, &[&rig.web], How::Began(began), &path())
}

/// Whether the repository `repo` has the object `id`. It asks no remote for it.
fn has(repo: &Path, id: &str) -> bool {
    process::command("git")
        .args(["cat-file", "-e", id])
        .env("GIT_NO_LAZY_FETCH", "1")
        .current_dir(repo)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The run again beside the agent.
#[test]
fn a_copy_of_the_beginning_holds_nothing_from_after_it() {
    let rig = Rig::new();
    git(&rig.web, &["remote", "add", "origin", "https://example.com/web.git"]);
    let began = now(&rig.web);
    let first = began[0].commit.clone();
    let id = |args: &[&str]| git(&rig.web, args).trim().to_string();
    // Staged and unstaged again, stashed, amended away: none is in a commit the first one leads to.
    write(&rig.web.join("key.txt"), "KEY=staged\n");
    git(&rig.web, &["add", "key.txt"]);
    let staged = id(&["rev-parse", ":key.txt"]);
    git(&rig.web, &["rm", "-q", "--cached", "key.txt"]);
    std::fs::remove_file(rig.web.join("key.txt")).unwrap_or_else(|e| panic!("{e}"));
    write(&rig.web.join("lock.txt"), "KEY=stashed\n");
    git(&rig.web, &["stash", "push", "-q"]);
    let stashed = (id(&["rev-parse", "stash"]), id(&["rev-parse", "stash:lock.txt"]));
    write(&rig.web.join("lock.txt"), "KEY=amended\n");
    git(&rig.web, &["commit", "-qam", "KEY"]);
    let amended = (id(&["rev-parse", "HEAD"]), id(&["rev-parse", "HEAD:lock.txt"]));
    write(&rig.web.join("lock.txt"), "the agent's\n");
    git(&rig.web, &["rm", "-q", "src/main.txt"]);
    git(&rig.web, &["add", "-A"]);
    git(&rig.web, &["commit", "-q", "--amend", "-m", "the agent's"]);
    git(&rig.web, &["branch", "other"]);
    write(&rig.web.join("draft.txt"), "draft");
    write(&rig.web.join(".git/hooks/post-checkout"), "#!/bin/sh\n");
    write(&rig.web.join(".git/info/exclude"), "a name of the agent's\n");
    let address = "https://user:password@example.com/web.git";
    git(&rig.web, &["remote", "set-url", "origin", address]);
    write(&rig.web.join(super::super::SAVED_SETUP), "#!/bin/sh\n");
    let config = read(&rig.web.join(".git/config"));
    let copies = again(&rig, "r1", &began).unwrap_or_else(|e| panic!("{e}"));
    let copy = copies.repos[0].copy.clone();
    for later in [&staged, &stashed.0, &stashed.1, &amended.0, &amended.1] {
        assert!(has(&rig.web, later) && !has(&copy, later), "{later}");
    }
    let objects = |repo: &Path, from: &str| {
        let listed = git(repo, &["rev-list", "--objects", "--no-object-names", from]);
        listed
            .lines()
            .map(str::to_string)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let all = git(
        &copy,
        &["cat-file", "--batch-all-objects", "--batch-check=%(objectname)"],
    );
    assert_eq!(
        all.lines()
            .map(str::to_string)
            .collect::<std::collections::BTreeSet<_>>(),
        objects(&rig.web, &first)
    );
    // No name, text or setting from after it, in any file.
    let found = process::command("grep")
        .args(["-rlIE", "stash|the agent's|password|other|KEY"])
        .arg(&copy)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(String::from_utf8_lossy(&found.stdout), "");
    assert_eq!(read(&copy.join(super::super::SAVED_SETUP)), "#!/bin/sh\n");
    assert_eq!(read(&copy.join("lock.txt")), "v1\n");
    assert_eq!(read(&copy.join("src/main.txt")), "main\n");
    assert!(!copy.join("draft.txt").exists() && !copy.join(".git/hooks").exists());
    assert_eq!(
        git(&copy, &["remote", "get-url", "origin"]).trim(),
        "https://example.com/web.git"
    );
    assert_eq!(git(&copy, &["rev-parse", "HEAD"]).trim(), first);
    assert_eq!(git(&copy, &["status", "--porcelain"]), "");
    write(&copy.join("made.txt"), "the script's");
    write(&copy.join("lock.txt"), "v2\n");
    let changes = copies.deliver(&path(), &Secrets::default());
    // The clone and its settings stay as the agent has them.
    assert_eq!(read(&rig.web.join(".git/config")), config);
    assert_eq!(read(&rig.web.join("lock.txt")), "the agent's\n");
    assert!(!rig.web.join("src/main.txt").exists());
    assert_eq!(read(&rig.web.join("made.txt")), "the script's");
    assert_eq!(changes.files, ["web/lock.txt"]);

    let other = |commit: &str| Began {
        commit: commit.into(),
        ..began[0].clone()
    };
    for began in [vec![], vec![other("--help")], vec![other(&"0".repeat(40))]] {
        assert!(again(&rig, "r2", &began).is_err());
    }
}

/// A clone with a part of the history gets the rest behind the session. The run again has what the first one had.
#[test]
fn a_copy_of_the_beginning_ends_its_history_where_it_ended_then() {
    let source = Rig::new();
    let old = git(&source.web, &["rev-parse", "HEAD:lock.txt"]).trim().to_string();
    write(&source.web.join("lock.txt"), "v2\n");
    git(&source.web, &["commit", "-qam", "second"]);
    git(&source.web, &["config", "uploadpack.allowFilter", "true"]);
    let from = format!("file://{}", source.web.display());
    for (kind, more) in [
        ("--depth=1", Some(["fetch", "-q", "--unshallow"].as_slice())),
        ("--filter=blob:none", None),
    ] {
        let home = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        git(home.path(), &["clone", "-q", kind, &from, "web"]);
        let web = home.path().join("web");
        let outside = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
        let rig = Rig { home, outside, web };
        let began = now(&rig.web);
        let commits = git(&rig.web, &["log", "--format=%H"]);
        if let Some(more) = more {
            git(&rig.web, more);
            assert_ne!(git(&rig.web, &["log", "--format=%H"]), commits);
        }
        let copies = again(&rig, "r1", &began).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let copy = &copies.repos[0].copy;
        assert_eq!(git(copy, &["log", "--format=%H"]), commits, "{kind}");
        assert_eq!(read(&copy.join("lock.txt")), "v2\n", "{kind}");
        assert_eq!(git(copy, &["status", "--porcelain"]), "", "{kind}");
        assert!(!has(copy, &old), "{kind}");
        git(copy, &["fsck"]);
    }
}

/// What the script leaves can say it is far larger than the disk.
#[test]
fn a_file_of_a_great_size_is_not_read() {
    let rig = Rig::new();
    let large = |file: &Path| {
        let file = std::fs::File::create(file).unwrap_or_else(|e| panic!("{e}"));
        file.set_len(1 << 40).unwrap_or_else(|e| panic!("{e}"));
    };
    let started = std::time::Instant::now();
    let changes = rig.run(
        "r1",
        |copy| {
            large(&copy.join("lock.txt"));
            for hook in 0..4 {
                large(&copy.join(format!(".git/hooks/{hook}")));
            }
        },
        // The clone's own is no smaller, and of another time: the two are not read to compare them.
        |clone| {
            large(&clone.join("lock.txt"));
            let earlier = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
            std::fs::File::options()
                .write(true)
                .open(clone.join("lock.txt"))
                .and_then(|file| file.set_modified(earlier))
                .unwrap_or_else(|e| panic!("{e}"));
        },
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(changes.files.is_empty());
    let left = changes.left.join("\n");
    assert!(left.contains("web/lock.txt: its edit is too large to keep"), "{left}");
    assert!(left.contains("settings and hooks"), "{left}");
}

/// A large file that differed before the run is no news after it, though it is not read.
#[test]
fn a_large_file_that_did_not_change_is_not_told() {
    let rig = Rig::new();
    git(&rig.web, &["config", "filter.big.clean", "echo small"]);
    write(&rig.web.join(".gitattributes"), "*.big filter=big\n");
    write(&rig.web.join("a.big"), &"\0".repeat(COMPARED as usize + 1));
    git(&rig.web, &["add", "-A"]);
    git(&rig.web, &["commit", "-qm", "big"]);
    let same = rig.run("r1", |_| {}, |_| {});
    assert_eq!((same.files, same.left), (vec![], vec![]));
    let changed = rig.run(
        "r2",
        |copy| write(&copy.join("a.big"), &"x".repeat(COMPARED as usize + 1)),
        |_| {},
    );
    assert_eq!(changed.left, ["web/a.big: its edit is too large to keep"]);
}
