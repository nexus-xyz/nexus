use std::path::{Path, PathBuf};

use super::*;

const ORG: &str = "https://gateway|acme";

/// A folder with a clone of `remote`.
fn clone(remote: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nexus-trust-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(dir.join(".git/objects")).expect("a folder");
    std::fs::create_dir_all(dir.join(".git/refs")).expect("a folder");
    std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").expect("written");
    set_remote(&dir, remote);
    dir
}

fn set_remote(dir: &Path, remote: &str) {
    let config = format!("[remote \"origin\"]\n\turl = https://github.com/{remote}\n");
    std::fs::write(dir.join(".git/config"), config).expect("written");
}

fn store() -> Store {
    Store::in_memory().expect("a store")
}

fn add(store: &Store, dir: &Path) -> String {
    store.add_project(dir, 1).expect("a project").id
}

#[test]
fn a_yes_is_for_its_folder_and_a_no_for_every_copy() {
    let store = store();
    let (one, two) = (clone("acme/app"), clone("acme/app"));
    let (first, second) = (add(&store, &one), add(&store, &two));
    assert_eq!(store.claude_trust(&first, ORG), Ok(None));
    store.set_claude_trust(&first, true).expect("saved");
    assert_eq!(store.claude_trust(&first, ORG), Ok(Some(true)));
    assert_eq!(store.claude_trust(&second, ORG), Ok(None));
    store.remove_project(&first).expect("removed");
    let first = add(&store, &one);
    assert_eq!(store.claude_trust(&first, ORG), Ok(Some(true)), "added again");
    store.set_claude_trust(&second, false).expect("saved");
    assert_eq!(store.claude_trust(&first, ORG), Ok(Some(false)));
    assert_eq!(
        store.claude_trust(&add(&store, &clone("acme/app")), ORG),
        Ok(Some(false))
    );
    // A later yes ends the no of the others, and is none for them.
    store.set_claude_trust(&first, true).expect("saved");
    assert_eq!(store.claude_trust(&first, ORG), Ok(Some(true)));
    assert_eq!(store.claude_trust(&second, ORG), Ok(None));
}

/// A subfolder added as its own project has its own answer, as before.
#[test]
fn a_yes_for_a_repository_is_none_for_a_project_in_its_subfolder() {
    let store = store();
    let dir = clone("acme/app");
    std::fs::create_dir_all(dir.join("sub")).expect("a folder");
    let (whole, sub) = (add(&store, &dir), add(&store, &dir.join("sub")));
    store.set_claude_trust(&whole, true).expect("saved");
    assert_eq!(store.claude_trust(&sub, ORG), Ok(None));
    store.set_claude_trust(&whole, false).expect("saved");
    assert_eq!(store.claude_trust(&sub, ORG), Ok(Some(false)));
}

#[test]
fn a_yes_for_a_folder_ends_when_the_folder_becomes_another_repository() {
    let store = store();
    let dir = clone("acme/app");
    let project = add(&store, &dir);
    store.set_claude_trust(&project, true).expect("saved");
    set_remote(&dir, "stranger/app");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None));
    // A no stays: a changed remote is no way around it.
    set_remote(&dir, "acme/app");
    store.set_claude_trust(&project, false).expect("saved");
    set_remote(&dir, "stranger/app");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(false)));
}

#[test]
fn a_yes_stays_when_the_person_publishes_their_project() {
    let store = store();
    let dir = clone("acme/app");
    std::fs::write(dir.join(".git/config"), "").expect("written");
    let project = add(&store, &dir);
    store.set_claude_trust(&project, true).expect("saved");
    set_remote(&dir, "acme/app");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));
}

#[test]
fn old_answers_carry_over_and_an_old_no_wins() {
    let store = store();
    let dirs = [clone("acme/yes"), clone("acme/both"), clone("acme/both")];
    let ids = dirs.each_ref().map(|dir| add(&store, dir));
    store.old_trust_answer(&ids[0], true, 1);
    store.old_trust_answer(&ids[1], false, 2);
    store.old_trust_answer(&ids[2], true, 3);
    assert_eq!(store.claude_trust(&ids[0], ORG), Ok(Some(true)));
    assert_eq!(store.claude_trust(&ids[1], ORG), Ok(Some(false)));
    assert_eq!(store.claude_trust(&ids[2], ORG), Ok(Some(false)));
    // The person changes the answer in an older app that shares the file.
    store.old_trust_answer(&ids[1], true, 4);
    assert_eq!(store.claude_trust(&ids[1], ORG), Ok(Some(true)));
    assert_eq!(store.claude_trust(&ids[2], ORG), Ok(None));
}

#[test]
fn an_old_answer_carries_over_before_its_project_goes() {
    let store = store();
    let dir = clone("acme/app");
    let project = add(&store, &dir);
    store.old_trust_answer(&project, false, 1);
    store.remove_project(&project).expect("removed");
    let again = add(&store, &dir);
    assert_eq!(store.claude_trust(&again, ORG), Ok(Some(false)));
}

const APP: &str = "github.com/acme/app";

fn listed(number: &str, name: &str) -> Listed {
    Listed {
        number: number.into(),
        name: name.into(),
    }
}

/// Writes down that Nexus cloned the repository in `dir`, as it does when it made the clone.
fn keep_own_clone(store: &Store, dir: &Path) {
    let repository = Repository::of(dir);
    let clone = OwnClone {
        folder: repository.folder.clone(),
        remote: APP.into(),
        scope: ORG.into(),
        number: "1".into(),
        mark: repository.mark_clone().expect("a mark"),
    };
    store.keep_own_clone(&clone).expect("saved");
}

#[test]
fn a_repository_of_the_organization_is_trusted_only_where_nexus_cloned_it() {
    let store = store();
    let dir = clone("Acme/App");
    let (project, other) = (add(&store, &dir), add(&store, &clone("acme/app")));
    let list = [listed("1", APP)];
    store.set_organization_repositories(ORG, &list).expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None), "it only says what it is");
    keep_own_clone(&store, &dir);
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));
    assert_eq!(store.claude_trust(&other, ORG), Ok(None));
    assert_eq!(store.claude_trust(&project, "https://gateway|other"), Ok(None));
    assert_eq!(store.claude_trust(&project, ""), Ok(None), "signed out");
    assert_eq!(store.claude_trust_answer(&project), Ok(None), "nobody answered");
    std::fs::create_dir_all(dir.join("sub")).expect("a folder");
    assert_eq!(store.claude_trust(&add(&store, &dir.join("sub")), ORG), Ok(None));
    // The organization renamed it. Then it has another one with that name, and then none.
    let renamed = [listed("1", "github.com/acme/new")];
    store.set_organization_repositories(ORG, &renamed).expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));
    for list in [&[listed("2", APP)][..], &[]] {
        store.set_organization_repositories(ORG, list).expect("saved");
        assert_eq!(store.claude_trust(&project, ORG), Ok(None));
    }
    store.set_organization_repositories(ORG, &list).expect("saved");
    set_remote(&dir, "stranger/app");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None));
    set_remote(&dir, "acme/app");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));
    // The person's own no wins, given here or in another copy.
    store.set_claude_trust(&other, false).expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(false)));
}

#[test]
fn a_clone_that_was_moved_replaced_or_made_again_is_not_the_one_nexus_made() {
    let store = store();
    let list = [listed("1", APP)];
    store.set_organization_repositories(ORG, &list).expect("saved");
    let dir = clone("acme/app");
    let project = add(&store, &dir);
    keep_own_clone(&store, &dir);
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));

    let moved = dir.with_extension("moved");
    std::fs::rename(&dir, &moved).expect("moved");
    assert_eq!(store.claude_trust(&add(&store, &moved), ORG), Ok(None));
    std::fs::rename(clone("acme/app"), &dir).expect("another in its place");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None));
    // A mark of another clone is not its own.
    Repository::of(&dir).mark_clone().expect("a mark");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None));
}

#[test]
fn an_old_list_does_not_count() {
    let store = store();
    let dir = clone("acme/app");
    let project = add(&store, &dir);
    keep_own_clone(&store, &dir);
    let list = [listed("1", APP)];
    store.set_organization_repositories(ORG, &list).expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));
    let old = crate::now_ms() - LIST_COUNTS_MS - 1;
    store
        .db
        .execute("update organization_repositories_read set read_at = ?1", [old])
        .expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None));
}
