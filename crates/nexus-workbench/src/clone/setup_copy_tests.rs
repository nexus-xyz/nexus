use super::*;

fn write(path: &Path, text: &str) {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).unwrap_or_else(|e| panic!("{e}"));
    }
    std::fs::write(path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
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
        Rig { home, web }
    }

    /// One run: `script` changes the copy, `agent` the clone meanwhile. The rest is what a machine does.
    fn run(&self, id: &str, script: impl FnOnce(&Path), agent: impl FnOnce(&Path)) -> Changes {
        let copies = Copies::make(
            self.home.path(),
            id,
            &[&self.web],
            &std::env::var("PATH").unwrap_or_default(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        script(&copies.repos[0].copy);
        agent(&self.web);
        let secrets = Secrets::new([("TOKEN".to_string(), "project-secret-value".to_string())]);
        copies.deliver(&std::env::var("PATH").unwrap_or_default(), &secrets)
    }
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

/// Try again after a failure: the second run's install takes the place of the first's, but not of what was changed.
#[test]
fn a_run_again_replaces_what_the_first_one_made() {
    let rig = Rig::new();
    let install = |text: &'static str| {
        move |copy: &Path| {
            let _ = std::fs::remove_dir_all(copy.join("node_modules"));
            write(&copy.join("node_modules/dep/index.js"), text);
            write(&copy.join("made.txt"), text);
        }
    };
    rig.run("r1", install("half"), |_| {});
    write(&rig.web.join("made.txt"), "the agent's");
    rig.run("r2", install("whole"), |_| {});
    assert_eq!(read(&rig.web.join("node_modules/dep/index.js")), "whole");
    assert_eq!(read(&rig.web.join("made.txt")), "the agent's");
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

/// A host that restarted behind a session copies the agent's work with the clone.
#[test]
fn the_agents_earlier_work_is_not_told_as_the_scripts_and_never_comes_back() {
    let rig = Rig::new();
    write(&rig.web.join("lock.txt"), "agent\n");
    write(&rig.web.join("draft.txt"), "draft");
    write(&rig.web.join("notes.txt"), "notes");
    let changes = rig.run(
        "r1",
        |copy| {
            write(&copy.join("made.txt"), "made");
            write(&copy.join("notes.txt"), "the script's notes");
        },
        |web| {
            std::fs::remove_file(web.join("draft.txt")).unwrap_or_else(|e| panic!("{e}"));
            write(&web.join("lock.txt"), "agent again\n");
        },
    );
    assert!(
        !rig.web.join("draft.txt").exists(),
        "a file the agent removed came back"
    );
    assert_eq!(read(&rig.web.join("made.txt")), "made");
    assert_eq!(read(&rig.web.join("notes.txt")), "notes");
    assert_eq!(changes.files, Vec::<String>::new());
    assert_eq!(changes.left.len(), 1, "{:?}", changes.left);
    assert!(changes.left[0].contains("notes.txt"), "{:?}", changes.left);
}
