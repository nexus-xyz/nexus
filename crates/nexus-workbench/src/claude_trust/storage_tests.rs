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
fn one_answer_serves_every_copy_and_a_project_added_again() {
    let store = store();
    let (one, two) = (clone("acme/app"), clone("acme/app"));
    let (first, second) = (add(&store, &one), add(&store, &two));
    assert_eq!(store.claude_trust(&first, ORG), Ok(None));
    store.set_claude_trust(&first, true).expect("saved");
    assert_eq!(store.claude_trust(&second, ORG), Ok(Some(true)));
    store.set_claude_trust(&second, false).expect("saved");
    assert_eq!(store.claude_trust(&first, ORG), Ok(Some(false)));
    store.remove_project(&first).expect("removed");
    let again = add(&store, &one);
    assert_eq!(store.claude_trust(&again, ORG), Ok(Some(false)));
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
    assert_eq!(store.claude_trust(&ids[2], ORG), Ok(Some(true)));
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

#[test]
fn an_organizations_repository_is_trusted_there_only_and_until_it_leaves_the_list() {
    let store = store();
    let project = add(&store, &clone("Acme/App"));
    let names = ["github.com/acme/app".to_string()];
    store.set_organization_repositories(ORG, &names).expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(true)));
    assert_eq!(store.claude_trust(&project, "https://gateway|other"), Ok(None));
    assert_eq!(store.claude_trust(&project, ""), Ok(None), "signed out");
    assert_eq!(store.claude_trust_answer(&project), Ok(None), "nobody answered");
    // The person's own no wins over the organization.
    store.set_claude_trust(&project, false).expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(Some(false)));

    let other = add(&store, &clone("acme/other"));
    store
        .set_organization_repositories(ORG, &["github.com/acme/other".to_string()])
        .expect("saved");
    assert_eq!(store.claude_trust(&other, ORG), Ok(Some(true)));
    store.set_organization_repositories(ORG, &[]).expect("saved");
    assert_eq!(store.claude_trust(&other, ORG), Ok(None));
}

#[test]
fn an_old_list_does_not_count() {
    let store = store();
    let project = add(&store, &clone("acme/app"));
    let names = ["github.com/acme/app".to_string()];
    store.set_organization_repositories(ORG, &names).expect("saved");
    let old = crate::now_ms() - LIST_COUNTS_MS - 1;
    store
        .db
        .execute("update organization_repositories_read set read_at = ?1", [old])
        .expect("saved");
    assert_eq!(store.claude_trust(&project, ORG), Ok(None));
}

#[test]
fn a_yes_holds_for_the_folder_it_was_given_for() {
    let store = store();
    let (one, two) = (clone("acme/app"), clone("acme/app"));
    let (first, second) = (add(&store, &one), add(&store, &two));
    let here = |dir: &Path| store.trusted_here(&Repository::of(dir));
    store.set_claude_trust(&second, false).expect("saved");
    store.set_claude_trust(&first, true).expect("saved");
    assert_eq!(store.claude_trust(&second, ORG), Ok(Some(true)), "its text loads");
    assert_eq!((here(&one), here(&two)), (Ok(true), Ok(false)));
    // Another repository that takes the name.
    let other = clone("stranger/app");
    add(&store, &other);
    set_remote(&other, "acme/app");
    assert_eq!(here(&other), Ok(false));
    // And one that had a yes under its own name.
    let own = clone("stranger/own");
    let project = add(&store, &own);
    store.set_claude_trust(&project, true).expect("saved");
    set_remote(&own, "acme/app");
    assert_eq!(here(&own), Ok(false));
}
