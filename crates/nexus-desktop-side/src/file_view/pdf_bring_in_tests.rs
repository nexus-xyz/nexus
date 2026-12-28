//! The offer to bring in other apps' marks, with the notes and the shared history, and in a real window.

use core::prelude::v1::test;

use super::super::{Body, FileView, FileViewState, State};
use super::*;
use crate::pdf_anchor::{TextAnchor, TextPosition, TextQuote};
use crate::pdf_export::tests::three_pages;
use crate::pdf_import::tests::foreign_update;
use crate::pdf_notes::{Hue, Kind, Note, Notes, PagePoint, Passage, Subtype};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, WindowAppearance};

fn key() -> NotesKey {
    NotesKey("1f-0000000000000001".into())
}

fn mark(name: &str) -> Annotation {
    Annotation {
        page: 1,
        subtype: Subtype::Highlight,
        rect: [72., 80., 200., 92.],
        name: name.into(),
        contents: None,
        colour: Some([1., 1., 0.]),
        quads: vec![[72., 80., 200., 92.]],
        ink: Vec::new(),
        width: None,
        in_reply_to: None,
        created: 0,
        modified: 0,
        hidden: false,
        private: None,
    }
}

fn passage(id: &str) -> Note {
    Note {
        id: NoteId(id.into()),
        hue: Hue::Apricot,
        kind: Kind::Passage(Passage {
            anchor: TextAnchor {
                quote: TextQuote {
                    exact: "we now apply".into(),
                    prefix: String::new(),
                    suffix: String::new(),
                },
                position: TextPosition { page: 1, start: 0 },
            },
            at: PagePoint::new(1, 72., 80.),
            text: "We now apply".into(),
        }),
        card: None,
        created: 1,
        edited: 1,
        lifted: None,
    }
}

fn loaded() -> PdfNotes {
    let mut notes = PdfNotes::default();
    notes.notes = Some(Notes::new(key()));
    notes
}

#[test]
fn marks_that_are_notes_already_or_were_brought_in_before_are_not_offered_again() {
    let mut notes = loaded();
    let _ = notes.notes.as_mut().unwrap().add(passage("kept"));
    let mut memory = Memory::default();
    memory.imported.insert("gone".into());
    notes.offer_marks(vec![mark("kept"), mark("gone"), mark("new")], 3, memory, key());
    let names: Vec<_> = notes.offer.marks.iter().map(|mark| mark.name.as_str()).collect();
    assert_eq!(names, ["new"]);
    assert_eq!(
        notes.offer.words().as_deref(),
        Some("This PDF has 1 highlight or note from another app. Bring it in?")
    );
}

#[test]
fn not_now_takes_the_offer_away_and_is_kept_for_the_file() {
    let mut notes = loaded();
    notes.offer_marks(vec![mark("a"), mark("b")], 0, Memory::default(), key());
    assert!(notes.offer.words().is_some());
    let (kept_key, memory) = notes.offer.put_off().expect("a key to keep it under");
    assert!(notes.offer.words().is_none());
    assert_eq!(kept_key, key());
    assert!(memory.not_now);
    // A file read again with that memory shows no offer, however many marks it has.
    let folder = tempfile::tempdir().unwrap();
    crate::pdf_import::remember_to(folder.path(), &kept_key, &memory).unwrap();
    assert!(crate::pdf_import::recall_from(folder.path(), &kept_key).not_now);
}

#[test]
fn an_import_is_one_entry_in_the_history_and_taking_it_back_removes_every_note_and_offers_them_again() {
    let mut notes = loaded();
    notes.offer_marks(vec![mark("a"), mark("b")], 0, Memory::default(), key());
    let marks = notes.offer.marks.clone();
    let brought = Brought {
        notes: vec![passage("a"), passage("b")],
        left_out: 0,
    };
    let (added, kept) = notes.add_brought(brought, &marks);
    assert_eq!(added.len(), 2);
    assert_eq!(notes.notes.as_ref().unwrap().all().len(), 2);
    assert_eq!(notes.undo.len(), 1, "one ⌘Z for the whole import");
    assert!(notes.offer.words().is_none());
    assert_eq!(kept.unwrap().1.imported.len(), 2);

    let (_, memory) = notes.take_back_import(&added).expect("a key");
    assert!(notes.notes.as_ref().unwrap().all().is_empty());
    assert!(memory.imported.is_empty(), "taken back, they may be offered again");
}

#[test]
fn what_was_brought_in_says_what_was_left_as_it_is() {
    assert_eq!(
        brought_words(1, 0, 0),
        "Brought in 1 mark from other apps. ⌘Z takes them back."
    );
    assert_eq!(
        brought_words(12, 1, 2),
        "Brought in 12 marks from other apps. ⌘Z takes them back. 3 marks were left as they are."
    );
}

// In a window: the PDF is opened with a highlight Preview made.

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus bring in {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create the fixture directory");
        let bytes = three_pages();
        let line = crate::pdf_import::tests::box_of(&bytes, 1, "recipe to a model");
        let highlighted = foreign_update(&bytes, 1, &[crate::pdf_import::tests::highlight(line, "[1 1 0]")]);
        std::fs::write(path.join("paper.pdf"), highlighted).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pdf_of(view: &mut FileView) -> &mut super::super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

fn open<'a>(dir: &TempDir, cx: &'a mut TestAppContext) -> (Entity<FileView>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(crate::palette::Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )));
    });
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
        path: dir.0.clone(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: "paper.pdf".into(),
        ..Default::default()
    };
    let mut made = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| FileView::restore(place, saved, std::sync::Arc::new(|| true), window, cx));
        made = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let view = made.expect("the view is made with its window");
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(700.)));
    (view, cx)
}

/// Run the window until `done` holds.
fn until(view: &Entity<FileView>, cx: &mut VisualTestContext, done: impl Fn(&mut FileView) -> bool) {
    for _ in 0..600 {
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        if view.update(cx, |view, _| done(view)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("it never happened");
}

fn offered(view: &mut FileView) -> bool {
    matches!(&view.state, State::Ready { body: Body::Pdf(pdf), .. } if pdf.notes.offer.words().is_some())
}

fn count(view: &mut FileView) -> usize {
    pdf_of(view).notes.notes.as_ref().map_or(0, |notes| notes.all().len())
}

#[gpui_kit::test]
fn opening_a_pdf_with_a_highlight_from_another_app_offers_it_and_bring_in_adds_a_note_that_undo_takes_back(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let dir = TempDir::new();
    let before = std::fs::read(dir.0.join("paper.pdf")).unwrap();
    let (view, cx) = open(&dir, cx);
    until(&view, cx, offered);
    view.update(cx, |view, _| {
        assert_eq!(
            pdf_of(view).notes.offer.words().as_deref(),
            Some("This PDF has 1 highlight or note from another app. Bring it in?")
        );
        assert_eq!(count(view), 0);
    });
    view.update(cx, |view, cx| view.bring_in_marks(cx));
    until(&view, cx, |view| count(view) == 1);
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        let note = &pdf.notes.notes.as_ref().unwrap().all()[0];
        assert!(matches!(&note.kind, Kind::Passage(passage) if passage.text == "recipe to a model"));
        assert!(pdf.notes.offer.words().is_none(), "the offer is gone once they are in");
    });
    view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
    view.update(cx, |view, _| assert_eq!(count(view), 0));
    assert_eq!(
        std::fs::read(dir.0.join("paper.pdf")).unwrap(),
        before,
        "the PDF is never changed"
    );
}

#[gpui_kit::test]
fn not_now_in_a_window_puts_the_offer_off_for_good_for_that_file(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    until(&view, cx, offered);
    let key = view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().key.clone());
    view.update(cx, |view, cx| view.put_off_marks(cx));
    view.update(cx, |view, _| assert!(!offered(view)));
    // Kept: the memory on disk says so, and it is what a later opening reads.
    for _ in 0..200 {
        cx.run_until_parked();
        if crate::pdf_import::recall(&key).not_now {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("Not now was not kept");
}
