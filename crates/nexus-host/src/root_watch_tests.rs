use super::*;

#[test]
fn one_missing_reading_is_not_a_replaced_folder_but_two_are() {
    assert!(!swapped(Found::Same, Found::Missing));
    assert!(swapped(Found::Missing, Found::Missing));
    assert!(swapped(Found::Same, Found::Other));
    assert!(!swapped(Found::Missing, Found::Unknown));
}

#[test]
fn only_a_lock_this_process_holds_is_its_own() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("host.lock");
    std::fs::write(&path, format!("{}\n", std::process::id())).expect("unlocked file");
    assert_eq!(own_lock(&path), None, "a file no one locked");

    let lock = crate::files::Lock::take(&path).expect("lock");
    let meta = std::fs::metadata(&path).expect("metadata");
    assert_eq!(own_lock(&path), Some((meta.dev(), meta.ino())));
    drop(lock);
}
