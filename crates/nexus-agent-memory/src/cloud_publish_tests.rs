use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::{CloudNotes, Entry, Scope, Source, Store};

/// A copy of one shared note and one repository note, with these texts.
fn copy(root: &Path, shared: &str, repository: &str) -> CloudNotes {
    let app = Store::new(root.join(format!("app-{shared}")));
    app.set_enabled(true).expect("memory on");
    let note = |scope, text| app.remember(scope, Source::Person, text).expect("a note");
    let notes: Vec<Entry> = vec![
        note(Scope::Shared, shared),
        note(Scope::Repository("remote:example.com/acme/app".into()), repository),
    ];
    CloudNotes { notes, left_out: 0 }
}

/// The texts the copy at `store` shows, sorted.
fn shown(store: &Store) -> Vec<String> {
    let mut texts: Vec<String> = store
        .copied_notes()
        .expect("read")
        .notes
        .into_iter()
        .map(|note| note.text)
        .collect();
    texts.sort();
    texts
}

thread_local! {
    /// Makes this thread's publishes stop right after the swap, as a host that stopped there.
    static STOP_AFTER_SWAP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn stops_after_swap() -> bool {
    STOP_AFTER_SWAP.with(std::cell::Cell::get)
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("permissions");
}

/// Every folder under `root` writable again, so the test's folder can go.
fn writable(root: &Path) {
    set_mode(root, 0o700);
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            writable(&entry.path());
        }
    }
}

/// A new copy that cannot replace every file of the old one in place (here, a folder the host may not change) is
/// published whole, or not at all: no reader ever finds part of a copy.
#[test]
fn a_copy_that_cannot_be_rewritten_in_place_is_published_whole() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Old shared", "Old repository"))
        .expect("installed");
    set_mode(&machine.root().join("repositories"), 0o500);

    let installed = machine.install_copy(&copy(tmp.path(), "New shared", "New repository"));
    let texts = shown(&machine);
    writable(tmp.path());
    match installed {
        Ok(()) => assert_eq!(texts, ["New repository", "New shared"]),
        Err(_) => assert_eq!(texts, ["Old repository", "Old shared"]),
    }
}

/// While a removal is not on disk (it began, and the host stopped), every reader finds the store off: no new agent
/// gets the withdrawn notes in its startup instructions, its prompt or its memory tools.
#[test]
fn a_copy_being_withdrawn_reads_as_off_for_every_reader() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Plan Zeta", "Plan Theta"))
        .expect("installed");
    // The removal's first step: the mark is on disk, the copy is not gone yet.
    mark(machine.root()).expect("marked");

    assert!(!machine.enabled().expect("read"));
    let startup = machine
        .launch_instructions(
            tmp.path(),
            crate::Sharing::Shared,
            "nexus",
            crate::tools::ToolNames::Bare,
            true,
        )
        .expect("instructions");
    assert!(
        !startup.contains("Plan Zeta") && !startup.contains("Plan Theta"),
        "{startup}"
    );
    assert!(machine.prompt_file("A startup prompt").is_err());
    let session = crate::tools::Session::with_store(machine.clone(), tmp.path(), None, None, Some("shared"));
    assert!(session.is_none());

    // The removal finishes: nothing stays, the mark included.
    machine.remove_copy().expect("removed");
    assert!(!withdrawing(machine.root(), None));
    assert_eq!(machine.copy_mark(), None);
    assert_eq!(fs::read_dir(sibling(machine.root(), "v")).expect("versions").count(), 0);
}

/// A withdrawing mark that a publish did not clear (the host stopped right after the swap) covers only the copy it
/// was about, never the one published after it.
#[test]
fn a_withdrawing_mark_never_covers_a_copy_published_after_it() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Old shared", "Old repository"))
        .expect("installed");
    mark(machine.root()).expect("marked");
    let marked = fs::read(sibling(machine.root(), "withdrawn")).expect("the mark");

    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    // The host stopped before the mark went.
    fs::write(sibling(machine.root(), "withdrawn"), marked).expect("the mark again");
    assert!(machine.enabled().expect("read"));
    assert_eq!(shown(&machine), ["New repository", "New shared"]);
}

/// A removal that can neither mark the copy nor unlink it (here, the copy's parent folder is read-only) still turns
/// the copy off for every reader.
#[test]
fn a_removal_that_cannot_unlink_the_copy_still_turns_it_off() {
    let tmp = tempfile::tempdir().expect("a folder");
    let host = tmp.path().join("host");
    let machine = Store::new(host.join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Plan Zeta", "Plan Theta"))
        .expect("installed");

    set_mode(&host, 0o500);
    if fs::File::create(host.join("probe")).is_ok() {
        // A runner that writes past the mode (root) cannot make the removal fail here.
        writable(tmp.path());
        return;
    }
    let removed = machine.remove_copy();
    let enabled = machine.enabled();
    writable(tmp.path());
    assert!(removed.is_err(), "the copy stays");
    assert!(!enabled.expect("read"));
}

/// A reader that pinned a version for its call reads that whole version, also when a publish swaps the copy during
/// the call.
#[test]
fn a_reader_reads_one_version_for_a_whole_call() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Old shared", "Old repository"))
        .expect("installed");
    let pinned = machine.pinned().expect("a published copy");

    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    assert_eq!(shown(&pinned), ["Old repository", "Old shared"]);
    assert_eq!(shown(&machine), ["New repository", "New shared"]);
}

/// A reader that pinned a version keeps reading all of it across two publishes during its call.
#[test]
fn a_pinned_version_stays_whole_across_two_publishes() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "First shared", "First repository"))
        .expect("installed");
    let pinned = machine.pinned().expect("a published copy");

    machine
        .install_copy(&copy(tmp.path(), "Second shared", "Second repository"))
        .expect("installed");
    machine
        .install_copy(&copy(tmp.path(), "Third shared", "Third repository"))
        .expect("installed");
    assert_eq!(shown(&pinned), ["First repository", "First shared"]);
}

/// A reader that pinned the version a removal withdraws finds it off, also once a later publish moved the link on
/// before the withdrawing mark went.
#[test]
fn a_pinned_version_being_withdrawn_reads_as_off() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Plan Zeta", "Plan Theta"))
        .expect("installed");
    let pinned = machine.pinned().expect("a published copy");
    mark(machine.root()).expect("marked");
    let marked = fs::read(sibling(machine.root(), "withdrawn")).expect("the mark");

    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    fs::write(sibling(machine.root(), "withdrawn"), marked).expect("the mark again");
    assert!(!pinned.enabled().expect("read"));
    assert!(machine.enabled().expect("read"));
}

/// A folder a swap took out of the copy's place, left when the host stopped before deleting it, never blocks the
/// next publish.
#[test]
fn a_folder_left_by_a_stopped_swap_does_not_block_a_publish() {
    let tmp = tempfile::tempdir().expect("a folder");
    let root = tmp.path().join("memory-copy");
    let left = sibling(&root, "next");
    fs::create_dir_all(left.join("shared")).expect("the folder left");
    fs::write(left.join("shared").join("note.md"), b"Old").expect("a note in it");

    let machine = Store::new(root);
    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    assert_eq!(shown(&machine), ["New repository", "New shared"]);
    assert!(!left.exists());
}

/// A version staged and never published (the host stopped before the swap) does not cut short the time a replaced
/// version stays for its readers.
#[test]
fn a_version_never_published_does_not_retire_a_pinned_one() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Old shared", "Old repository"))
        .expect("installed");
    let ago = |seconds| SystemTime::now() - Duration::from_secs(seconds);
    let published = version(machine.root()).expect("a published copy");
    File::options()
        .write(true)
        .open(published.join("copy.json"))
        .and_then(|file| file.set_modified(ago(200)))
        .expect("an old publish");
    let staged = sibling(machine.root(), "v").join("copy-staged");
    fs::create_dir_all(&staged).expect("a staged version");
    File::create(staged.join("copy.json"))
        .and_then(|file| file.set_modified(ago(100)))
        .expect("staged a while ago");
    let pinned = machine.pinned().expect("a published copy");

    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    assert_eq!(shown(&pinned), ["Old repository", "Old shared"]);
    assert!(!staged.exists(), "a version never published has no reader");
}

/// A host that stops right after a publish's swap leaves the version it replaced waiting for its readers: the next
/// publish does not delete a version a reader pinned.
#[test]
fn a_stop_after_the_swap_keeps_the_pinned_version_for_its_readers() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Old shared", "Old repository"))
        .expect("installed");
    let pinned = machine.pinned().expect("a published copy");

    STOP_AFTER_SWAP.with(|stop| stop.set(true));
    let stopped = machine.install_copy(&copy(tmp.path(), "Next shared", "Next repository"));
    STOP_AFTER_SWAP.with(|stop| stop.set(false));
    assert!(stopped.is_err(), "the publish stopped after its swap");
    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    assert_eq!(shown(&pinned), ["Old repository", "Old shared"]);
}

/// A removal that stopped before the old versions went leaves no version that reads as on: a reader pinned to the
/// version before the last publish finds it off too.
#[test]
fn a_removal_turns_off_a_version_an_older_reader_pinned() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "Plan Zeta", "Plan Theta"))
        .expect("installed");
    let pinned = machine.pinned().expect("a published copy");
    machine
        .install_copy(&copy(tmp.path(), "Plan Iota", "Plan Kappa"))
        .expect("installed");

    // The removal's first steps; the host stops before the copy goes.
    withdraw(machine.root(), &sibling(machine.root(), "v"));
    assert!(!pinned.enabled().expect("read"));
    assert!(!machine.enabled().expect("read"));
}

/// A removal deletes the old copy in place that a stopped swap left beside the copy.
#[test]
fn a_removal_deletes_a_copy_left_by_a_stopped_swap() {
    let tmp = tempfile::tempdir().expect("a folder");
    let machine = Store::new(tmp.path().join("memory-copy"));
    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    let left = sibling(machine.root(), "next");
    fs::create_dir_all(left.join("shared")).expect("the folder left");
    fs::write(left.join("shared").join("note.md"), b"Plan Zeta").expect("a note in it");

    machine.remove_copy().expect("removed");
    assert!(!left.exists());
}

/// A copy a host wrote in place, before this layout, is replaced the same way, and nothing of it stays.
#[test]
fn a_copy_written_in_place_is_replaced_whole() {
    let tmp = tempfile::tempdir().expect("a folder");
    let root = tmp.path().join("memory-copy");
    let old = Store::new(root.clone());
    old.set_enabled(true).expect("memory on");
    old.remember(Scope::Shared, Source::Person, "Written in place")
        .expect("a note");
    fs::write(root.join("copy.json"), b"{}").expect("the old mark");

    let machine = Store::new(root.clone());
    machine
        .install_copy(&copy(tmp.path(), "New shared", "New repository"))
        .expect("installed");
    assert_eq!(shown(&machine), ["New repository", "New shared"]);
    assert!(fs::symlink_metadata(&root).expect("there").file_type().is_symlink());
    assert_eq!(fs::read_dir(sibling(&root, "v")).expect("versions").count(), 1);
    assert!(!sibling(&root, "next").exists(), "the old copy in place is gone");
}
