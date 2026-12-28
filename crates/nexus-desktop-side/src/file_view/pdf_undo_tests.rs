//! ⌘Z on the notes of a PDF in a real window: a note deleted comes back as it was, strokes and deletions undo in reverse
//! order, the words of a card typed in keep their own ⌘Z, and with nothing to undo the key goes on.

use core::prelude::v1::test;

use super::super::pdf_cards::{DeletePdfNote, NOTE_KEYS_CONTEXT, NOTE_TOOL_KEYS, PdfNoteTool};
use super::super::pdf_ink::{UNDO_INK_KEYS, UndoPdfInk, container_origin, page_place};
use super::super::pdf_marks::MarkupTool;
use super::super::{Body, FileView, FileViewState, State};
use super::*;
use crate::pdf_anchor::{TextAnchor, TextPosition, TextQuote};
use crate::pdf_notes::{Card, DeskSpot, Hue, Ink, Kind, NoteId, PagePoint, Passage};
use gpui_kit::{Entity, KeyBinding, Modifiers, TestAppContext, VisualTestContext, WindowAppearance, point, px};

/// Own only this fixture's directory.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus note undo {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create the fixture directory");
        std::fs::write(path.join("paper.pdf"), crate::pdf::tests::pdf(4)).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(crate::palette::Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )));
        // The keys, as the app binds them (`main.rs`).
        cx.bind_keys([
            KeyBinding::new(NOTE_TOOL_KEYS, PdfNoteTool, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("backspace", DeletePdfNote, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new(UNDO_INK_KEYS, UndoPdfInk, Some(NOTE_KEYS_CONTEXT)),
        ]);
    });
}

fn pdf_of(view: &mut FileView) -> &mut super::super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

fn ready(view: &mut FileView) -> bool {
    let State::Ready {
        body: Body::Pdf(pdf), ..
    } = &view.state
    else {
        return false;
    };
    let laid_out = pdf
        .canvas
        .as_ref()
        .is_some_and(|canvas| canvas.layout.is_some() && !canvas.shown.is_empty());
    laid_out && pdf.notes.notes.is_some()
}

/// Open the fixture in a window 900 by 700, continuous, the page holding the keys.
fn open<'a>(dir: &TempDir, cx: &'a mut TestAppContext) -> (Entity<FileView>, &'a mut VisualTestContext) {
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
    for _ in 0..400 {
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        if view.update(cx, |view, _| ready(view)) && cx.debug_bounds("pdf-toolbar").is_some() {
            cx.executor().advance_clock(super::super::FLIP * 2);
            cx.run_until_parked();
            view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
            cx.run_until_parked();
            return (view, cx);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never showed");
}

fn add(view: &Entity<FileView>, note: Note, cx: &mut VisualTestContext) {
    view.update(cx, |view, _| {
        let _ = pdf_of(view).notes.notes.as_mut().unwrap().add(note);
    });
}

fn get(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> Option<Note> {
    view.update(cx, |view, _| {
        pdf_of(view).notes.notes.as_ref().unwrap().get(id).cloned()
    })
}

fn count(view: &Entity<FileView>, cx: &mut VisualTestContext) -> usize {
    view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().all().len())
}

fn delete(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| view.delete_note(id, window, cx));
    cx.run_until_parked();
}

/// A card stuck on page 1 with words, ink, a colour, and lifted off to the desk.
fn lifted_card() -> Note {
    let mut note = Note::new(
        Kind::Spot {
            at: PagePoint::new(1, 60., 90.),
        },
        Hue::Orchid,
        Some(Card {
            text: "words of its own".into(),
            ink: Ink {
                width: 1.5,
                strokes: vec![vec![[1., 2.], [8., 9.]]],
            },
            ..Card::default()
        }),
    );
    note.lifted = Some(DeskSpot { x: 20., y: 30. });
    note.normal()
}

fn highlight() -> Note {
    Note::new(
        Kind::Passage(Passage {
            anchor: TextAnchor {
                quote: TextQuote {
                    exact: "deep".into(),
                    prefix: String::new(),
                    suffix: String::new(),
                },
                position: TextPosition { page: 1, start: 0 },
            },
            at: PagePoint::new(1, 72., 120.),
            text: "Deep".into(),
        }),
        Hue::Mint,
        None,
    )
    .normal()
}

fn desk_note() -> Note {
    Note::new(
        Kind::Desk {
            at: DeskSpot { x: 12., y: 40. },
        },
        Hue::Iris,
        Some(Card {
            text: "loose".into(),
            ..Card::default()
        }),
    )
    .normal()
}

#[gpui_kit::test]
fn undo_brings_back_a_deleted_card_exactly(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    let card = lifted_card();
    add(&view, card.clone(), cx);
    // ⌫ on the card selected deletes it; ⌘Z puts it back with its id, colour, words, ink and lifted place.
    view.update_in(cx, |view, window, cx| {
        pdf_of(view).notes.selected = Some(card.id.clone());
        view.focus_pdf(window, cx);
    });
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert_eq!(count(&view, cx), 0);
    cx.simulate_keystrokes(UNDO_INK_KEYS);
    cx.run_until_parked();
    assert_eq!(get(&view, &card.id, cx), Some(card));
}

#[gpui_kit::test]
fn undo_brings_back_a_deleted_highlight_exactly(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    let note = highlight();
    add(&view, note.clone(), cx);
    delete(&view, &note.id, cx);
    assert_eq!(count(&view, cx), 0);
    view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
    assert_eq!(get(&view, &note.id, cx), Some(note));
}

#[gpui_kit::test]
fn undo_brings_back_a_deleted_desk_note_exactly(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    let note = desk_note();
    add(&view, note.clone(), cx);
    delete(&view, &note.id, cx);
    assert_eq!(count(&view, cx), 0);
    view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
    assert_eq!(get(&view, &note.id, cx), Some(note));
}

#[gpui_kit::test]
fn strokes_and_deletions_undo_in_reverse_order(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    // A stroke on page 1 with the Pen, then a note deleted.
    view.update_in(cx, |view, window, cx| {
        view.toggle_ink_tool(MarkupTool::Pen, window, cx);
        let at = |view: &mut FileView, [x, y]: [f32; 2]| {
            let pdf = pdf_of(view);
            let (place, _) = page_place(pdf, 0).expect("the page is shown");
            let origin = container_origin(pdf).expect("painted");
            let [x, y] = place.at([x, y]);
            point(origin.x + px(x), origin.y + px(y))
        };
        let (from, to) = (at(view, [100., 200.]), at(view, [300., 260.]));
        view.ink_press(0, from, window, cx);
        view.ink_drag(to, true, cx);
        view.ink_drag(to, false, cx);
    });
    let strokes = |view: &Entity<FileView>, cx: &mut VisualTestContext| {
        view.update(cx, |view, _| {
            pdf_of(view)
                .notes
                .notes
                .as_ref()
                .unwrap()
                .all()
                .iter()
                .filter(|note| matches!(note.kind, Kind::Ink { .. }))
                .count()
        })
    };
    assert_eq!(strokes(&view, cx), 1, "the stroke is kept");
    let note = desk_note();
    add(&view, note.clone(), cx);
    delete(&view, &note.id, cx);
    assert_eq!(view.update(cx, |view, _| pdf_of(view).notes.undo.len()), 2);
    // The deletion first, the stroke still there; then the stroke.
    view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
    assert_eq!(get(&view, &note.id, cx), Some(note));
    assert_eq!(strokes(&view, cx), 1);
    view.update(cx, |view, cx| assert!(view.undo_notes(cx)));
    assert_eq!(strokes(&view, cx), 0);
    view.update(cx, |view, cx| assert!(!view.undo_notes(cx)));
}

#[gpui_kit::test]
fn undo_while_typing_in_a_card_leaves_the_notes_to_the_words_own_undo(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    let gone = desk_note();
    add(&view, gone.clone(), cx);
    delete(&view, &gone.id, cx);
    // A new card, typed in.
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    let page = cx.debug_bounds("pdf-note-catcher-1").expect("page 1 takes the click");
    cx.simulate_click(page.origin + point(px(60.), px(80.)), Modifiers::none());
    cx.run_until_parked();
    cx.simulate_input("ab");
    assert!(view.update(cx, |view, _| pdf_of(view).notes.editing().is_some()));
    cx.simulate_keystrokes(UNDO_INK_KEYS);
    cx.run_until_parked();
    assert_eq!(
        get(&view, &gone.id, cx),
        None,
        "the deleted note stays deleted while typing"
    );
    assert_eq!(view.update(cx, |view, _| pdf_of(view).notes.undo.len()), 1);
    // Typing ended, ⌘Z is the notes' again.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes(UNDO_INK_KEYS);
    cx.run_until_parked();
    assert_eq!(get(&view, &gone.id, cx), Some(gone));
}

#[gpui_kit::test]
fn undo_with_nothing_to_undo_passes_the_key_on(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    view.update(cx, |view, cx| assert!(!view.undo_notes(cx)));
    add(&view, highlight(), cx);
    view.update(cx, |view, cx| assert!(!view.undo_notes(cx)));
    assert_eq!(count(&view, cx), 1, "a note that was never deleted is left alone");
}
