use super::*;
use crate::{Repository, Sharing, Source};

fn store() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path().join("memory"));
    store.set_enabled(true).unwrap();
    (tmp, store)
}

fn note(store: &Store, scope: Scope, text: &str) -> Entry {
    store.remember(scope, Source::Person, text).unwrap()
}

#[test]
fn a_change_to_a_note_that_an_agent_rewrote_is_refused_with_what_is_there() {
    let (_tmp, store) = store();
    let seen = note(&store, Scope::Shared, "Use npm");
    assert!(store.edit(None, Sharing::Shared, seen.id, "Use pnpm").unwrap());

    let edit = NoteChange::Edit("Use yarn".into());
    let refused = store.change_note(seen.id, Some(&seen.version()), &edit).unwrap();
    let Changed::Stale(now) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(now.text, "Use pnpm");
    assert_eq!(store.all_entries().unwrap().entries, std::slice::from_ref(&now));

    let done = store.change_note(seen.id, Some(&now.version()), &edit).unwrap();
    assert!(matches!(done, Changed::Done(entry) if entry.text == "Use yarn"));
    let gone = store.change_note(Uuid::new_v4(), Some("any"), &edit).unwrap();
    assert_eq!(gone, Changed::Missing);
}

#[test]
fn a_delete_of_many_notes_deletes_none_when_one_changed() {
    let (_tmp, store) = store();
    let kept = note(&store, Scope::Personal, "Keep");
    let same = note(&store, Scope::Shared, "Same");
    let rewritten = note(&store, Scope::Shared, "Old");
    let gone = note(&store, Scope::Shared, "Gone");
    let notes: Vec<_> = [&same, &rewritten, &gone]
        .map(|entry| (entry.id, entry.version()))
        .into();
    store.forget_by_id(gone.id).unwrap();
    store.edit_by_id(rewritten.id, "New").unwrap();

    let changed = store.forget_notes(&notes).unwrap().unwrap_err();
    assert_eq!(
        changed.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>(),
        ["New"]
    );
    assert_eq!(store.all_entries().unwrap().entries.len(), 3);

    let notes = [notes[0].clone(), (rewritten.id, changed[0].version()), notes[2].clone()];
    assert_eq!(store.forget_notes(&notes).unwrap(), Ok(()));
    assert_eq!(store.all_entries().unwrap().entries, [kept]);
}

#[test]
fn a_clear_goes_on_only_with_as_many_notes_as_the_person_saw() {
    let (_tmp, store) = store();
    let key = Scope::Repository("remote:github.com/o/r".into());
    note(&store, key.clone(), "One");
    note(&store, Scope::Personal, "Two");
    std::fs::write(store.root().join("personal/broken.md"), "?").unwrap();

    assert_eq!(store.forget_counted(None, 1).unwrap(), Err(2));
    assert_eq!(store.forget_counted(Some(&[key]), 1).unwrap(), Ok(()));
    let left = store.all_entries().unwrap();
    assert_eq!((left.entries.len(), left.skipped), (1, 1));
    // All of it: the file that does not read goes too, and shared memory stays on.
    assert_eq!(store.forget_counted(None, 1).unwrap(), Ok(()));
    let left = store.all_entries().unwrap();
    assert_eq!((left.entries.len(), left.skipped), (0, 0));
}

#[test]
fn a_stamp_differs_after_each_change_and_only_then() {
    let (tmp, store) = store();
    let repository = Repository::from_url("https://github.com/o/r").unwrap();
    let mut last = store.stamp().unwrap();
    let mut moved = |what: &str| {
        let now = store.stamp().unwrap();
        assert_ne!(now, last, "{what}");
        assert_eq!(now, store.stamp().unwrap(), "{what}");
        last = now;
    };
    let first = note(&store, Scope::Shared, "aaa");
    moved("a new note");
    // The same length, and as good as the same moment.
    store.edit_by_id(first.id, "bbb").unwrap();
    moved("an edit");
    store
        .change_note(
            first.id,
            None,
            &NoteChange::Move(Destination::Repository(repository.key().into())),
        )
        .unwrap();
    moved("a move");
    store.forget_by_id(first.id).unwrap();
    moved("a delete");
    store.set_enabled(false).unwrap();
    moved("off");
    drop(tmp);
}
