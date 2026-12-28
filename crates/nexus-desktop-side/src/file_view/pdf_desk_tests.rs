//! Loose notes on the desk in a real window: made on the ground with the Note tool or from the card menu, typed in,
//! held in the view while the pages scroll and the pane narrows, dragged on the desk and onto a page, sharing the pile
//! with lifted notes, saved and opened again, and Esc in the cards' order.

use core::prelude::v1::test;

use super::super::pdf_cards::{DeletePdfNote, EditPdfNote, NOTE_KEYS_CONTEXT, NOTE_TOOL_KEYS, PdfNoteTool};
use super::super::pdf_lift::{LIFT_KEYS, LiftPdfNote, desk_of};
use super::super::pdf_marks::MarkupTool;
use super::super::{Body, FileView, FileViewState, ReadMode, State};
use super::*;
use crate::pdf_layout::Zoom;
use crate::pdf_notes::{Hue, Note};
use gpui_kit::{Entity, KeyBinding, Modifiers, MouseButton, TestAppContext, VisualTestContext, WindowAppearance};

/// Own only this fixture's directory.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus desk notes {}", uuid::Uuid::new_v4()));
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
        // The note keys, as the app binds them (`main.rs`).
        cx.bind_keys([
            KeyBinding::new(NOTE_TOOL_KEYS, PdfNoteTool, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("enter", EditPdfNote, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new("backspace", DeletePdfNote, Some(NOTE_KEYS_CONTEXT)),
            KeyBinding::new(LIFT_KEYS, LiftPdfNote, Some(NOTE_KEYS_CONTEXT)),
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

/// Open the fixture in a window 900 by 700, in `mode`.
fn open<'a>(
    dir: &TempDir,
    mode: ReadMode,
    cx: &'a mut TestAppContext,
) -> (Entity<FileView>, &'a mut VisualTestContext) {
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
    settle(&view, cx);
    set_mode(&view, mode, cx);
    (view, cx)
}

fn set_mode(view: &Entity<FileView>, mode: ReadMode, cx: &mut VisualTestContext) {
    if view.update(cx, |view, _| pdf_of(view).mode) != mode {
        view.update(cx, |view, cx| view.set_mode(mode, cx));
        settle(view, cx);
    }
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
    cx.run_until_parked();
}

/// Zoom the canvas to `scale`: at half size, the pages leave the desk room beside them in a 900 px window.
fn zoom(view: &Entity<FileView>, scale: f32, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.zoom_canvas(Zoom::Scale(scale), None, cx));
    settle(view, cx);
}

fn bounds(cx: &mut VisualTestContext, name: String) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.into_boxed_str()))
}

fn card_bounds(cx: &mut VisualTestContext, id: &NoteId) -> Option<Bounds<Pixels>> {
    bounds(cx, format!("pdf-note-{}", id.0))
}

fn lifted_bounds(cx: &mut VisualTestContext, id: &NoteId) -> Option<Bounds<Pixels>> {
    bounds(cx, format!("pdf-desk-note-{}", id.0))
}

fn note(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> Note {
    view.update(cx, |view, _| {
        pdf_of(view)
            .notes
            .notes
            .as_ref()
            .unwrap()
            .get(id)
            .cloned()
            .expect("the note")
    })
}

/// The loose note `id`'s place on the desk, as kept.
fn desk_spot(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> DeskSpot {
    match note(view, id, cx).kind {
        Kind::Desk { at } => at,
        other => panic!("expected a desk note, found {other:?}"),
    }
}

fn selected(view: &Entity<FileView>, cx: &mut VisualTestContext) -> Option<NoteId> {
    view.update(cx, |view, _| pdf_of(view).notes.selected.clone())
}

fn editing(view: &Entity<FileView>, cx: &mut VisualTestContext) -> Option<NoteId> {
    view.update(cx, |view, _| pdf_of(view).notes.editing().cloned())
}

fn takes_escape(view: &Entity<FileView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).pdf_takes_escape(window, cx))
}

fn count(view: &Entity<FileView>, cx: &mut VisualTestContext) -> usize {
    view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().all().len())
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.
}

fn same(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    near(f32::from(a.origin.x), f32::from(b.origin.x))
        && near(f32::from(a.origin.y), f32::from(b.origin.y))
        && near(f32::from(a.size.width), f32::from(b.size.width))
        && near(f32::from(a.size.height), f32::from(b.size.height))
}

fn a11y_tree(view: &Entity<FileView>, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.force_a11y_active());
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    cx.update(|window, _| window.debug_a11y_tree_json()).unwrap_or_default()
}

/// N, then a click `by` pixels into the ground beside the pages: the new loose note's id, typed in.
fn make_on_the_ground(view: &Entity<FileView>, by: (f32, f32), cx: &mut VisualTestContext) -> NoteId {
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    assert_eq!(view.update(cx, |view, _| pdf_of(view).notes.tool), MarkupTool::Note);
    let ground = cx.debug_bounds("pdf-desk-catcher").expect("the ground takes the click");
    cx.simulate_click(ground.origin + point(px(by.0), px(by.1)), Modifiers::none());
    cx.run_until_parked();
    selected(view, cx).expect("the new note is selected")
}

/// N, then a click `by` pixels into page 1, typing `words`, then Esc: the new note's id, selected.
fn stick(view: &Entity<FileView>, by: (f32, f32), words: &str, cx: &mut VisualTestContext) -> NoteId {
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    let page = cx.debug_bounds("pdf-note-catcher-1").expect("page 1 takes the click");
    cx.simulate_click(page.origin + point(px(by.0), px(by.1)), Modifiers::none());
    cx.run_until_parked();
    let id = selected(view, cx).expect("the new note is selected");
    cx.simulate_input(words);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    id
}

/// Drag from `from` by `by` pixels, the button held.
fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, by: (f32, f32)) {
    let to = from + point(px(by.0), px(by.1));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(
        from + point(px(by.0 / 2.), px(by.1 / 2.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

/// A loose note made on the ground and let go of with its `words`.
fn loose(view: &Entity<FileView>, words: &str, cx: &mut VisualTestContext) -> NoteId {
    let id = make_on_the_ground(view, (24., 120.), cx);
    cx.simulate_input(words);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    id
}

#[gpui_kit::test]
fn a_click_on_the_ground_with_the_note_tool_makes_a_desk_note_open_to_type_in(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    let ground = cx.debug_bounds("pdf-desk-catcher").expect("the ground takes the click");
    let click = ground.origin + point(px(24.), px(120.));
    cx.simulate_click(click, Modifiers::none());
    cx.run_until_parked();

    let id = selected(&view, cx).expect("the new note is selected");
    assert!(
        matches!(note(&view, &id, cx).kind, Kind::Desk { .. }),
        "tied to no page"
    );
    assert_eq!(count(&view, cx), 1);
    assert_eq!(editing(&view, cx).as_ref(), Some(&id), "open to type in");
    assert_eq!(
        view.update(cx, |view, _| pdf_of(view).notes.tool),
        MarkupTool::None,
        "the tool places one note"
    );
    assert!(cx.debug_bounds("pdf-desk-catcher").is_none());
    let card = card_bounds(cx, &id).expect("the card shows");
    assert!(
        near(f32::from(card.origin.x), f32::from(click.x)),
        "at the click: {card:?}"
    );
    assert!(cx.debug_bounds("pdf-note-strip").is_some(), "with its strip");
    cx.simulate_input("Ask about the prior");
    assert_eq!(note(&view, &id, cx).card.unwrap().text, "Ask about the prior");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let tree = a11y_tree(&view, cx);
    assert!(tree.contains("Desk note: Ask about the prior"), "{tree}");
}

#[gpui_kit::test]
fn a_desk_note_stays_put_while_the_pages_scroll(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = loose(&view, "stays", cx);
    let before = card_bounds(cx, &id).expect("the card");
    let desk = desk_of_view(&view, cx);
    view.update(cx, |view, _| {
        pdf_of(view).canvas.as_ref().unwrap().scroll_to((0., 300.));
    });
    settle(&view, cx);
    let scrolled = view.update(cx, |view, _| pdf_of(view).canvas.as_ref().unwrap().scrolled());
    assert!(scrolled.1 > 100., "the pages scrolled: {scrolled:?}");
    assert!(same(card_bounds(cx, &id).expect("still there"), before));
    assert_eq!(desk_of_view(&view, cx).view, desk.view);
}

fn desk_of_view(view: &Entity<FileView>, cx: &mut VisualTestContext) -> super::super::pdf_desk_place::Desk {
    view.update(cx, |view, _| desk_of(pdf_of(view)).expect("the desk"))
}

#[gpui_kit::test]
fn a_desk_note_is_kept_on_the_ground_when_the_pane_narrows_and_returns_when_it_widens(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = make_on_the_ground(&view, (110., 120.), cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let put = desk_spot(&view, &id, cx);
    let wide = card_bounds(cx, &id).expect("the card");

    cx.simulate_resize(gpui_kit::size(gpui_kit::px(640.), gpui_kit::px(700.)));
    settle(&view, cx);
    let narrow = card_bounds(cx, &id).expect("still on the ground");
    let desk = desk_of_view(&view, cx);
    assert!(f32::from(narrow.right()) <= 640. - 1., "inside the view: {narrow:?}");
    assert!(
        f32::from(narrow.left()) >= desk.pages_right,
        "clear of the pages ({}): {narrow:?}",
        desk.pages_right
    );
    assert_eq!(desk_spot(&view, &id, cx), put, "what was put is kept");

    cx.simulate_resize(gpui_kit::size(gpui_kit::px(900.), gpui_kit::px(700.)));
    settle(&view, cx);
    assert!(
        same(card_bounds(cx, &id).expect("back"), wide),
        "it returns with the ground"
    );
}

#[gpui_kit::test]
fn a_desk_note_dragged_moves_on_the_desk_and_esc_mid_drag_leaves_it(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = loose(&view, "move me", cx);
    let at = desk_spot(&view, &id, cx);
    let card = card_bounds(cx, &id).unwrap();

    // Esc during the drag: it stays.
    cx.simulate_mouse_down(card.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(
        card.center() + point(px(0.), px(80.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(takes_escape(&view, cx), "a drag keeps Esc");
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(
        card.center() + point(px(0.), px(80.)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert_eq!(desk_spot(&view, &id, cx), at, "the cancelled drag left it");

    drag(cx, card.center(), (0., 60.));
    let moved = desk_spot(&view, &id, cx);
    assert!(
        near(moved.y, at.y + 60.) && near(moved.x, at.x),
        "{moved:?} from {at:?}"
    );
    assert_eq!(editing(&view, cx), None, "a drag opens nothing");
    assert_eq!(selected(&view, cx).as_ref(), Some(&id));
    let after = card_bounds(cx, &id).unwrap();
    assert!(
        near(f32::from(after.origin.y), f32::from(card.origin.y) + 60.),
        "{after:?}"
    );

    // A click without a drag types in it.
    cx.simulate_click(after.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(editing(&view, cx).as_ref(), Some(&id));
}

#[gpui_kit::test]
fn a_desk_note_dropped_on_a_page_becomes_a_spot_note_there(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = loose(&view, "to the page", cx);
    let card = card_bounds(cx, &id).unwrap();
    let desk = desk_of_view(&view, cx);
    let by = -(f32::from(card.left()) - desk.pages_right + 120.);
    drag(cx, card.center(), (by, 0.));

    let dropped = note(&view, &id, cx);
    let Kind::Spot { at } = dropped.kind else {
        panic!("a spot note, found {:?}", dropped.kind);
    };
    assert_eq!(at.page, 1);
    assert_eq!(dropped.lifted, None);
    assert_eq!(
        dropped.card.as_ref().unwrap().text,
        "to the page",
        "its words come along"
    );
    // Its top left is where the card's was dropped, at the page's scale.
    let landed = card_bounds(cx, &id).expect("on its page now");
    assert!(
        near(f32::from(landed.left()), f32::from(card.left()) + by),
        "{landed:?} from {card:?}"
    );
    assert!(lifted_bounds(cx, &id).is_none());
}

#[gpui_kit::test]
fn a_lifted_note_dragged_back_onto_its_page_is_put_back_at_the_drop_point(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = stick(&view, (40., 60.), "home", cx);
    let Kind::Spot { at: old } = note(&view, &id, cx).kind else {
        panic!("a spot");
    };
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    let lifted = lifted_bounds(cx, &id).expect("on the desk");
    let desk = desk_of_view(&view, cx);
    let by = -(f32::from(lifted.left()) - desk.pages_right + 150.);
    drag(cx, lifted.center(), (by, 40.));

    let back = note(&view, &id, cx);
    assert_eq!(back.lifted, None, "put back");
    let Kind::Spot { at } = back.kind else {
        panic!("a spot");
    };
    assert_eq!(at.page, 1);
    assert!(
        at.x > old.x + 50.,
        "the drop point is its new home: {at:?} from {old:?}"
    );
    assert!(lifted_bounds(cx, &id).is_none());
    assert!(card_bounds(cx, &id).is_some(), "on its page again");
}

#[gpui_kit::test]
fn lifted_and_desk_notes_share_the_pile_when_the_ground_is_narrow(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    // Fit width: the pages leave no ground.
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    let lifted = stick(&view, (60., 80.), "lifted", cx);
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert!(cx.debug_bounds("pdf-desk-catcher").is_none(), "no ground to click on");
    view.update_in(cx, |view, window, cx| view.new_desk_note(window, cx));
    cx.run_until_parked();
    let loose = selected(&view, cx).expect("the new note");
    assert!(matches!(note(&view, &loose, cx).kind, Kind::Desk { .. }));
    assert!(cx.debug_bounds("pdf-desk-pile").is_some(), "in the pile");
    let tree = a11y_tree(&view, cx);
    assert!(tree.contains("Desk, 2 notes"), "{tree}");
    // The pile opened to show the new note, typed in, beside the lifted one.
    assert!(card_bounds(cx, &loose).is_some(), "the desk note is in the open pile");
    assert!(lifted_bounds(cx, &lifted).is_some(), "with the lifted one");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(card_bounds(cx, &loose).is_none(), "Esc closes the pile");
}

#[gpui_kit::test]
fn the_card_menus_new_desk_note_makes_a_note_down_the_desks_column(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let spot = stick(&view, (40., 60.), "page", cx);
    let card = card_bounds(cx, &spot).unwrap();
    cx.simulate_mouse_down(card.center(), MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(card.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let item = cx.debug_bounds("pdf-new-desk-note").expect("New desk note in the menu");
    cx.simulate_click(item.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(count(&view, cx), 2);
    let id = selected(&view, cx).expect("the new note");
    assert!(matches!(note(&view, &id, cx).kind, Kind::Desk { .. }));
    assert_eq!(editing(&view, cx).as_ref(), Some(&id));
    let made = card_bounds(cx, &id).expect("on the ground");
    assert!(
        f32::from(made.left()) > desk_of_view(&view, cx).pages_right,
        "beside the pages: {made:?}"
    );
    assert!(cx.debug_bounds("pdf-note-menu").is_none(), "the menu closes");
}

#[gpui_kit::test]
fn a_desk_note_is_recoloured_from_its_strip_and_deleted_with_backspace(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = make_on_the_ground(&view, (24., 140.), cx);
    let iris = cx.debug_bounds("pdf-note-hue-iris").expect("the strip's colours");
    cx.simulate_click(iris.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(note(&view, &id, cx).hue, Hue::Iris);
    assert!(cx.debug_bounds("pdf-note-pen").is_some() && cx.debug_bounds("pdf-note-eraser").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert_eq!(count(&view, cx), 0, "deleted");
    assert!(card_bounds(cx, &id).is_none());
}

#[gpui_kit::test]
fn a_desk_note_is_saved_with_the_pdfs_notes_and_comes_back_when_it_opens_again(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (id, kept) = {
        let (view, cx) = open(&dir, ReadMode::Continuous, cx);
        zoom(&view, 0.5, cx);
        let id = loose(&view, "kept on the desk", cx);
        view.update(cx, |view, cx| view.recolour_note(&id, Hue::Mint, cx));
        let kept = note(&view, &id, cx);
        // Closing saves at once.
        view.update(cx, |view, cx| view.retire(cx));
        cx.run_until_parked();
        (id, kept)
    };
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    assert_eq!(count(&view, cx), 1);
    let again = note(&view, &id, cx);
    assert_eq!((again.kind, again.hue), (kept.kind, Hue::Mint));
    assert_eq!(again.card.unwrap().text, "kept on the desk");
    zoom(&view, 0.5, cx);
    assert!(card_bounds(cx, &id).is_some(), "on the desk again");
}

#[gpui_kit::test]
fn escape_ends_typing_on_a_desk_note_then_lets_it_go_as_for_any_card(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    assert!(!takes_escape(&view, cx));
    let id = make_on_the_ground(&view, (24., 120.), cx);
    assert!(takes_escape(&view, cx), "typing keeps Esc");
    cx.simulate_input("kept");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!((editing(&view, cx), selected(&view, cx).as_ref()), (None, Some(&id)));
    assert_eq!(note(&view, &id, cx).card.unwrap().text, "kept");
    assert!(takes_escape(&view, cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(selected(&view, cx), None);
    assert!(!takes_escape(&view, cx));
    // The Note tool in hand is put down before a note is let go: Esc with it and nothing else.
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    assert!(cx.debug_bounds("pdf-desk-catcher").is_some());
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("pdf-desk-catcher").is_none());
    assert_eq!(count(&view, cx), 1, "no note was made");
}

#[gpui_kit::test]
fn desk_notes_are_made_and_shown_in_continuous_book_and_one_page(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    for (n, mode) in [ReadMode::Continuous, ReadMode::Book, ReadMode::OnePage]
        .into_iter()
        .enumerate()
    {
        let (view, cx) = open(&dir, mode, cx);
        if mode != ReadMode::OnePage {
            zoom(&view, 0.5, cx);
        }
        let before = count(&view, cx);
        let desk = desk_of_view(&view, cx);
        let id = if desk.has_room(100.) {
            // Below the notes made in the layouts before, which are saved with the PDF.
            make_on_the_ground(&view, (20., 20. + 150. * n as f32), cx)
        } else {
            // One page at a time fits the pane's width: its desk is the pile, and the menu makes the note.
            assert_eq!(mode, ReadMode::OnePage, "{desk:?}");
            view.update_in(cx, |view, window, cx| view.new_desk_note(window, cx));
            cx.run_until_parked();
            selected(&view, cx).expect("the new note")
        };
        cx.simulate_input("here");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(count(&view, cx), before + 1, "{mode:?}");
        assert!(matches!(note(&view, &id, cx).kind, Kind::Desk { .. }), "{mode:?}");
        assert!(card_bounds(cx, &id).is_some(), "{mode:?}: on the ground");
        view.update(cx, |view, cx| view.retire(cx));
        cx.run_until_parked();
    }
}
