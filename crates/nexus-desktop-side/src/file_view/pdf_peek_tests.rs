//! Peeking through notes and lifting them off in a real window: the hover dwell, ⌥, the card being typed in, L, a drag
//! off the page, the menus and Put back, the outline left at home, the pile in a narrow pane, and the exact return
//! across zoom, layout and reopening.

use core::prelude::v1::test;

use super::super::pdf_cards::{DeletePdfNote, EditPdfNote, NOTE_KEYS_CONTEXT, NOTE_TOOL_KEYS, PdfNoteTool};
use super::super::pdf_lift::{LIFT_KEYS, LiftPdfNote};
use super::super::pdf_marks::MarkupTool;
use super::super::{Body, FileView, FileViewState, ReadMode, State};
use super::*;
use crate::pdf_layout::Zoom;
use crate::pdf_notes::{DeskSpot, Kind};
use gpui_kit::{Entity, KeyBinding, Modifiers, MouseButton, TestAppContext, VisualTestContext, WindowAppearance};

/// Own only this fixture's directory.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus note peek {}", uuid::Uuid::new_v4()));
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

fn home_bounds(cx: &mut VisualTestContext, id: &NoteId) -> Option<Bounds<Pixels>> {
    bounds(cx, format!("pdf-note-home-{}", id.0))
}

fn desk_bounds(cx: &mut VisualTestContext, id: &NoteId) -> Option<Bounds<Pixels>> {
    bounds(cx, format!("pdf-desk-note-{}", id.0))
}

fn peeked(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> bool {
    view.update(cx, |view, _| pdf_of(view).notes.peeks(id))
}

fn lifted(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> Option<DeskSpot> {
    view.update(cx, |view, _| {
        pdf_of(view)
            .notes
            .notes
            .as_ref()
            .unwrap()
            .get(id)
            .expect("the note")
            .lifted
    })
}

/// The note `id`'s home: its page and point, as kept.
fn home(view: &Entity<FileView>, id: &NoteId, cx: &mut VisualTestContext) -> (usize, f32, f32) {
    view.update(cx, |view, _| {
        let note = pdf_of(view)
            .notes
            .notes
            .as_ref()
            .unwrap()
            .get(id)
            .cloned()
            .expect("the note");
        let Kind::Spot { at } = note.kind else {
            panic!("a card stuck on a page");
        };
        (at.page, at.x, at.y)
    })
}

fn selected(view: &Entity<FileView>, cx: &mut VisualTestContext) -> Option<NoteId> {
    view.update(cx, |view, _| pdf_of(view).notes.selected.clone())
}

fn takes_escape(view: &Entity<FileView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).pdf_takes_escape(window, cx))
}

/// N, then a click `by` pixels into page 1, typing `words`, then Esc: the new note's id, selected.
fn stick(view: &Entity<FileView>, by: (f32, f32), words: &str, cx: &mut VisualTestContext) -> NoteId {
    cx.simulate_keystrokes("n");
    cx.run_until_parked();
    assert_eq!(view.update(cx, |view, _| pdf_of(view).notes.tool), MarkupTool::Note);
    let page = bounds(cx, "pdf-note-catcher-1".into()).expect("page 1 takes the click");
    cx.simulate_click(page.origin + point(px(by.0), px(by.1)), Modifiers::none());
    cx.run_until_parked();
    let id = selected(view, cx).expect("the new note is selected");
    cx.simulate_input(words);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(view.update(cx, |view, _| pdf_of(view).notes.editing().cloned()), None);
    id
}

/// Rest the pointer at `at` for `rest`.
fn rest(cx: &mut VisualTestContext, at: Point<Pixels>, rest: std::time::Duration) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    cx.executor().advance_clock(rest);
    cx.run_until_parked();
}

fn same(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    let near = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b)).abs() < 0.01;
    near(a.origin.x, b.origin.x)
        && near(a.origin.y, b.origin.y)
        && near(a.size.width, b.size.width)
        && near(a.size.height, b.size.height)
}

fn a11y_tree(view: &Entity<FileView>, cx: &mut VisualTestContext) -> String {
    cx.update(|window, _| window.force_a11y_active());
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    cx.update(|window, _| window.debug_a11y_tree_json()).unwrap_or_default()
}

#[gpui_kit::test]
fn resting_the_pointer_on_a_note_fades_it_after_the_dwell_and_not_before(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    let id = stick(&view, (60., 80.), "a step", cx);
    let card = card_bounds(cx, &id).expect("the card");
    let off = card.origin + point(px(-30.), card.size.height + px(60.));
    rest(cx, off, std::time::Duration::from_millis(400));

    // A pass over it, shorter than the dwell, never fades it.
    rest(cx, card.center(), PEEK_DWELL - std::time::Duration::from_millis(50));
    assert!(!peeked(&view, &id, cx), "not before the dwell");
    rest(cx, off, PEEK_DWELL * 2);
    assert!(!peeked(&view, &id, cx), "a pass does not blink it");

    // Resting on it fades it once the dwell is over.
    rest(cx, card.center(), PEEK_DWELL - std::time::Duration::from_millis(50));
    assert!(!peeked(&view, &id, cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(60));
    cx.run_until_parked();
    assert!(peeked(&view, &id, cx), "after {PEEK_DWELL:?} on it");
    // Its place still shows: the edge is drawn at the card.
    let edge = bounds(cx, format!("pdf-note-edge-{}", id.0)).expect("the edge");
    assert!(same(edge, card_bounds(cx, &id).unwrap()), "{edge:?}");

    // Leaving it brings it back.
    rest(cx, off, std::time::Duration::ZERO);
    assert!(!peeked(&view, &id, cx));
}

#[gpui_kit::test]
fn the_note_being_typed_in_stays_solid_under_the_pointer_and_under_option(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    let other = stick(&view, (60., 80.), "other", cx);
    let typed = stick(&view, (60., 300.), "typed", cx);
    view.update_in(cx, |view, window, cx| view.start_editing(&typed, window, cx));
    cx.run_until_parked();
    let card = card_bounds(cx, &typed).expect("the card typed in");
    rest(cx, card.center(), PEEK_DWELL * 3);
    assert!(!peeked(&view, &typed, cx), "the pointer on it");
    cx.simulate_modifiers_change(Modifiers::alt());
    cx.run_until_parked();
    assert!(!peeked(&view, &typed, cx), "⌥ held");
    assert!(peeked(&view, &other, cx), "the others peek");
    cx.simulate_modifiers_change(Modifiers::none());
    cx.run_until_parked();
    assert!(!peeked(&view, &other, cx));
}

#[gpui_kit::test]
fn holding_option_fades_every_note_on_the_pages_shown_and_letting_go_restores_them(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    let first = stick(&view, (60., 80.), "first", cx);
    let second = stick(&view, (260., 300.), "second", cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(selected(&view, cx), None);
    assert!(!peeked(&view, &first, cx) && !peeked(&view, &second, cx));

    cx.simulate_modifiers_change(Modifiers::alt());
    cx.run_until_parked();
    assert!(peeked(&view, &first, cx) && peeked(&view, &second, cx), "every note");
    // A press with ⌥ held goes through a card to the page: the card is not taken.
    let card = card_bounds(cx, &first).unwrap();
    cx.simulate_mouse_down(card.center(), MouseButton::Left, Modifiers::alt());
    cx.simulate_mouse_up(card.center(), MouseButton::Left, Modifiers::alt());
    cx.run_until_parked();
    assert_eq!(selected(&view, cx), None, "the press went to the page");

    cx.simulate_modifiers_change(Modifiers::none());
    cx.run_until_parked();
    assert!(!peeked(&view, &first, cx) && !peeked(&view, &second, cx), "restored");
}

#[gpui_kit::test]
fn l_lifts_the_selected_note_to_the_desk_leaving_its_spot_outlined_and_l_again_puts_it_back(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = stick(&view, (40., 60.), "Gaussian, fixed σ", cx);
    let card = card_bounds(cx, &id).expect("the card");
    let kept = home(&view, &id, cx);
    assert_eq!(selected(&view, cx).as_ref(), Some(&id));

    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert!(lifted(&view, &id, cx).is_some(), "lifted");
    assert_eq!(home(&view, &id, cx), kept, "its home is untouched");
    assert!(card_bounds(cx, &id).is_none(), "off the page");
    let outline = home_bounds(cx, &id).expect("its spot outlined");
    assert!(same(outline, card), "{outline:?} at {card:?}");
    let desk = desk_bounds(cx, &id).expect("on the desk");
    assert!(desk.left() > outline.right(), "beside the pages: {desk:?}");
    assert!(cx.debug_bounds("pdf-put-back").is_some(), "with Put back under it");
    let tree = a11y_tree(&view, cx);
    assert!(tree.contains("Lifted note from page 1: Gaussian, fixed σ"), "{tree}");
    assert!(tree.contains("Put back"), "{tree}");

    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert_eq!(lifted(&view, &id, cx), None, "put back");
    assert_eq!(home(&view, &id, cx), kept);
    assert!(same(card_bounds(cx, &id).expect("back on the page"), card));
    assert!(home_bounds(cx, &id).is_none() && desk_bounds(cx, &id).is_none());
}

#[gpui_kit::test]
fn a_note_dragged_off_its_page_lifts_to_the_desk_and_escape_mid_drag_leaves_it_home(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = stick(&view, (40., 60.), "drag me", cx);
    let kept = home(&view, &id, cx);
    let card = card_bounds(cx, &id).unwrap();
    let ground = point(px(820.), card.center().y);

    // Esc while it is dragged off: it stays home.
    cx.simulate_mouse_down(card.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(ground, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
    assert!(takes_escape(&view, cx), "a drag keeps Esc");
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(ground, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(lifted(&view, &id, cx), None, "the cancelled drag left it home");
    assert_eq!(home(&view, &id, cx), kept);

    // Dropped beside the pages: lifted there.
    cx.simulate_mouse_down(card.center(), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_move(
        card.center() + point(px(100.), px(0.)),
        Some(MouseButton::Left),
        Modifiers::none(),
    );
    cx.run_until_parked();
    cx.simulate_mouse_move(ground, Some(MouseButton::Left), Modifiers::none());
    cx.run_until_parked();
    cx.simulate_mouse_up(ground, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(lifted(&view, &id, cx).is_some(), "lifted by the drag");
    assert_eq!(home(&view, &id, cx), kept, "its home is untouched");
    let desk = desk_bounds(cx, &id).expect("on the desk");
    assert!(
        (f32::from(desk.center().y) - f32::from(ground.y)).abs() < 1.,
        "where it was dropped: {desk:?}"
    );
    assert!(home_bounds(cx, &id).is_some());

    // Put back, from its pill.
    let pill = cx.debug_bounds("pdf-put-back").expect("Put back");
    cx.simulate_click(pill.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(lifted(&view, &id, cx), None);
    assert!(same(card_bounds(cx, &id).unwrap(), card), "exactly where it was");
}

#[gpui_kit::test]
fn the_cards_menu_lifts_it_off_and_the_desk_cards_menu_puts_it_back(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    let id = stick(&view, (40., 60.), "menu", cx);
    let card = card_bounds(cx, &id).unwrap();
    cx.simulate_mouse_down(card.center(), MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(card.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let lift = cx.debug_bounds("pdf-note-lift").expect("Lift off in its menu");
    cx.simulate_click(lift.center(), Modifiers::none());
    cx.run_until_parked();
    assert!(lifted(&view, &id, cx).is_some());
    assert!(cx.debug_bounds("pdf-note-menu").is_none(), "the menu closes");

    let desk = desk_bounds(cx, &id).expect("on the desk");
    cx.simulate_mouse_down(desk.center(), MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(desk.center(), MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("pdf-note-lift").is_none());
    let back = cx.debug_bounds("pdf-note-put-back").expect("Put back in its menu");
    cx.simulate_click(back.center(), Modifiers::none());
    cx.run_until_parked();
    assert_eq!(lifted(&view, &id, cx), None);
    assert!(same(card_bounds(cx, &id).unwrap(), card));
}

#[gpui_kit::test]
fn put_back_returns_a_note_to_its_exact_point_across_zoom_and_every_layout(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    let id = stick(&view, (97.3, 141.7), "exact", cx);
    let kept = home(&view, &id, cx);
    let size = view.update(cx, |view, _| {
        pdf_of(view)
            .notes
            .notes
            .as_ref()
            .unwrap()
            .get(&id)
            .unwrap()
            .card
            .as_ref()
            .unwrap()
            .size
    });
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert!(lifted(&view, &id, cx).is_some());
    for (mode, scale_to) in [
        (ReadMode::Continuous, Some(1.5)),
        (ReadMode::Continuous, Some(0.75)),
        (ReadMode::Book, None),
        (ReadMode::Book, Some(1.25)),
        (ReadMode::OnePage, None),
        (ReadMode::Continuous, None),
    ] {
        set_mode(&view, mode, cx);
        if let Some(to) = scale_to {
            zoom(&view, to, cx);
        }
        let shown = scale(&view, cx);
        assert_eq!(
            home(&view, &id, cx),
            kept,
            "{mode:?} {shown}: never touched while lifted"
        );
        let outline = home_bounds(cx, &id).unwrap_or_else(|| panic!("{mode:?} {shown}: the outline"));
        // At the page's scale (laid out to the pixel grid).
        assert!(
            (f32::from(outline.size.width) - size[0] * shown).abs() < 1.,
            "{mode:?}: {outline:?} at {shown}"
        );
        // Put back lands on the outline exactly, then it lifts again for the next.
        view.update(cx, |view, cx| view.put_back_note(&id, cx));
        cx.run_until_parked();
        let card = card_bounds(cx, &id).unwrap_or_else(|| panic!("{mode:?}: back on the page"));
        assert!(same(card, outline), "{mode:?} {shown}: {card:?} on {outline:?}");
        assert_eq!(home(&view, &id, cx), kept);
        view.update_in(cx, |view, window, cx| view.lift_note(&id, None, window, cx));
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn a_lifted_note_stays_lifted_when_the_pdf_opens_again(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (id, spot, kept) = {
        let (view, cx) = open(&dir, ReadMode::Continuous, cx);
        zoom(&view, 0.5, cx);
        let id = stick(&view, (40., 60.), "kept", cx);
        cx.simulate_keystrokes("l");
        cx.run_until_parked();
        let spot = lifted(&view, &id, cx).expect("lifted");
        let kept = home(&view, &id, cx);
        // Closing saves at once.
        view.update(cx, |view, cx| view.retire(cx));
        cx.run_until_parked();
        (id, spot, kept)
    };
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    assert_eq!(lifted(&view, &id, cx), Some(spot), "still lifted, where it lay");
    assert_eq!(home(&view, &id, cx), kept);
    assert!(home_bounds(cx, &id).is_some(), "its spot outlined");
    assert!(card_bounds(cx, &id).is_none());
    assert!(
        desk_bounds(cx, &id).is_some() || cx.debug_bounds("pdf-desk-pile").is_some(),
        "on the desk"
    );
}

#[gpui_kit::test]
fn a_narrow_ground_keeps_lifted_notes_in_the_desk_pile_which_opens_and_closes(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    // Fit width: the pages leave no room beside them.
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    let id = stick(&view, (60., 80.), "piled", cx);
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert!(lifted(&view, &id, cx).is_some());
    let pile = cx.debug_bounds("pdf-desk-pile").expect("the pile");
    assert!(desk_bounds(cx, &id).is_none(), "waiting in the pile");
    let tree = a11y_tree(&view, cx);
    assert!(tree.contains("Desk, 1 lifted note"), "{tree}");

    cx.simulate_click(pile.center(), Modifiers::none());
    cx.run_until_parked();
    let desk = desk_bounds(cx, &id).expect("the pile opens");
    assert!(desk.right() <= pile.right() + px(1.), "down the view's right edge");
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
    assert!(takes_escape(&view, cx), "the open pile keeps Esc");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(desk_bounds(cx, &id).is_none(), "Esc closes it");

    // Zoomed out, the ground has room: the note lies beside the pages.
    zoom(&view, 0.5, cx);
    assert!(cx.debug_bounds("pdf-desk-pile").is_none());
    assert!(desk_bounds(cx, &id).is_some());
}

#[gpui_kit::test]
fn a_passage_notes_card_peeks_and_lifts_as_a_card_stuck_on_a_page_does(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(
        dir.0.join("paper.pdf"),
        crate::pdf::tests::pdf_pages(&[
            "BT /F1 12 Tf 72 700 Td (Shallow networks can approximate any function.) Tj ET",
            "BT /F1 12 Tf 72 700 Td (Deep ones generalize better.) Tj ET",
        ]),
    )
    .unwrap();
    let (view, cx) = open(&dir, ReadMode::Continuous, cx);
    zoom(&view, 0.5, cx);
    // Its first page's text, then a note on the passage "Shallow networks" (its card under the line).
    for _ in 0..200 {
        let read = view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_mut().unwrap();
            canvas.engine.text(0);
            canvas.texts.contains_key(&0)
        });
        if read {
            break;
        }
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    view.update_in(cx, |view, window, cx| {
        let canvas = pdf_of(view).canvas.as_mut().unwrap();
        canvas.selection = Some((
            crate::reader::Mark { page: 0, glyph: 0 },
            crate::reader::Mark { page: 0, glyph: 15 },
        ));
        assert!(view.highlight_selection(Some(crate::pdf_notes::Hue::Mint), true, window, cx));
        cx.notify();
    });
    settle(&view, cx);
    let id = view.update(cx, |view, _| {
        pdf_of(view).notes.notes.as_ref().unwrap().all()[0].id.clone()
    });
    // Words on its card (a card left empty is a highlight again), then typing ends.
    cx.simulate_input("deep vs shallow");
    view.update_in(cx, |view, window, cx| {
        view.stop_editing(true, window, cx);
        view.focus_pdf(window, cx);
    });
    settle(&view, cx);
    assert!(
        matches!(
            view.update(cx, |view, _| pdf_of(view).notes.notes.as_ref().unwrap().all()[0]
                .kind
                .clone()),
            Kind::Passage(_)
        ),
        "a passage note"
    );
    let card = card_bounds(cx, &id).expect("the passage's card, drawn as any card");

    // Resting on it peeks through it.
    let off = card.origin + point(px(-30.), card.size.height + px(60.));
    rest(cx, off, std::time::Duration::from_millis(400));
    rest(cx, card.center(), PEEK_DWELL * 2);
    assert!(peeked(&view, &id, cx), "after {PEEK_DWELL:?} on it");
    rest(cx, off, std::time::Duration::ZERO);

    // L lifts it to the desk; its place under the passage stays outlined; L again puts it back there.
    view.update(cx, |view, _| pdf_of(view).notes.selected = Some(id.clone()));
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert!(lifted(&view, &id, cx).is_some(), "lifted");
    assert!(card_bounds(cx, &id).is_none(), "off the page");
    let outline = home_bounds(cx, &id).expect("its place outlined");
    assert!(same(outline, card), "{outline:?} at {card:?}");
    assert!(desk_bounds(cx, &id).is_some(), "on the desk");
    view.update(cx, |view, _| pdf_of(view).notes.selected = Some(id.clone()));
    cx.simulate_keystrokes("l");
    cx.run_until_parked();
    assert_eq!(lifted(&view, &id, cx), None, "put back");
    assert!(same(card_bounds(cx, &id).expect("back under its passage"), card));
    assert!(home_bounds(cx, &id).is_none() && desk_bounds(cx, &id).is_none());
}
