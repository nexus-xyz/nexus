//! Note cards in a real window: placed with the Note tool, typed in, moved, resized, recoloured, deleted, saved and
//! opened again, Esc in its order, in every layout and on every page theme.

use core::prelude::v1::test;

use super::super::pdf_marks::MarkupTool;
use super::super::{Body, FileView, FileViewState, ReadMode, State};
use super::*;
use crate::pdf_notes::{Hue, Kind, NoteId};
use crate::pdf_theme::Theme;
use gpui_kit::{Entity, KeyBinding, Modifiers, MouseButton, TestAppContext, VisualTestContext, WindowAppearance};

/// Own only this fixture's directory.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus note cards {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create the fixture directory");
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
        // The note keys, as the app binds them (`main.rs`).
        cx.bind_keys([
            KeyBinding::new(NOTE_TOOL_KEYS, PdfNoteTool, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("enter", EditPdfNote, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("backspace", DeletePdfNote, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("delete", DeletePdfNote, Some(NOTE_KEYS_CONTEXT)),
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

/// Whether the PDF shows its pages in its layout, with its notes loaded.
fn ready(view: &mut FileView) -> bool {
    let State::Ready {
        body: Body::Pdf(pdf), ..
    } = &view.state
    else {
        return false;
    };
    let drawn = match pdf.mode {
        ReadMode::OnePage => pdf.drawn.is_some(),
        _ => pdf
            .canvas
            .as_ref()
            .is_some_and(|canvas| canvas.layout.is_some() && !canvas.shown.is_empty()),
    };
    drawn && pdf.notes.notes.is_some()
}

/// Draw until the PDF is ready in its layout, at a scale that holds from one frame to the next.
fn settle(view: &Entity<FileView>, cx: &mut VisualTestContext) {
    let mut last = None;
    for _ in 0..400 {
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        if view.update(cx, |view, _| ready(view)) && cx.debug_bounds("pdf-toolbar").is_some() {
            cx.executor().advance_clock(super::super::FLIP * 2);
            cx.run_until_parked();
            let now = Some(scale(view, cx));
            if now == last {
                return;
            }
            last = now;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never showed");
}

/// Open `name` in `dir` in a window `wide` across, in `mode`.
fn open<'a>(
    dir: &TempDir,
    name: &str,
    mode: ReadMode,
    cx: &'a mut TestAppContext,
) -> (Entity<FileView>, &'a mut VisualTestContext) {
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
        path: dir.0.clone(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: name.into(),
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
    settle(&view, cx);
    if view.update(cx, |view, _| pdf_of(view).mode) != mode {
        view.update(cx, |view, cx| view.set_mode(mode, cx));
        settle(&view, cx);
    }
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
    (view, cx)
}

fn bounds(cx: &mut VisualTestContext, name: String) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.into_boxed_str()))
}

fn card_bounds(cx: &mut VisualTestContext, id: &NoteId) -> Bounds<Pixels> {
    bounds(cx, format!("pdf-note-{}", id.0)).expect("the card shows")
}

/// The only note's id.
fn only_note(view: &Entity<FileView>, cx: &mut VisualTestContext) -> NoteId {
    view.update(cx, |view, _| {
        let notes = pdf_of(view).notes.notes.as_ref().expect("loaded");
        assert_eq!(notes.all().len(), 1);
        notes.all()[0].id.clone()
    })
}

/// The note `id`: its spot's place (points), its card's size, words and hue.
fn spot(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> ([f32; 2], [f32; 2], String, Hue) {
    view.update(cx, |view, _| {
        let note = pdf_of(view)
            .notes
            .notes
            .as_ref()
            .unwrap()
            .get(id)
            .expect("the note")
            .clone();
        let Kind::Spot { at } = note.kind else {
            panic!("a card stuck on a page");
        };
        let card = note.card.expect("a card");
        ([at.x, at.y], card.size, card.text, note.hue)
    })
}

/// The scale the pages show at, logical pixels per point.
fn scale(view: &Entity<FileView>, cx: &mut VisualTestContext) -> f32 {
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        match pdf.mode {
            ReadMode::OnePage => pdf.drawn.as_ref().unwrap().0[0].scale,
            _ => pdf.canvas.as_ref().unwrap().layout.as_ref().unwrap().scale,
        }
    })
}

fn tool(view: &Entity<FileView>, cx: &mut VisualTestContext) -> MarkupTool {
    view.update(cx, |view, _| pdf_of(view).notes.tool)
}

fn editing(view: &Entity<FileView>, cx: &mut VisualTestContext) -> Option<NoteId> {
    view.update(cx, |view, _| pdf_of(view).notes.editing().cloned())
}

fn selected(view: &Entity<FileView>, cx: &mut VisualTestContext) -> Option<NoteId> {
    view.update(cx, |view, _| pdf_of(view).notes.selected.clone())
}

fn takes_escape(view: &Entity<FileView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).pdf_takes_escape(window, cx))
}

/// N, then a click `by` pixels into page 1: the new note's id.
fn stick(view: &Entity<FileView>, by: (f32, f32), cx: &mut VisualTestContext) -> NoteId {
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    assert_eq!(tool(view, cx), MarkupTool::Note, "N takes the Note tool");
    let page = bounds(cx, "pdf-note-catcher-1".into()).expect("page 1 takes the click");
    cx.simulate_click(page.origin + point(px(by.0), px(by.1)), Modifiers::none());
    cx.run_until_parked();
    let id = view
        .update(cx, |view, _| pdf_of(view).notes.selected.clone())
        .expect("the new note is selected");
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    id
}

/// Drag from `from` by `by` pixels, the button held.
fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, by: (f32, f32)) {
    let to = from + point(px(by.0), px(by.1));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let halfway = from + point(px(by.0 / 2.), px(by.1 / 2.));
    cx.simulate_mouse_move(halfway, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn close_to(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1
}

fn write_pdf(dir: &TempDir) {
    std::fs::write(dir.0.join("paper.pdf"), crate::pdf::tests::pdf(4)).unwrap();
}

#[gpui_kit::test]
fn the_note_tool_sticks_a_card_where_the_page_is_clicked_open_to_type_in(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    // The toolbar's Note button takes the tool too, and puts it down again.
    let button = cx.debug_bounds("pdf-note-tool").expect("the toolbar's Note button");
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), MarkupTool::Note);
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), MarkupTool::None);
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));

    let id = stick(&view, (60., 80.), cx);
    let scale = scale(&view, cx);
    let (at, size, text, hue) = spot(&view, &id, cx);
    assert!(close_to(at, [60. / scale, 80. / scale]), "{at:?} at the click");
    assert_eq!(
        (size, text.as_str(), hue),
        (crate::pdf_notes::CARD_SIZE, "", Hue::Apricot)
    );
    assert_eq!(tool(&view, cx), MarkupTool::None, "the tool places one note");
    assert_eq!(editing(&view, cx).as_ref(), Some(&id), "open to type in");
    let card = card_bounds(cx, &id);
    assert!(
        (f32::from(card.size.width) - size[0] * scale).abs() < 0.5,
        "sized in points: {card:?}"
    );
    assert!(cx.debug_bounds("pdf-note-strip").is_some(), "the strip shows over it");
    // Typing goes into the card, every letter: N is not the Note tool while it is typed in.
    cx.simulate_input("Gaussian noise");
    cx.run_until_parked();
    assert_eq!(spot(&view, &id, cx).2, "Gaussian noise");
    assert_eq!(tool(&view, cx), MarkupTool::None);
    // A card is a note a screen reader finds, with its page and words.
    cx.update(|window, _| window.force_a11y_active());
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json()).unwrap_or_default();
    assert!(tree.contains("Note on page 1: Gaussian noise"), "{tree}");
}

#[gpui_kit::test]
fn plain_keys_typed_into_a_card_are_its_words_and_run_no_page_action(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    // Other plain keys on the page (the notes' flags, colours), bound as the page binds them.
    cx.update(|cx| {
        cx.bind_keys([
            KeyBinding::new("[", PdfNoteTool, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("1", PdfNoteTool, Some(NOTE_KEYS_CONTEXT)),
        ])
    });
    let dir = TempDir::new();
    write_pdf(&dir);
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    let id = stick(&view, (60., 80.), cx);
    cx.simulate_keystrokes("n [ 1");
    cx.run_until_parked();
    assert_eq!(spot(&view, &id, cx).2, "n[1", "every key is the card's");
    assert_eq!(tool(&view, cx), MarkupTool::None, "no page action ran");
    // Off the card, the same keys are the page's again.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("[");
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), MarkupTool::Note);
}

#[gpui_kit::test]
fn a_card_dragged_moves_on_its_page_and_dragged_from_its_corner_resizes(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    let id = stick(&view, (60., 80.), cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(editing(&view, cx), None);
    let scale = scale(&view, cx);
    let (at, size, ..) = spot(&view, &id, cx);

    // Moved by its middle.
    let card = card_bounds(cx, &id);
    drag(cx, card.center(), (40., 30.));
    let (moved, same, ..) = spot(&view, &id, cx);
    assert!(close_to(moved, [at[0] + 40. / scale, at[1] + 30. / scale]), "{moved:?}");
    assert_eq!(same, size);
    assert_eq!(editing(&view, cx), None, "a drag opens nothing");
    assert_eq!(selected(&view, cx).as_ref(), Some(&id));

    // Resized from its bottom right corner.
    let grip = cx
        .debug_bounds("pdf-note-resize")
        .expect("a selected card shows its corner");
    drag(cx, grip.center(), (30., 20.));
    let (still, resized, ..) = spot(&view, &id, cx);
    assert_eq!(still, moved, "resizing keeps its place");
    assert!(
        close_to(resized, [size[0] + 30. / scale, size[1] + 20. / scale]),
        "{resized:?}"
    );

    // A click without a drag opens it to type in.
    let card = card_bounds(cx, &id);
    cx.simulate_click(card.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(editing(&view, cx).as_ref(), Some(&id));

    // Esc during a drag puts it back where it was.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let card = card_bounds(cx, &id);
    cx.simulate_mouse_down(card.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(
        card.center() + point(px(50.), px(50.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(
        card.center() + point(px(50.), px(50.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(spot(&view, &id, cx).0, moved, "the cancelled drag left it");
}

#[gpui_kit::test]
fn a_card_takes_a_colour_from_its_strip_whose_pen_and_eraser_choose_the_tool(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    let id = stick(&view, (80., 120.), cx);
    let iris = cx.debug_bounds("pdf-note-hue-iris").expect("the strip's colours");
    cx.simulate_click(iris.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(spot(&view, &id, cx).3, Hue::Iris);
    assert_eq!(editing(&view, cx).as_ref(), Some(&id), "still typed in");
    let pen = cx.debug_bounds("pdf-note-pen").expect("the pen");
    cx.simulate_click(pen.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), MarkupTool::Pen);
    let eraser = cx.debug_bounds("pdf-note-eraser").expect("the eraser");
    cx.simulate_click(eraser.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), MarkupTool::Eraser);
    cx.simulate_click(eraser.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(tool(&view, cx), MarkupTool::None, "pressed again it is put down");
    // A note selected takes another colour from outside too (the colour keys).
    view.update(cx, |view, cx| view.recolour_note(&id, Hue::Mint, cx));
    assert_eq!(spot(&view, &id, cx).3, Hue::Mint);
}

#[gpui_kit::test]
fn backspace_and_the_cards_menu_delete_a_note(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    let first = stick(&view, (60., 80.), cx);
    // ⌫ while typed in deletes a letter, not the note.
    cx.simulate_input("ab");
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert_eq!(spot(&view, &first, cx).2, "a");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(selected(&view, cx).as_ref(), Some(&first));
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert!(view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().is_empty()));
    assert_eq!(selected(&view, cx), None);

    let second = stick(&view, (200., 300.), cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let card = card_bounds(cx, &second);
    cx.simulate_mouse_down(card.center(), MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(card.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let delete = cx.debug_bounds("pdf-note-delete").expect("the card's menu");
    cx.simulate_click(delete.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().is_empty()));
    assert!(cx.debug_bounds("pdf-note-menu").is_none(), "the menu goes with it");
}

#[gpui_kit::test]
fn a_card_typed_moved_resized_and_recoloured_comes_back_the_same_when_the_pdf_opens_again(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    let kept = {
        let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
        let id = stick(&view, (100., 140.), cx);
        cx.simulate_input("Check what changes\nwith Laplace noise");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        let card = card_bounds(cx, &id);
        drag(cx, card.center(), (24., 16.));
        let grip = cx.debug_bounds("pdf-note-resize").unwrap();
        drag(cx, grip.center(), (20., 10.));
        view.update(cx, |view, cx| view.recolour_note(&id, Hue::Orchid, cx));
        let kept = spot(&view, &id, cx);
        // Closing saves at once.
        view.update(cx, |view, cx| view.retire(cx));
        cx.run_until_parked();
        kept
    };
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    let id = only_note(&view, cx);
    assert_eq!(spot(&view, &id, cx), kept);
    assert_eq!(kept.2, "Check what changes\nwith Laplace noise");
    assert_eq!(kept.3, Hue::Orchid);
}

#[gpui_kit::test]
fn escape_ends_typing_then_puts_the_tool_down_then_lets_the_note_go_before_find_and_the_window(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    let (view, cx) = open(&dir, "paper.pdf", ReadMode::Continuous, cx);
    assert!(!takes_escape(&view, cx), "a bare page leaves Esc to the window");
    let id = stick(&view, (60., 80.), cx);
    view.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    let card = card_bounds(cx, &id);
    cx.simulate_click(card.center(), Modifiers::none());
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        view.toggle_markup_tool(MarkupTool::Pen, window, cx)
    });
    view.update_in(cx, |view, window, cx| view.start_editing(&id, window, cx));
    cx.run_until_parked();
    assert_eq!(editing(&view, cx).as_ref(), Some(&id));
    assert!(takes_escape(&view, cx), "typing keeps Esc from the window");

    // Typing ends first, keeping the words; the card stays selected.
    cx.simulate_input("kept");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(editing(&view, cx), None);
    assert_eq!(spot(&view, &id, cx).2, "kept");
    assert_eq!(
        (tool(&view, cx), selected(&view, cx).as_ref()),
        (MarkupTool::Pen, Some(&id))
    );
    // Then the tool in hand, whichever it is.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(
        (tool(&view, cx), selected(&view, cx).as_ref()),
        (MarkupTool::None, Some(&id))
    );
    // Then the note selected.
    assert!(takes_escape(&view, cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(selected(&view, cx), None);
    assert!(view.update(cx, |view, _| pdf_of(view).find.open), "find waits its turn");
    // Then find, and then the window's.
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!view.update(cx, |view, _| pdf_of(view).find.open));
    assert!(!takes_escape(&view, cx));
    // Enter types in the note selected again.
    let card = card_bounds(cx, &id);
    cx.simulate_mouse_down(card.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(card.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!((editing(&view, cx), selected(&view, cx).as_ref()), (None, Some(&id)));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(editing(&view, cx).as_ref(), Some(&id));
}

#[gpui_kit::test]
fn cards_stick_and_show_in_continuous_book_and_one_page_on_every_page_theme(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    write_pdf(&dir);
    for (n, mode) in [ReadMode::Continuous, ReadMode::Book, ReadMode::OnePage]
        .into_iter()
        .enumerate()
    {
        let (view, cx) = open(&dir, "paper.pdf", mode, cx);
        assert_eq!(view.update(cx, |view, _| pdf_of(view).mode), mode);
        let before = view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().all().len());
        // Each below the cards stuck before, which stay on page 1 in every layout.
        let by = (50., 70. + 130. * n as f32);
        let id = stick(&view, by, cx);
        let scale = scale(&view, cx);
        let (at, ..) = spot(&view, &id, cx);
        assert!(
            close_to(at, [by.0 / scale, by.1 / scale]),
            "{mode:?}: {at:?} at {scale}"
        );
        cx.simulate_input("here");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        // On the page it was stuck on, where it was stuck, at the page's scale.
        let page = bounds(cx, "pdf-note-catcher-1".into());
        assert!(page.is_none(), "{mode:?}: the tool is put down");
        let card = card_bounds(cx, &id);
        for theme in Theme::ALL {
            view.update(cx, |view, cx| view.set_page_theme(theme, cx));
            settle(&view, cx);
            let again = card_bounds(cx, &id);
            assert_eq!(again, card, "{mode:?} {theme:?}: the card stays put");
            // Note colours are paper on the page: the theme never recolours them.
            assert_eq!(spot(&view, &id, cx).3, Hue::Apricot, "{mode:?} {theme:?}");
        }
        view.update(cx, |view, cx| view.set_page_theme(Theme::Light, cx));
        assert_eq!(
            view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().all().len()),
            before + 1
        );
        view.update(cx, |view, cx| view.retire(cx));
        cx.run_until_parked();
    }
}
