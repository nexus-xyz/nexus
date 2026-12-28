use core::prelude::v1::test;

use super::*;
use crate::pdf_export::read_annotations;
use crate::pdf_export::tests::{notes_on, three_pages};
use crate::pdf_notes::from_annotations;

#[test]
fn the_passages_are_found_off_the_view_as_the_view_finds_them() {
    let bytes = Arc::new(three_pages());
    let (notes, lines) = notes_on(&bytes, 2);
    let found = passage_lines(&bytes, &notes).expect("found");
    assert!(notes.iter().any(|note| matches!(note.kind, Kind::Passage(_))));
    for note in &notes {
        assert_eq!(found.get(&note.id).cloned(), lines(note), "{}", note.id.0);
    }
}

#[test]
fn a_copy_made_from_the_notes_holds_each_of_them() {
    let bytes = Arc::new(three_pages());
    let (notes, _) = notes_on(&bytes, 2);
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("paper.pdf");
    std::fs::write(&source, bytes.as_slice()).unwrap();
    let copy = folder.path().join(format!("paper{COPY_SUFFIX}.pdf"));
    let saved = make_copy(bytes.clone(), notes.clone(), source.clone(), copy.clone()).expect("saved");
    assert_eq!(saved.path, copy);
    assert_eq!(
        saved_words(&copy, notes.len()),
        format!("Saved a copy with {} notes as paper (with notes).pdf.", notes.len())
    );
    let written = std::fs::read(&copy).unwrap();
    assert!(written.starts_with(&bytes));
    let (mut back, skipped) = from_annotations(&read_annotations(&written).unwrap());
    assert_eq!(skipped, 0);
    back.sort_by_key(|note| notes.iter().position(|kept| kept.id == note.id));
    assert_eq!(back, notes);
    assert_eq!(
        std::fs::read(&source).unwrap(),
        bytes.as_slice(),
        "the original is as it was"
    );
}
