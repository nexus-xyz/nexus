use core::prelude::v1::test;

use gpui_kit::{TestAppContext, VisualTestContext};

use super::*;
use crate::pdf_notes::{Card, Hue, Kind, Note, NoteId, PagePoint};
use crate::{Place, palette::Palette};

// The rules of flags, without a view.

#[test]
fn a_flag_stands_out_into_the_ground_and_the_rest_lies_on_the_margin_and_never_nearer_the_text_than_four_pixels() {
    // At Fit width the ground is 8 px: 6 px out, the rest on the page's margin.
    let (out, reach) = side_place(8., 8. + 34.7);
    assert_eq!((out, reach), (2., 28.));
    assert!(out + reach <= 8. + 34.7 - TEXT_GAP);
    // The measured grounds and margins: the narrowest margin at a 380 px pane (21 px) and the 5th percentile (28).
    for ground in [8., 54., 245., 365.] {
        for margin in [21., 28., 34.7, 46.5] {
            let (out, reach) = side_place(ground, ground + margin);
            assert!((MIN_REACH..=FLAG_REACH).contains(&reach), "{ground} {margin}: {reach}");
            assert!(out >= 0., "never off the view");
            if ground - EDGE_GAP + margin - TEXT_GAP >= MIN_REACH {
                assert!(
                    out + reach <= ground + margin - TEXT_GAP + 1e-4,
                    "{ground} {margin}: the flag reaches {} past a 4 px gap to the text",
                    out + reach - (ground + margin - TEXT_GAP)
                );
            }
        }
    }
    // A wide ground takes the whole reach and never touches the page's text.
    assert_eq!(side_place(245., 245. + 40.), (217., 28.));
}

#[test]
fn a_flag_never_shrinks_under_twenty_pixels_even_when_the_text_is_close() {
    let (_, reach) = side_place(8., 8. + 2.);
    assert_eq!(reach, MIN_REACH);
    // A page running past the view's edge: the flag stands at the edge itself.
    assert_eq!(side_place(-100., -100. + 34.), (0., MIN_REACH));
}

#[test]
fn a_flag_on_a_page_that_shows_whole_stands_at_its_height_on_the_page_else_on_the_views() {
    // A page 400 px tall at 50 px from the top of an 800 px view: its height share maps onto the page.
    let whole = Rail::of((50., 450.), 800.);
    assert!((whole.top_of(0.5) - (50. + 200. - FLAG_HEIGHT / 2.)).abs() < 1e-3);
    // A page taller than the view below the toolbar (764 px): the share maps onto the view, whatever the scroll.
    for top in [-300., 36., 80.] {
        let rail = Rail::of((top, top + 1000.), 800.);
        assert!((rail.top_of(0.5) - (TOOLBAR + 382. - FLAG_HEIGHT / 2.)).abs() < 1e-3);
    }
    // Always in the view below the toolbar.
    let rail = Rail::of((-300., 900.), 800.);
    assert_eq!(rail.top_of(0.), TOOLBAR + EDGE_GAP);
    assert!(rail.top_of(1.) + FLAG_HEIGHT <= 800.);
}

#[test]
fn flags_at_different_heights_each_stand_at_their_own() {
    let groups = stack(&[(0, 100.), (1, 300.), (2, 500.)], 700.);
    assert_eq!(
        groups.iter().map(|group| group.y).collect::<Vec<_>>(),
        [100., 300., 500.]
    );
    assert!(groups.iter().all(|group| group.members.len() == 1));
}

#[test]
fn a_crowded_flag_is_pushed_down_at_most_one_flag_height_and_past_that_joins_the_flag_above() {
    // 100 is placed; 110 would overlap and is pushed 16 px (within 24) to 126; 130 is pushed 22 px to 152.
    let groups = stack(&[(0, 100.), (1, 110.), (2, 130.), (3, 400.)], 700.);
    assert_eq!(
        groups,
        [
            Group {
                y: 100.,
                members: vec![0]
            },
            Group {
                y: 126.,
                members: vec![1]
            },
            Group {
                y: 152.,
                members: vec![2]
            },
            Group {
                y: 400.,
                members: vec![3]
            },
        ]
    );
    // Three at one height: the second would move 26 px, so it joins the first, and the third with them.
    let groups = stack(&[(0, 100.), (1, 100.), (2, 100.)], 700.);
    assert_eq!(
        groups,
        [Group {
            y: 100.,
            members: vec![0, 1, 2]
        }]
    );
    // The next flag after a stack clears the stack's own top.
    let groups = stack(&[(0, 100.), (1, 100.), (2, 120.)], 700.);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[1].y, 126.);
}

#[test]
fn flags_at_the_bottom_of_the_view_join_the_flag_above_rather_than_leave_it() {
    let lowest = 700.;
    let groups = stack(&[(0, 690.), (1, 700.), (2, 700.)], lowest);
    assert!(groups.iter().all(|group| group.y <= lowest));
    assert_eq!(groups.iter().map(|group| group.members.len()).sum::<usize>(), 3);
}

#[test]
fn stepping_goes_to_the_next_or_previous_note_and_wraps_at_the_ends() {
    let at = |page, down| Spot { page, down };
    let spots = [at(5, 0.), at(8, 0.2), at(8, 0.6), at(20, 0.)];
    let here = at(1, 0.);
    assert_eq!(pick(&spots, here, None, true, true), Some(0));
    assert_eq!(pick(&spots, at(5, 0.), None, true, true), Some(1));
    assert_eq!(pick(&spots, at(8, 0.4), None, true, true), Some(2));
    assert_eq!(pick(&spots, at(8, 0.4), None, false, true), Some(1));
    // At the ends it wraps; with wrapping off it stays.
    assert_eq!(pick(&spots, at(20, 0.), None, true, true), Some(0));
    assert_eq!(pick(&spots, at(5, 0.), None, false, true), Some(3));
    assert_eq!(pick(&spots, at(20, 0.), None, true, false), None);
    assert_eq!(pick(&spots, at(5, 0.), None, false, false), None);
    // Where the last step stopped, the next goes on from that note, though two land on one line.
    let twins = [at(3, 0.), at(3, 0.), at(9, 0.)];
    assert_eq!(pick(&twins, at(3, 0.), Some(0), true, true), Some(1));
    assert_eq!(pick(&twins, at(3, 0.), Some(1), false, true), Some(0));
    assert_eq!(pick(&[], here, None, true, true), None);
}

#[test]
fn a_note_is_told_by_its_words_else_its_quoted_passage_else_its_ink() {
    let spot = |card: Option<Card>| {
        Note::new(
            Kind::Spot {
                at: PagePoint::new(2, 10., 10.),
            },
            Hue::Ice,
            card,
        )
    };
    let said = spot(Some(Card {
        text: "  Check   this\nbound ".into(),
        ..Card::default()
    }));
    assert_eq!(words(&said), ("Check this bound".to_string(), None));
    let empty = spot(None);
    assert_eq!(words(&empty).0, "Empty note");
    let ink = spot(Some(Card {
        ink: pdf_notes_ink(3),
        ..Card::default()
    }));
    assert_eq!(words(&ink).0, "Drawing, 3 strokes");
    assert_eq!(short("abcdef", 3), "abc…");
    assert_eq!(short("abc", 3), "abc");
    assert_eq!(flag_label("62", "Check", 1), "Note on page 62: Check");
    assert_eq!(flag_label("62", "Check", 3), "3 notes, the first on page 62: Check");
}

fn pdf_notes_ink(strokes: usize) -> crate::pdf_notes::Ink {
    crate::pdf_notes::Ink {
        width: 1.5,
        strokes: vec![vec![[1., 1.], [2., 2.]]; strokes],
    }
}

// Flags in a view.

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus flags fixture {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create isolated fixture directory");
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Host;
impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )))
    });
}

fn pdf_of(view: &mut FileView) -> &mut PdfPages {
    view.pdf_mut().expect("a PDF")
}

/// Open `bytes` in a 640 px pane and draw until its canvas has laid the pages out.
fn open(
    host: &gpui_kit::Entity<Host>,
    bytes: Vec<u8>,
    cx: &mut VisualTestContext,
) -> (gpui_kit::Entity<FileView>, TempDir) {
    let dir = TempDir::new();
    std::fs::write(dir.0.join("book.pdf"), bytes).unwrap();
    let place = Place::Here(Ok(crate::code::SessionFolder {
        path: dir.0.clone(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx))
    });
    laid_out(&view, cx);
    (view, dir)
}

/// Draw until the canvas has a layout (after opening, or a change of layout), then a few frames more.
fn laid_out(view: &gpui_kit::Entity<FileView>, cx: &mut VisualTestContext) {
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        let ready = view.update(cx, |view, _| {
            pdf_of(view)
                .canvas
                .as_ref()
                .is_some_and(|canvas| canvas.layout.is_some())
        });
        if ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for _ in 0..3 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
    }
}

fn stick(
    view: &gpui_kit::Entity<FileView>,
    page: usize,
    y: f32,
    hue: Hue,
    words: &str,
    cx: &mut VisualTestContext,
) -> NoteId {
    view.update(cx, |view, cx| {
        let note = Note::new(
            Kind::Spot {
                at: PagePoint::new(page, 50., y),
            },
            hue,
            Some(Card {
                text: words.into(),
                ..Card::default()
            }),
        );
        let id = note.id.clone();
        pdf_of(view).notes.notes.as_mut().expect("loaded").add(note).unwrap();
        cx.notify();
        id
    })
}

fn wait_for_notes(view: &gpui_kit::Entity<FileView>, cx: &mut VisualTestContext) {
    for _ in 0..200 {
        cx.run_until_parked();
        if view.update(cx, |view, _| pdf_of(view).notes.notes.is_some()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the notes never loaded");
}

fn flags_now(view: &gpui_kit::Entity<FileView>, cx: &mut VisualTestContext) -> Vec<Placed> {
    view.update(cx, |view, _| plan(pdf_of(view), (640., 800.)))
}

fn go_to_page(view: &gpui_kit::Entity<FileView>, page: usize, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.go_to(page, cx));
    laid_out(view, cx);
}

#[gpui_kit::test]
fn notes_on_pages_behind_stand_on_the_left_and_notes_ahead_on_the_right_in_their_own_colour(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    let behind = stick(&view, 3, 300., Hue::Mint, "Why does this hold?", cx);
    let ahead = stick(&view, 30, 300., Hue::Ice, "Compare with chapter 7", cx);
    let here = stick(&view, 10, 300., Hue::Orchid, "On the page shown", cx);
    go_to_page(&view, 10, cx);
    let placed = flags_now(&view, cx);
    assert_eq!(
        placed.len(),
        2,
        "the note on the page shown has no flag: its card is on the page"
    );
    let left = placed
        .iter()
        .find(|flag| flag.side == Side::Behind)
        .expect("a flag behind");
    let right = placed
        .iter()
        .find(|flag| flag.side == Side::Ahead)
        .expect("a flag ahead");
    assert_eq!(left.notes, std::slice::from_ref(&behind));
    assert_eq!(right.notes, std::slice::from_ref(&ahead));
    assert!(placed.iter().all(|flag| !flag.notes.contains(&here)));
    assert!(left.x < 40., "on the left edge: {}", left.x);
    assert!(
        right.x + right.reach > 600.,
        "on the right edge: {}",
        right.x + right.reach
    );
    assert!(left.x >= 0. && right.x + right.reach <= 640.);
    let hues = view.update(cx, |view, _| {
        let notes = pdf_of(view).notes.notes.as_ref().unwrap();
        (
            notes.get(&left.notes[0]).unwrap().hue,
            notes.get(&right.notes[0]).unwrap().hue,
        )
    });
    assert_eq!(hues, (Hue::Mint, Hue::Ice), "each flag takes its note's colour");
}

#[gpui_kit::test]
fn the_flag_of_a_note_in_the_view_goes_when_its_page_comes_into_view_and_comes_back_when_it_leaves(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    stick(&view, 20, 300., Hue::Apricot, "Twenty", cx);
    assert_eq!(flags_now(&view, cx).len(), 1, "ahead of page 1");
    go_to_page(&view, 20, cx);
    assert!(flags_now(&view, cx).is_empty(), "the page is shown: the card is on it");
    go_to_page(&view, 30, cx);
    let placed = flags_now(&view, cx);
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].side, Side::Behind, "behind page 30");
}

#[gpui_kit::test]
fn a_flags_height_maps_onto_the_view_in_continuous_and_onto_the_page_in_a_book(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    // Halfway down page 30 (792 points tall).
    stick(&view, 30, 396., Hue::Ice, "Half way", cx);
    go_to_page(&view, 10, cx);
    let continuous = flags_now(&view, cx);
    assert_eq!(continuous.len(), 1);
    // A page taller than the view: the rail, the view's height below the toolbar: 36 + 764 / 2 - 12.
    assert!(
        (continuous[0].y - (TOOLBAR + 382. - FLAG_HEIGHT / 2.)).abs() < 1.,
        "{}",
        continuous[0].y
    );
    // As a book, a page shows whole at about half its size: the flag stands at the height on the page shown.
    view.update(cx, |view, cx| view.set_mode(ReadMode::Book, cx));
    laid_out(&view, cx);
    go_to_page(&view, 10, cx);
    let book = flags_now(&view, cx);
    assert_eq!(book.len(), 1);
    let (top, high) = view.update(cx, |view, _| {
        let canvas = pdf_of(view).canvas.as_ref().unwrap();
        let layout = canvas.layout.as_ref().unwrap();
        let [_, top, _, bottom] = layout.pages[9];
        (top - canvas.scrolled().1, bottom - top)
    });
    assert!(high < 764., "a page shows whole in a book: {high}");
    assert!(
        (book[0].y - (top + high / 2. - FLAG_HEIGHT / 2.)).abs() < 1.,
        "at the height on the page: {} against {}",
        book[0].y,
        top + high / 2. - FLAG_HEIGHT / 2.
    );
    assert!((book[0].y - continuous[0].y).abs() > 20., "the two layouts differ");
}

#[gpui_kit::test]
fn ten_notes_on_one_page_each_keep_their_own_flag_while_they_are_spread_and_stack_when_bunched(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    for n in 0..10 {
        stick(
            &view,
            30,
            40. + n as f32 * 72.,
            Hue::ALL[n % 5],
            &format!("Spread {n}"),
            cx,
        );
    }
    let spread = flags_now(&view, cx);
    assert_eq!(spread.len(), 10, "ten notes, ten flags");
    assert!(spread.iter().all(|flag| flag.notes.len() == 1));
    // Bunched at the top of another page: 20 px apart, closer than a flag.
    for n in 0..10 {
        stick(
            &view,
            31,
            40. + n as f32 * 20.,
            Hue::Apricot,
            &format!("Bunched {n}"),
            cx,
        );
    }
    let placed = flags_now(&view, cx);
    assert_stacked_cleanly(&placed, 20, 800.);
    assert!(
        placed.iter().any(|flag| flag.notes.len() > 1),
        "the bunched notes stack"
    );
}

#[test]
fn bunched_notes_of_one_page_join_one_stack_and_far_ones_of_it_or_other_pages_do_not() {
    // Page 5 at 100, 120 and 130 (one flag height + 8 is 32), 400; page 6 at 110 stays its own.
    let groups = bunch(&[(5, 130.), (5, 100.), (6, 110.), (5, 400.), (5, 120.)]);
    assert_eq!(groups, vec![vec![1, 4, 0], vec![2], vec![3]]);
    assert_eq!(bunch(&[(5, 100.), (5, 100. + JOIN_DISTANCE + 1.)]).len(), 2);
    assert_eq!(bunch(&[(5, 100.), (5, 100. + JOIN_DISTANCE)]).len(), 1);
}

fn labels(placed: &[Placed], side: Side) -> usize {
    placed.iter().filter(|flag| flag.side == side && flag.labelled).count()
}

#[gpui_kit::test]
fn ten_notes_spread_down_one_far_page_show_one_label(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    for n in 0..10 {
        stick(&view, 30, 40. + n as f32 * 72., Hue::ALL[n % 5], "Spread", cx);
    }
    let placed = flags_now(&view, cx);
    assert_eq!(placed.len(), 10, "each stays its own flag");
    assert_eq!(labels(&placed, Side::Ahead), 1, "the page's label shows once");
    assert!(placed[0].labelled, "on the highest flag");
}

#[gpui_kit::test]
fn bunched_notes_join_one_stack(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    // 15 points apart is about 14 px on the rail: the three span 29 px, within the join distance, past a flag's height.
    for n in 0..3 {
        stick(&view, 30, 300. + n as f32 * 15., Hue::Mint, "Near", cx);
    }
    let placed = flags_now(&view, cx);
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].notes.len(), 3);
    assert!(placed[0].labelled);
}

#[gpui_kit::test]
fn a_separate_same_page_flag_is_an_unlabelled_tab(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    stick(&view, 30, 100., Hue::Ice, "High", cx);
    stick(&view, 30, 600., Hue::Mint, "Low", cx);
    let placed = flags_now(&view, cx);
    assert_eq!(placed.len(), 2);
    assert!(placed[0].y < placed[1].y);
    assert!(placed[0].labelled && !placed[1].labelled);
    assert_eq!(placed[0].reach, placed[1].reach, "the same size");
}

#[gpui_kit::test]
fn different_pages_still_get_their_own_labels(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    stick(&view, 30, 100., Hue::Ice, "A", cx);
    stick(&view, 31, 300., Hue::Mint, "B", cx);
    stick(&view, 32, 500., Hue::Mint, "C", cx);
    stick(&view, 32, 700., Hue::Mint, "D", cx);
    let placed = flags_now(&view, cx);
    assert_eq!(placed.len(), 4);
    assert_eq!(labels(&placed, Side::Ahead), 3, "one label for each of three pages");
}

/// Every one of `count` notes is in exactly one flag, flags are in the view below the toolbar and do not overlap.
fn assert_stacked_cleanly(placed: &[Placed], count: usize, view_height: f32) {
    let mut seen: Vec<&NoteId> = placed.iter().flat_map(|flag| &flag.notes).collect();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), count, "every note is in a flag");
    assert_eq!(
        placed.iter().map(|flag| flag.notes.len()).sum::<usize>(),
        count,
        "and in only one"
    );
    for side in [Side::Behind, Side::Ahead] {
        let mut tops: Vec<f32> = placed
            .iter()
            .filter(|flag| flag.side == side)
            .map(|flag| flag.y)
            .collect();
        tops.sort_by(f32::total_cmp);
        for pair in tops.windows(2) {
            assert!(
                pair[1] - pair[0] >= FLAG_HEIGHT + FLAG_GAP - 1e-3,
                "flags overlap: {pair:?}"
            );
        }
        assert!(
            tops.iter()
                .all(|top| *top >= TOOLBAR && top + FLAG_HEIGHT <= view_height),
            "{tops:?}"
        );
    }
}

#[gpui_kit::test]
fn sixty_notes_over_a_long_book_make_flags_that_never_overlap_and_hold_every_note(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(200), cx);
    wait_for_notes(&view, cx);
    // Spread over the book by a fixed sequence, so some pages hold several.
    let mut seed = 12_345u32;
    let mut next = |most: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % most
    };
    for n in 0..60 {
        let (page, y) = (30 + next(160) as usize, next(790) as f32);
        stick(&view, page, y, Hue::ALL[n % 5], &format!("Note {n}"), cx);
    }
    go_to_page(&view, 100, cx);
    let placed = flags_now(&view, cx);
    assert_stacked_cleanly(&placed, 60 - behind_ahead_missing(&view, cx), 800.);
    let most = ((800. - TOOLBAR) / (FLAG_HEIGHT + FLAG_GAP)).ceil() as usize;
    for side in [Side::Behind, Side::Ahead] {
        assert!(placed.iter().filter(|flag| flag.side == side).count() <= most);
    }
}

/// Notes on pages in view have no flag: how many of the notes lie on the pages shown.
fn behind_ahead_missing(view: &gpui_kit::Entity<FileView>, cx: &mut VisualTestContext) -> usize {
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        let canvas = pdf.canvas.as_ref().unwrap();
        let layout = canvas.layout.as_ref().unwrap();
        let (_, y) = canvas.scrolled();
        let shown = layout.visible(y + layout.inset, y + 800.);
        pdf.notes
            .notes
            .as_ref()
            .unwrap()
            .all()
            .iter()
            .filter(|note| note.page().is_some_and(|page| shown.contains(&(page - 1))))
            .count()
    })
}

#[gpui_kit::test]
fn no_flag_covers_the_text_on_either_side_in_either_layout(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    stick(&view, 3, 300., Hue::Mint, "Behind", cx);
    stick(&view, 30, 300., Hue::Ice, "Ahead", cx);
    for book in [false, true] {
        if book {
            view.update(cx, |view, cx| view.set_mode(ReadMode::Book, cx));
            laid_out(&view, cx);
        }
        go_to_page(&view, 10, cx);
        let placed = flags_now(&view, cx);
        assert_eq!(placed.len(), 2);
        let (page_left, page_right, scale) = view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_ref().unwrap();
            let layout = canvas.layout.as_ref().unwrap();
            let (x, _) = canvas.scrolled();
            let shown = layout.visible(canvas.scrolled().1 + layout.inset, canvas.scrolled().1 + 800.);
            let left = shown.clone().map(|n| layout.pages[n][0]).fold(f32::MAX, f32::min);
            let right = shown.map(|n| layout.pages[n][2]).fold(f32::MIN, f32::max);
            (left - x, right - x, layout.scale)
        });
        // The text block starts at least `DEFAULT_MARGIN` points in (no text is read from these pages).
        let (text_left, text_right) = (page_left + DEFAULT_MARGIN * scale, page_right - DEFAULT_MARGIN * scale);
        for flag in &placed {
            // A flag shrinks to keep 4 px off the text, down to 20 px: where the margin is narrower than that (a book's
            // pages at Fit width) it keeps 20 and is at most a pixel or two closer.
            let kept = match flag.side {
                Side::Behind => text_left - TEXT_GAP - (flag.x + flag.reach),
                Side::Ahead => flag.x - (text_right + TEXT_GAP),
            };
            assert!(
                kept >= -1e-3 || flag.reach == MIN_REACH,
                "{flag:?} is {kept} over the gap to the text"
            );
            assert!(kept >= -TEXT_GAP, "{flag:?} covers text");
            assert!((MIN_REACH..=FLAG_REACH).contains(&flag.reach));
        }
    }
}

#[gpui_kit::test]
fn resting_on_a_flag_previews_its_note_after_the_delay_and_leaving_or_escape_closes_it(cx: &mut TestAppContext) {
    use super::super::pdf_canvas::{PREVIEW_DELAY, PREVIEW_GRACE};
    use std::time::Duration;
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    let note = stick(&view, 30, 300., Hue::Ice, "Compare with chapter 7", cx);
    let elements = |view: &gpui_kit::Entity<FileView>, cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                panic!("expected a PDF");
            };
            flags(pdf, (640., 800.), cx).len()
        })
    };
    assert_eq!(elements(&view, cx), 1, "a flag and no preview");
    view.update(cx, |view, cx| view.hover_flag(note.clone(), true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY - Duration::from_millis(50));
    cx.run_until_parked();
    assert!(
        !view.update(cx, |view, _| view.flag_preview_shown()),
        "not before the delay"
    );
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    assert!(view.update(cx, |view, _| view.flag_preview_shown()));
    assert_eq!(elements(&view, cx), 2, "the flag and its preview");
    // Leaving the flag closes it after the grace, unless the pointer is on the popover by then.
    view.update(cx, |view, cx| {
        view.hover_flag(note.clone(), false, cx);
        view.hover_flag_preview(true, cx);
    });
    cx.executor().advance_clock(PREVIEW_GRACE * 2);
    cx.run_until_parked();
    assert!(
        view.update(cx, |view, _| view.flag_preview_shown()),
        "the popover keeps it"
    );
    view.update(cx, |view, cx| view.hover_flag_preview(false, cx));
    cx.executor().advance_clock(PREVIEW_GRACE + Duration::from_millis(10));
    cx.run_until_parked();
    assert!(!view.update(cx, |view, _| view.flag_preview_shown()));
    // Passing over a flag shows nothing; escape closes a shown preview.
    view.update(cx, |view, cx| view.hover_flag(note.clone(), true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY / 2);
    view.update(cx, |view, cx| view.hover_flag(note.clone(), false, cx));
    cx.executor().advance_clock(PREVIEW_DELAY * 2);
    cx.run_until_parked();
    assert!(!view.update(cx, |view, _| view.flag_preview_shown()));
    view.update(cx, |view, cx| view.hover_flag(note.clone(), true, cx));
    cx.executor().advance_clock(PREVIEW_DELAY + Duration::from_millis(10));
    cx.run_until_parked();
    assert!(view.update(cx, |view, cx| view.close_flag_preview(cx)));
    assert!(!view.update(cx, |view, _| view.flag_preview_shown()));
    assert!(
        !view.update(cx, |view, cx| view.close_flag_preview(cx)),
        "nothing left to close"
    );
}

#[gpui_kit::test]
fn the_preview_names_the_chapter_the_note_is_in_when_the_pdf_has_an_outline(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let objects = [
        "<< /Type /Outlines /First 84 0 R /Count 2 >>",
        "<< /Title (1 Introduction) /Next 85 0 R /Dest [3 0 R /XYZ 0 792 null] >>",
        "<< /Title (2 Shallow networks) /Dest [21 0 R /XYZ 0 792 null] >>",
    ]
    .map(String::from);
    let bytes = crate::pdf::tests::pdf_with_objects(&[""; 40], "/Outlines 83 0 R", &objects);
    let (view, _dir) = open(&host, bytes, cx);
    wait_for_notes(&view, cx);
    for _ in 0..200 {
        cx.run_until_parked();
        if view.update(cx, |view, _| !pdf_of(view).contents.outline.is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(
            chapter_at(pdf, Spot { page: 12, down: 0.3 }).as_deref(),
            Some("2 Shallow networks")
        );
        assert_eq!(
            chapter_at(pdf, Spot { page: 4, down: 0. }).as_deref(),
            Some("1 Introduction")
        );
    });
}

#[gpui_kit::test]
fn a_click_on_a_flag_jumps_to_its_note_a_little_above_its_height_and_back_returns(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    go_to_page(&view, 10, cx);
    let note = stick(&view, 30, 396., Hue::Ice, "Half way down page 30", cx);
    view.update(cx, |view, cx| view.go_to_note(&note, cx));
    laid_out(&view, cx);
    view.update(cx, |view, cx| {
        let width = view.width;
        let pdf = pdf_of(view);
        let spot = pdf.spot(width);
        assert_eq!(spot.page, 30);
        assert!(
            (spot.down - 0.45).abs() < 0.01,
            "5% above the note's height: {}",
            spot.down
        );
        assert_eq!(pdf.back_label(), Some("Back to page 10".to_string()));
        assert!(view.travel(true, cx), "back goes where the jump left");
    });
    laid_out(&view, cx);
    view.update(cx, |view, _| {
        let width = view.width;
        assert_eq!(pdf_of(view).spot(width).page, 10);
    });
}

/// Switch to one page at a time and draw until page `page` is the one drawn, with nothing left over from a turn.
fn one_page(view: &gpui_kit::Entity<FileView>, page: usize, cx: &mut VisualTestContext) {
    if view.update(cx, |view, _| pdf_of(view).mode) != ReadMode::OnePage {
        view.update(cx, |view, cx| view.set_mode(ReadMode::OnePage, cx));
    }
    view.update(cx, |view, cx| view.go_to(page, cx));
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        let drawn = view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            pdf.drawn
                .as_ref()
                .is_some_and(|(sheets, _)| sheets.iter().any(|sheet| sheet.page == page))
        });
        if drawn {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("page {page} never drew");
}

#[gpui_kit::test]
fn flags_show_behind_and_ahead_in_one_page_in_their_own_colour_and_none_for_the_page_shown(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    let behind = stick(&view, 3, 300., Hue::Mint, "Why does this hold?", cx);
    let ahead = stick(&view, 30, 300., Hue::Ice, "Compare with chapter 7", cx);
    let here = stick(&view, 10, 300., Hue::Orchid, "On the page shown", cx);
    one_page(&view, 10, cx);
    let placed = flags_now(&view, cx);
    assert_eq!(placed.len(), 2, "the note on the page shown has no flag");
    let left = placed.iter().find(|flag| flag.side == Side::Behind).expect("behind");
    let right = placed.iter().find(|flag| flag.side == Side::Ahead).expect("ahead");
    assert_eq!(left.notes, std::slice::from_ref(&behind));
    assert_eq!(right.notes, std::slice::from_ref(&ahead));
    assert!(placed.iter().all(|flag| !flag.notes.contains(&here)));
    assert!(left.x >= 0. && left.x < 40., "on the left edge: {}", left.x);
    assert!(
        right.x + right.reach > 600. && right.x + right.reach <= 640.,
        "on the right edge: {}",
        right.x + right.reach
    );
    // Turning the page to 30 puts the note ahead behind and the note on page 3 stays behind.
    one_page(&view, 30, cx);
    let placed = flags_now(&view, cx);
    // Both notes are behind and at one height, so they stand as one stack.
    assert_eq!(placed.len(), 1, "behind: the notes on pages 3 and 10, stacked");
    assert!(placed.iter().all(|flag| flag.side == Side::Behind));
    assert_eq!(placed[0].notes.len(), 2);
    // The flags are elements: the flag and one paper edge of its stack, no preview.
    let elements = view.update(cx, |view, cx| {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &view.state
        else {
            panic!("expected a PDF");
        };
        flags(pdf, (640., 800.), cx).len()
    });
    assert_eq!(elements, 2);
}

#[gpui_kit::test]
fn a_flag_in_one_page_stands_at_the_notes_height_on_the_page_when_it_shows_whole_else_on_the_views(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    // Halfway down page 30 (792 points tall).
    stick(&view, 30, 396., Hue::Ice, "Half way", cx);
    one_page(&view, 10, cx);
    // The page fits the width of the pane, so it is taller than a view of 800 below the toolbar: the view's rail.
    let tall = view.update(cx, |view, _| plan(pdf_of(view), (640., 800.)));
    assert_eq!(tall.len(), 1);
    assert!(
        (tall[0].y - (TOOLBAR + 382. - FLAG_HEIGHT / 2.)).abs() < 1.,
        "{}",
        tall[0].y
    );
    // In a view tall enough to show the page whole, the flag stands at the height on the page itself.
    let (top, high) = view.update(cx, |view, _| {
        let (_, (_, high)) = pdf_of(view).drawn.clone().expect("drawn");
        (TOOLBAR + INSET, high)
    });
    let whole = view.update(cx, |view, _| plan(pdf_of(view), (640., top + high + 40.)));
    assert_eq!(whole.len(), 1);
    assert!(
        (whole[0].y - (top + high / 2. - FLAG_HEIGHT / 2.)).abs() < 1.,
        "at the height on the page: {} against {}",
        whole[0].y,
        top + high / 2. - FLAG_HEIGHT / 2.
    );
}

#[gpui_kit::test]
fn ten_notes_spread_down_one_far_page_show_one_label_in_one_page_too(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    for n in 0..10 {
        stick(&view, 30, 40. + n as f32 * 72., Hue::ALL[n % 5], "Spread", cx);
    }
    one_page(&view, 10, cx);
    let placed = flags_now(&view, cx);
    assert!(placed.len() > 1, "spread down the page, they are not one flag");
    assert_eq!(placed.iter().map(|flag| flag.notes.len()).sum::<usize>(), 10);
    assert_eq!(labels(&placed, Side::Ahead), 1, "the page's label shows once");
    assert!(placed[0].labelled, "on the highest flag");
}

#[gpui_kit::test]
fn a_click_on_a_flag_in_one_page_jumps_to_its_notes_page_and_back_returns(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    let note = stick(&view, 30, 396., Hue::Ice, "Half way down page 30", cx);
    one_page(&view, 10, cx);
    let flag = flags_now(&view, cx).remove(0);
    assert_eq!(flag.notes, std::slice::from_ref(&note));
    view.update(cx, |view, cx| view.go_to_note(&flag.notes[0], cx));
    one_page(&view, 30, cx);
    view.update(cx, |view, cx| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.page, 30);
        assert_eq!(pdf.back_label(), Some("Back to page 10".to_string()));
        assert!(view.travel(true, cx), "back goes where the jump left");
    });
    one_page(&view, 10, cx);
    view.update(cx, |view, _| assert_eq!(pdf_of(view).page, 10));
}

#[gpui_kit::test]
fn the_bracket_keys_step_through_the_notes_in_page_order_wrapping_at_the_ends_and_each_step_can_go_back(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let (view, _dir) = open(&host, crate::pdf::tests::pdf(40), cx);
    wait_for_notes(&view, cx);
    assert!(
        !view.update(cx, |view, cx| view.step_note(true, cx)),
        "no notes: the key goes on"
    );
    // Added out of order; page order is 5, 8 (higher), 8 (lower), 20. Two share the top of page 5 (one landing).
    stick(&view, 20, 300., Hue::Ice, "last", cx);
    stick(&view, 8, 600., Hue::Mint, "eight low", cx);
    stick(&view, 5, 10., Hue::Apricot, "five", cx);
    stick(&view, 8, 100., Hue::Iris, "eight high", cx);
    stick(&view, 5, 20., Hue::Orchid, "five too", cx);
    let at = |view: &gpui_kit::Entity<FileView>, cx: &mut VisualTestContext| {
        view.update(cx, |view, _| {
            let width = view.width;
            let pdf = pdf_of(view);
            let spot = pdf.spot(width);
            (spot.page, pdf.back_label())
        })
    };
    let mut visited = Vec::new();
    for _ in 0..5 {
        assert!(view.update(cx, |view, cx| view.step_note(true, cx)));
        visited.push(at(&view, cx).0);
    }
    assert_eq!(
        visited,
        [5, 5, 8, 8, 20],
        "next goes down through the notes in page order, twins included"
    );
    assert!(view.update(cx, |view, cx| view.step_note(true, cx)));
    assert_eq!(at(&view, cx).0, 5, "after the last, it wraps to the first");
    assert!(view.update(cx, |view, cx| view.step_note(false, cx)));
    assert_eq!(at(&view, cx).0, 20, "before the first, it wraps to the last");
    assert!(view.update(cx, |view, cx| view.step_note(false, cx)));
    assert_eq!(at(&view, cx).0, 8);
    // Every step is a jump: Back goes to the spot the last one left.
    assert_eq!(at(&view, cx).1, Some("Back to page 20".to_string()));
}
