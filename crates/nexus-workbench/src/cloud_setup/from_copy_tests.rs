use std::path::Path;

use super::super::project_copy::tests::{Machine, order};
use super::*;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
    std::fs::write(path, text).expect("write");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Installs what `web/package.json` says, and counts its runs outside the repositories' files.
const SCRIPT: &str = "echo node_modules > web/.gitignore\nmkdir -p web/node_modules\n\
                      cp web/package.json web/node_modules/installed\necho ran >> \"$RAN\"";

/// A machine whose disk is a copy of `web` and `api`, with one run of the script.
fn copied(name: &str) -> (Machine, String) {
    let machine = Machine::new(name);
    machine.push("web", "package.json", "one");
    let script = SCRIPT.replace("$RAN", &machine.root.join("ran").to_string_lossy());
    machine.make(order(&["acme/web", "acme/api"], &script)).expect("a copy");
    assert_eq!(read(&machine.root.join("ran")), "ran\n");
    (machine, script)
}

fn runs(machine: &Machine) -> usize {
    read(&machine.root.join("ran")).lines().count()
}

#[test]
fn a_start_takes_the_copy_at_the_newest_commit_and_runs_no_setup() {
    let (machine, script) = copied("from-new-code");
    machine.push("web", "src/main.ts", "new code");
    machine.push("api", "README", "new readme");
    let shop = machine.home.join("Shop");
    let inode = |path: &Path| std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(path).expect("there"));
    let installed = inode(&shop.join("web/node_modules/installed"));
    let (setup, dest) = machine.start(&["acme/web", "acme/api"], None, &script);
    assert_eq!(dest.expect("a start"), shop.join("web"));
    assert_eq!(read(&shop.join("web/src/main.ts")), "new code");
    assert_eq!(read(&shop.join("api/README")), "new readme");
    assert_eq!(inode(&shop.join("web/node_modules/installed")), installed);
    assert_eq!((runs(&machine), machine.cloned()), (1, 0));
    assert!(setup.kept_clone() && setup.sibling_folders() == [shop.join("api")]);
    assert!(!machine.home.join(MARKER).exists(), "a copy is taken once");
}

#[test]
fn the_setup_runs_again_when_what_it_installs_changed() {
    let (machine, script) = copied("from-new-lock");
    machine.push("web", "package.json", "two");
    let (_, dest) = machine.start(&["acme/web", "acme/api"], None, &script);
    let dest = dest.expect("a start");
    assert_eq!(read(&dest.join("node_modules/installed")), "two");
    assert_eq!((runs(&machine), machine.cloned()), (2, 0));

    let (machine, script) = copied("from-new-script");
    let script = format!("{script}\ntouch web/node_modules/more");
    let (_, dest) = machine.start(&["acme/web", "acme/api"], None, &script);
    assert!(dest.expect("a start").join("node_modules/more").exists());
    assert_eq!((runs(&machine), machine.cloned()), (2, 0));
}

#[test]
fn a_named_branch_is_checked_out_in_the_copy() {
    let (machine, script) = copied("from-branch");
    machine.branch("web", "feature", "src/feature.ts", "a feature");
    let (_, dest) = machine.start(&["acme/web", "acme/api"], Some("feature"), &script);
    let dest = dest.expect("a start");
    assert_eq!(read(&dest.join("src/feature.ts")), "a feature");
    assert_eq!(git::checked_out(&dest).as_deref(), Some("feature"));
    assert_eq!((runs(&machine), machine.cloned()), (1, 0));
}

#[test]
fn a_copy_that_does_not_fit_goes_away_whole_and_the_start_is_a_normal_one() {
    // A repository the project no longer has, one that is refused, and one whose files are not what the copy says.
    let (machine, script) = copied("from-less");
    let (_, dest) = machine.start(&["acme/web"], None, &script);
    assert!(dest.is_ok() && !machine.home.join("Shop/api").exists());
    assert_eq!((runs(&machine), machine.cloned()), (2, 1));

    let (machine, script) = copied("from-refused");
    machine.refuse("web");
    let (_, dest) = machine.start(&["acme/web", "acme/api"], None, &script);
    assert!(dest.is_ok(), "{dest:?}");
    assert_eq!((runs(&machine), machine.cloned()), (2, 2));

    let (machine, script) = copied("from-other");
    let marker = machine.home.join(MARKER);
    let commit = git::head_commit(&machine.home.join("Shop/api")).expect("a commit");
    write(&marker, &read(&marker).replace(&commit, &"0".repeat(40)));
    let (_, dest) = machine.start(&["acme/web", "acme/api"], None, &script);
    assert!(dest.is_ok());
    assert_eq!((runs(&machine), machine.cloned()), (2, 2));

    let (machine, script) = copied("from-unreadable");
    write(&machine.home.join(MARKER), "{");
    let (_, dest) = machine.start(&["acme/web", "acme/api"], None, &script);
    assert!(dest.is_err(), "its folders are unknown, so they stay in the way");
}

#[test]
fn a_copy_is_removed_only_inside_the_home_folder() {
    let (machine, script) = copied("from-outside");
    let kept = machine.root.join("kept/web");
    write(&kept.join("file"), "x");
    let marker = machine.home.join(MARKER);
    write(&marker, &read(&marker).replace("\"Shop\"", "\"../kept\""));
    let _ = machine.start(&["acme/web", "acme/api"], None, &script);
    assert!(kept.join("file").exists());
}

#[test]
fn what_the_setup_made_is_never_removed_through_a_link() {
    let machine = Machine::new("from-link");
    let dest = machine.root.join("clone");
    let outside = machine.root.join("outside");
    write(&outside.join("made"), "keep");
    write(&dest.join("own"), "gone");
    std::os::unix::fs::symlink(&outside, dest.join("link")).expect("link");
    assert!(
        crate::process::command("git")
            .arg("init")
            .arg("-q")
            .arg(&dest)
            .status()
            .is_ok()
    );
    let made = ["link/made", "../outside/made", "own"].map(String::from);
    clear_made(&dest, &made, &machine.home).expect("cleared");
    assert!(outside.join("made").exists() && !dest.join("own").exists());
}

#[test]
fn only_what_a_setup_works_from_makes_it_run_again() {
    for path in [
        "package.json",
        "apps/web/pnpm-lock.yaml",
        "requirements-dev.txt",
        "scripts/boot.sh",
    ] {
        assert!(is_input(path, "./scripts/boot.sh"), "{path}");
    }
    for path in ["README.md", "src/package.rs", "requirements.md", "scripts/other.sh"] {
        assert!(!is_input(path, "./scripts/boot.sh"), "{path}");
    }
}
