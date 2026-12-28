//! Highlights and passage notes: marking a selection, the keys, a page break, finding passages again, the popover, the
//! marker, and copy with citation over a highlight.
use core::prelude::v1::test;
use std::sync::Arc;

use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window, WindowAppearance, div, point, px};

use super::super::super::pdf::PageGlyph;
use super::super::super::pdf_find::PageIndex;
use super::super::super::pdf_notes::{Hue, Kind, NoteId};
use super::super::super::reader::{self, Mark};
use super::super::{Body, FileView, FileViewState, State};
use super::*;

/// Own only this fixture's UUID directory; never touch application stores or settings.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus passages fixture {}", uuid::Uuid::new_v4()));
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
        cx.set_global(crate::pages::Theme(crate::palette::Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )))
    });
}

/// Three pages of one passage: the first ends on a word hyphenated over the break, the last starts a new sentence.
fn passage_pdf() -> Vec<u8> {
    crate::pdf::tests::pdf_pages(&[
        "BT /F1 12 Tf 72 720 Td (Chapter 1) Tj ET \
         BT /F1 12 Tf 72 96 Td (Shallow networks can approximate) Tj 0 -16 Td (any function, but deep ones gener-) Tj ET",
        "BT /F1 12 Tf 72 720 Td (alize better with fewer) Tj 0 -16 Td (parameters.) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Every layer folds the input space.) Tj ET",
    ])
}

/// Five pages of a book, printed pages 60 to 64, with an author and a title, a running header and footer on each; the
/// third page's last line breaks a word the fourth goes on with.
fn book_pdf() -> Vec<u8> {
    let bodies = [
        "(Page text.) Tj",
        "(Page text.) Tj",
        "(Shallow networks can approximate) Tj 0 -500 Td (any function, but deep ones gener-) Tj",
        "(alize better with fewer) Tj 0 -16 Td (parameters.) Tj",
        "(Page text.) Tj",
    ];
    let streams: Vec<String> = bodies
        .iter()
        .enumerate()
        .map(|(n, body)| {
            let number = 60 + n;
            let (header, footer) = if n % 2 == 0 {
                (format!("{number} 5 Loss functions"), "This work is subject to a license.")
            } else {
                (format!("5.3 Example 1: univariate regression {number}"), "Draft: please send errata.")
            };
            format!(
                "BT /F1 9 Tf 72 680 Td ({header}) Tj ET BT /F1 12 Tf 72 600 Td {body} ET BT /F1 9 Tf 72 70 Td ({footer}) Tj ET"
            )
        })
        .collect();
    crate::pdf::tests::pdf_described(
        &streams.iter().map(String::as_str).collect::<Vec<_>>(),
        "/PageLabels << /Nums [0 << /S /D /St 60 >>] >>",
        "/Info << /Title (Understanding Deep Learning: A Primer) /Author (Simon J. D. Prince) >>",
    )
}

fn pdf_of(view: &mut FileView) -> &mut super::super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// Open `name`, written with `bytes` in `dir`, in a 640 px pane; draw until its canvas is laid out, its notes are
/// loaded and the text of `pages` (from 0) has come.
fn open(
    host: &gpui_kit::Entity<Host>,
    dir: &TempDir,
    name: &str,
    pages: std::ops::Range<usize>,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
        path: dir.0.clone(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: name.into(),
        ..Default::default()
    };
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx))
    });
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
            view.keep_passages_found(cx);
            if let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &mut view.state
                && let Some(canvas) = pdf.canvas.as_mut()
            {
                for page in pages.clone() {
                    canvas.engine.text(page);
                }
            }
        });
        cx.run_until_parked();
        let ready = view.update(cx, |view, _| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                return false;
            };
            pdf.notes.notes.is_some()
                && pdf.canvas.as_ref().is_some_and(|canvas| {
                    canvas.layout.is_some() && pages.clone().all(|page| canvas.texts.contains_key(&page))
                })
        });
        if ready {
            return view;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never laid out with its text and notes");
}

/// The first and last glyph of the first `word` on page `page`, one glyph a character.
fn word(view: &mut FileView, page: usize, word: &str) -> (usize, usize) {
    let glyphs = &pdf_of(view).canvas.as_ref().unwrap().texts[&page].glyphs;
    let text: String = glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
    let at = text.find(word).unwrap_or_else(|| panic!("{word:?} in {text:?}"));
    let first = text[..at].chars().count();
    (first, first + word.chars().count() - 1)
}

fn select(view: &mut FileView, from: (usize, usize), to: (usize, usize)) {
    let canvas = pdf_of(view).canvas.as_mut().unwrap();
    canvas.selection = Some((
        Mark {
            page: from.0,
            glyph: from.1,
        },
        Mark {
            page: to.0,
            glyph: to.1,
        },
    ));
}

/// Select `word` on page `page`.
fn select_word(view: &mut FileView, page: usize, text: &str) {
    let (first, last) = word(view, page, text);
    select(view, (page, first), (page, last));
}

fn passages(view: &mut FileView) -> Vec<super::super::super::pdf_notes::Note> {
    pdf_of(view).notes.notes.as_ref().unwrap().all().to_vec()
}

fn drawn(view: &mut FileView, page: usize) -> Vec<Drawn> {
    let pdf = pdf_of(view);
    let glyphs = &pdf.canvas.as_ref().unwrap().texts[&page].glyphs;
    drawn_on(
        pdf.notes.notes.as_ref().unwrap(),
        &pdf.notes.passages,
        page,
        glyphs,
        None,
    )
}

#[gpui_kit::test]
fn highlighting_a_selection_in_each_colour_tints_its_passage_and_keeps_its_words(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    let words = ["Shallow", "networks", "can", "approximate", "function"];
    for (hue, text) in Hue::ALL.into_iter().zip(words) {
        view.update_in(cx, |view, window, cx| {
            select_word(view, 0, text);
            assert!(view.highlight_selection(Some(hue), false, window, cx));
            assert!(
                pdf_of(view).canvas.as_ref().unwrap().selection.is_none(),
                "the selection clears once marked"
            );
        });
        cx.run_until_parked();
    }
    view.update(cx, |view, _| {
        let notes = passages(view);
        assert_eq!(notes.len(), 5);
        for ((note, hue), text) in notes.iter().zip(Hue::ALL).zip(words) {
            assert!(note.is_highlight(), "a highlight has no card");
            assert_eq!(note.hue, hue);
            let Kind::Passage(passage) = &note.kind else {
                panic!("a passage");
            };
            assert_eq!(passage.text, text);
            assert_eq!(passage.anchor.quote.exact, text.to_lowercase());
            assert_eq!(passage.anchor.position.page, 1);
        }
        // Each tints its own words, one box per line, in its colour, under find's tints.
        let shown = drawn(view, 0);
        assert_eq!(shown.len(), 5);
        for (drawn, text) in shown.iter().zip(words) {
            let (first, last) = word(view, 0, text);
            let glyphs = &pdf_of(view).canvas.as_ref().unwrap().texts[&0].glyphs;
            assert!(drawn.highlight && drawn.starts_here);
            assert_eq!(drawn.lines, reader::line_boxes(glyphs, first, last), "{text}");
        }
    });
}

#[gpui_kit::test]
fn the_colour_keys_highlight_the_selection_and_h_takes_the_last_colour_used(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    // H before any colour is used: apricot. Then 4 (iris), then H again: iris.
    for (key, text) in [(None, "Shallow"), (Some(Hue::Iris), "networks"), (None, "approximate")] {
        view.update_in(cx, |view, window, cx| {
            select_word(view, 0, text);
            view.passage_key(key, window, cx);
        });
        cx.run_until_parked();
    }
    view.update_in(cx, |view, window, cx| {
        let hues: Vec<Hue> = passages(view).iter().map(|note| note.hue).collect();
        assert_eq!(hues, [Hue::Apricot, Hue::Iris, Hue::Iris]);
        // With nothing selected and no popover, a key marks nothing.
        view.passage_key(Some(Hue::Mint), window, cx);
        assert_eq!(passages(view).len(), 3);
    });
    // Marking the same words again recolours them rather than marking them twice.
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "Shallow");
        view.passage_key(Some(Hue::Orchid), window, cx);
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let notes = passages(view);
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[0].hue, Hue::Orchid);
    });
}

#[gpui_kit::test]
fn a_highlight_across_a_page_break_tints_its_share_of_each_page_and_flags_its_first_line(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    // Leave the neighbouring page unread. The highlight needs it to recognise running headers.
    let view = open(&host, &dir, "passage.pdf", 0..2, cx);
    view.update_in(cx, |view, window, cx| {
        let (deep, _) = word(view, 0, "deep");
        let (_, fewer) = word(view, 1, "fewer");
        select(view, (0, deep), (1, fewer));
        assert!(view.highlight_selection(Some(Hue::Mint), false, window, cx));
    });
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        if view.update(cx, |view, _| !passages(view).is_empty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    view.update(cx, |view, _| {
        let notes = passages(view);
        let Kind::Passage(passage) = &notes[0].kind else {
            panic!("a passage");
        };
        assert_eq!(passage.text, "deep ones generalize better with fewer");
        // The anchor reads the pages' folded texts joined by a space, a word broken over the break whole.
        assert_eq!(passage.anchor.quote.exact, "deep ones generalize better with fewer");
        assert_eq!((passage.anchor.position.page, passage.at.page), (1, 1));
        let (first, second) = (drawn(view, 0), drawn(view, 1));
        assert!(
            first[0].starts_here && !second[0].starts_here,
            "the flag marks the first line only"
        );
        let glyphs =
            |view: &mut FileView, page: usize| pdf_of(view).canvas.as_ref().unwrap().texts[&page].glyphs.clone();
        let (deep, _) = word(view, 0, "deep");
        let one = glyphs(view, 0);
        assert_eq!(first[0].lines, reader::line_boxes(&one, deep, one.len() - 1));
        let (_, fewer) = word(view, 1, "fewer");
        assert_eq!(second[0].lines, reader::line_boxes(&glyphs(view, 1), 0, fewer));
        assert!(drawn(view, 2).is_empty());
    });
}

#[gpui_kit::test]
fn a_highlight_is_found_again_where_it_was_after_the_pdf_is_opened_again(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..3, cx);
    view.update_in(cx, |view, window, cx| {
        let (deep, _) = word(view, 0, "deep");
        let (_, fewer) = word(view, 1, "fewer");
        select(view, (0, deep), (1, fewer));
        view.highlight_selection(Some(Hue::Ice), false, window, cx);
    });
    cx.run_until_parked();
    let (id, marked) = view.update(cx, |view, _| {
        let id = passages(view)[0].id.clone();
        let spans = pdf_of(view).notes.passages.spans(&id).unwrap().to_vec();
        (id, spans)
    });
    // Closing keeps it; opened again, it is looked for over the index and lands on the same glyphs.
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    let again = open(&host, &dir, "passage.pdf", 0..3, cx);
    let mut found = None;
    for _ in 0..400 {
        again.update_in(cx, |view, window, cx| {
            view.draw_pdf(window, cx);
            view.keep_passages_found(cx);
        });
        cx.run_until_parked();
        found = again.update(cx, |view, _| {
            pdf_of(view).notes.passages.spans(&id).map(<[Span]>::to_vec)
        });
        if found.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(found, Some(marked));
    again.update(cx, |view, _| {
        assert_eq!(drawn(view, 0)[0].hue, Hue::Ice);
        assert_eq!(drawn(view, 1).len(), 1);
    });
}

/// A page of glyphs, one per character, 10 pt wide and 12 tall, a line each 20 pt down.
fn page(lines: &[&str]) -> Vec<PageGlyph> {
    lines
        .iter()
        .enumerate()
        .flat_map(|(row, text)| {
            let top = row as f32 * 20.;
            text.chars()
                .enumerate()
                .filter(|(_, c)| *c != ' ')
                .map(move |(n, c)| {
                    let x = n as f32 * 10.;
                    PageGlyph {
                        text: c.to_string(),
                        rect: [x, top, x + 10., top + 12.],
                        em: 12.,
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn indexes(pages: &[Vec<PageGlyph>]) -> Vec<Option<Arc<PageIndex>>> {
    pages
        .iter()
        .map(|glyphs| Some(Arc::new(PageIndex::of(glyphs))))
        .collect()
}

fn whole(indexes: &[Option<Arc<PageIndex>>]) -> super::super::super::pdf_anchor::DocText {
    super::super::super::pdf_anchor::DocText::new(indexes.iter().map(|index| index.as_deref().map(PageIndex::folded)))
}

#[test]
fn a_passage_whose_text_shifted_is_found_once_every_page_is_indexed_and_one_rewritten_is_an_orphan() {
    let marked = [
        page(&["Shallow nets are wide", "and shallow"]),
        page(&["deep nets are narrow", "and deep"]),
    ];
    // "nets are narrow" on the second page: glyphs 4 to 16 (spaces have none).
    let spans = [Span {
        page: 1,
        first: 4,
        last: 16,
    }];
    let by_page = marked
        .iter()
        .enumerate()
        .map(|(n, glyphs)| (n, PageIndex::of(glyphs)))
        .collect();
    let anchor = anchor_of(&spans, &by_page).unwrap();
    assert_eq!(anchor.quote.exact, "nets are narrow");
    // The same pages: where it was, as soon as its page is indexed.
    let same = indexes(&marked);
    assert_eq!(find_again(&anchor, &same, None), Lookup::Found(spans.to_vec()));
    assert_eq!(find_again(&anchor, &[same[0].clone(), None], None), Lookup::Later);
    // Words added before it on its page: not where it was, so looked for anywhere once all is indexed.
    let shifted = indexes(&[marked[0].clone(), page(&["so very deep nets are narrow", "and deep"])]);
    assert_eq!(find_again(&anchor, &shifted, None), Lookup::Moved);
    assert_eq!(
        find_again(&anchor, &shifted, Some(&whole(&shifted))),
        Lookup::Found(vec![Span {
            page: 1,
            first: 10,
            last: 22,
        }])
    );
    // A page that moved: the passage now on the first page.
    let moved = indexes(&[marked[1].clone(), marked[0].clone()]);
    assert_eq!(
        find_again(&anchor, &moved, Some(&whole(&moved))),
        Lookup::Found(vec![Span {
            page: 0,
            first: 4,
            last: 16,
        }])
    );
    // Rewritten past recognition: an orphan.
    let rewritten = indexes(&[marked[0].clone(), page(&["something else entirely here"])]);
    assert_eq!(
        find_again(&anchor, &rewritten, Some(&whole(&rewritten))),
        Lookup::Orphan
    );
}

#[gpui_kit::test]
fn clicking_a_highlight_opens_its_popover_whose_colours_recolour_it_and_whose_delete_removes_it(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Apricot), false, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let line = drawn(view, 0)[0].lines[0];
        let at = point(px(200.), px(300.));
        // Beside it, nothing; on it, its popover.
        assert!(!view.click_passage(0, (line[2] + 40., line[3] + 40.), at, cx));
        assert!(view.click_passage(0, ((line[0] + line[2]) / 2., (line[1] + line[3]) / 2.), at, cx));
        let id = passages(view)[0].id.clone();
        assert!(pdf_of(view).notes.passages.open());
        assert_eq!(
            pdf_of(view).notes.selected.as_ref(),
            Some(&id),
            "the passage clicked is the note selected"
        );
        // A colour key with nothing selected recolours the passage whose popover shows.
        view.passage_key(Some(Hue::Mint), window, cx);
        assert_eq!(passages(view)[0].hue, Hue::Mint);
        assert_eq!(drawn(view, 0)[0].hue, Hue::Mint);
        // Escape closes it (and lets the passage go), and says it did; the next one goes on.
        assert!(view.close_passage_popover(cx));
        assert!(!view.close_passage_popover(cx));
        assert_eq!(pdf_of(view).notes.selected, None);
        // With no popover and no text selected, a colour key recolours the note selected.
        pdf_of(view).notes.selected = Some(id.clone());
        view.passage_key(Some(Hue::Orchid), window, cx);
        assert_eq!(passages(view)[0].hue, Hue::Orchid);
        view.open_passage_popover(id.clone(), 0, at, cx);
        view.delete_passage(&id, window, cx);
        assert!(passages(view).is_empty());
        assert!(drawn(view, 0).is_empty());
        assert!(!pdf_of(view).notes.passages.open());
        assert_eq!(pdf_of(view).notes.selected, None);
    });
}

#[gpui_kit::test]
fn deleting_a_passage_with_its_popover_open_closes_the_popover_too(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Apricot), false, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let id = passages(view)[0].id.clone();
        view.open_passage_popover(id.clone(), 0, point(px(200.), px(300.)), cx);
        assert_eq!(pdf_of(view).notes.selected.as_ref(), Some(&id));
        // ⌫ deletes the note selected, the passage whose popover shows: the popover goes with it, so the next Esc is
        // not spent closing a popover of nothing.
        view.delete_note(&id, window, cx);
        assert!(passages(view).is_empty());
        assert!(!pdf_of(view).notes.passages.open());
        assert!(!view.close_passage_popover(cx));
    });
}

#[gpui_kit::test]
fn a_passage_notes_card_sits_at_its_offset_from_where_the_passage_is_found_now(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..2, cx);
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Ice), true, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let id = passages(view)[0].id.clone();
        type_words(view, &id, "A word", cx);
        view.stop_editing(true, window, cx);
        let note = passages(view)[0].clone();
        let Some(card) = note.card.clone() else {
            panic!("Add note gives it a card");
        };
        let line = |view: &mut FileView, page: usize, text: &str| {
            let (first, last) = word(view, page, text);
            let glyphs = &pdf_of(view).canvas.as_ref().unwrap().texts[&page].glyphs;
            reader::line_boxes(glyphs, first, last)[0]
        };
        // Where it was marked.
        let here = line(view, 0, "networks");
        let at = card_at(pdf_of(view), &note).unwrap();
        // To the 1/64 point every place is kept to.
        assert_eq!(at.page, 1);
        assert!((at.x - here[0] - card.offset[0]).abs() <= 1. / 64., "{at:?}");
        assert!((at.y - here[1] - card.offset[1]).abs() <= 1. / 64., "{at:?}");
        // Its passage found elsewhere (another file's copy, say): the card goes with it, not to where it was marked.
        let (first, last) = word(view, 1, "fewer");
        pdf_of(view)
            .notes
            .passages
            .located
            .insert(note.id.clone(), Some(vec![Span { page: 1, first, last }]));
        let there = line(view, 1, "fewer");
        let at = card_at(pdf_of(view), &note).unwrap();
        // To the 1/64 point every place is kept to.
        assert_eq!(at.page, 2);
        assert!((at.x - there[0] - card.offset[0]).abs() <= 1. / 64., "{at:?}");
        assert!((at.y - there[1] - card.offset[1]).abs() <= 1. / 64., "{at:?}");
    });
}

#[gpui_kit::test]
fn an_existing_cards_offset_is_unchanged_when_the_note_is_opened_again(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Mint), true, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let id = passages(view)[0].id.clone();
        // Put where someone dragged it, then opened to type in again, and marked again.
        let notes = pdf_of(view).notes.notes.as_mut().unwrap();
        notes
            .update(&id, |note| note.card.as_mut().unwrap().offset = [7., 9.])
            .unwrap();
        type_words(view, &id, "A word", cx);
        view.stop_editing(true, window, cx);
        view.edit_passage_note(id.clone(), window, cx);
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Mint), true, window, cx);
        let kept = passages(view);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].card.as_ref().map(|card| card.offset), Some([7., 9.]));
    });
}

#[gpui_kit::test]
fn a_placed_card_follows_its_passage_when_it_is_found_elsewhere(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..2, cx);
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Orchid), true, window, cx);
    });
    cx.run_until_parked();
    view.update_in(cx, |view, _, _| {
        let note = passages(view)[0].clone();
        let offset = note.card.as_ref().unwrap().offset;
        let (first, last) = word(view, 1, "fewer");
        pdf_of(view)
            .notes
            .passages
            .located
            .insert(note.id.clone(), Some(vec![Span { page: 1, first, last }]));
        let glyphs = &pdf_of(view).canvas.as_ref().unwrap().texts[&1].glyphs;
        let line = reader::line_boxes(glyphs, first, last)[0];
        let at = card_at(pdf_of(view), &note).unwrap();
        assert_eq!(at.page, 2);
        assert!((at.x - line[0] - offset[0]).abs() <= 1. / 64., "{at:?}");
        assert!((at.y - line[1] - offset[1]).abs() <= 1. / 64., "{at:?}");
    });
}

#[gpui_kit::test]
fn add_note_gives_the_passage_a_card_whose_marker_shows_its_words_and_a_card_left_empty_is_a_highlight_again(
    cx: &mut TestAppContext,
) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "approximate");
        view.highlight_selection(Some(Hue::Iris), true, window, cx);
    });
    cx.run_until_parked();
    let id: NoteId = view.update_in(cx, |view, window, cx| {
        let note = passages(view)[0].clone();
        assert!(!note.is_highlight(), "Add note gives it a card");
        assert_eq!(pdf_of(view).notes.editing(), Some(&note.id), "its card open to type in");
        type_words(view, &note.id, "MSE falls out of MLE", cx);
        assert!(view.escape_note_edit(window, cx), "Escape ends typing");
        assert_eq!(pdf_of(view).notes.editing(), None);
        let kept = passages(view)[0].clone();
        assert_eq!(
            kept.card.as_ref().map(|card| card.text.as_str()),
            Some("MSE falls out of MLE")
        );
        // A passage note underlines; its card is not put over the words it marks.
        assert!(!drawn(view, 0)[0].highlight);
        let at = card_at(pdf_of(view), &kept).unwrap();
        let [wide, tall] = crate::pdf_notes::CARD_SIZE;
        assert!(
            drawn(view, 0)[0]
                .lines
                .iter()
                .all(|line| { line[0] >= at.x + wide || line[2] <= at.x || line[1] >= at.y + tall || line[3] <= at.y }),
            "{at:?}"
        );
        note.id
    });
    view.update(cx, |view, cx| {
        view.hover_marker(&id, true, cx);
        assert_eq!(pdf_of(view).notes.passages.hovered.as_ref(), Some(&id));
        view.hover_marker(&id, false, cx);
        assert_eq!(pdf_of(view).notes.passages.hovered, None);
    });
    // A note whose words are all taken away is a highlight again.
    view.update_in(cx, |view, window, cx| {
        view.edit_passage_note(id.clone(), window, cx);
        assert_eq!(pdf_of(view).notes.editing(), Some(&id));
        type_words(view, &id, "  ", cx);
        assert!(view.escape_note_edit(window, cx), "Escape ends typing");
        assert!(passages(view)[0].is_highlight());
    });
}

/// The words of the note `id`'s card are `words` now, as typing them leaves them.
fn type_words(view: &mut FileView, id: &NoteId, words: &str, cx: &mut Context<FileView>) {
    let notes = pdf_of(view).notes.notes.as_mut().unwrap();
    let typed = notes.update(id, |note| note.card.as_mut().unwrap().text = words.into());
    assert_eq!(typed, Ok(true));
    view.notes_changed(cx);
}

#[gpui_kit::test]
fn copy_with_citation_still_copies_a_highlighted_passage_and_its_citation(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("book.pdf"), book_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", 0..5, cx);
    // From the "S" of "Shallow", after the 19 glyphs of "62 5 Loss functions", to the end of the fourth page.
    let selection = (
        Mark { page: 2, glyph: 19 },
        Mark {
            page: 3,
            glyph: usize::MAX,
        },
    );
    view.update_in(cx, |view, window, cx| {
        pdf_of(view).canvas.as_mut().unwrap().selection = Some(selection);
        assert!(view.highlight_selection(Some(Hue::Apricot), false, window, cx));
    });
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        assert_eq!(drawn(view, 2).len(), 1, "highlighted");
        pdf_of(view).canvas.as_mut().unwrap().selection = Some(selection);
        view.copy_with_citation(&super::super::CopyPdfCitation, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()).as_deref(),
        Some(
            "Shallow networks can approximate any function, but deep ones generalize better with fewer parameters.\n\
             — Simon J. D. Prince, Understanding Deep Learning, pp. 62–63"
        )
    );
}

#[gpui_kit::test]
fn one_page_at_a_time_a_highlight_is_kept_in_points_and_follows_its_words_on_the_drawn_page(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(dir.0.join("passage.pdf"), passage_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    // On the canvas first, for the place in points.
    view.update_in(cx, |view, window, cx| {
        select_word(view, 0, "networks");
        view.highlight_selection(Some(Hue::Ice), false, window, cx);
    });
    cx.run_until_parked();
    let on_canvas = view.update(cx, |view, _| match &passages(view)[0].kind {
        Kind::Passage(passage) => passage.at,
        _ => panic!("a passage"),
    });
    view.update(cx, |view, _| pdf_of(view).mode = super::super::ReadMode::OnePage);
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        if view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            pdf.drawn.is_some() && !pdf.glyphs.is_empty()
        }) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    view.update_in(cx, |view, window, cx| {
        let pdf = pdf_of(view);
        let scale = pdf.drawn.as_ref().unwrap().0[0].scale;
        let glyphs = pdf.glyphs.clone();
        // The canvas's highlight draws on the drawn page's glyphs, in its pixels.
        let shown = drawn_on(pdf.notes.notes.as_ref().unwrap(), &pdf.notes.passages, 0, &glyphs, None);
        assert_eq!(shown.len(), 1);
        let text: String = glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
        let first = text[..text.find("approximate").unwrap()].chars().count();
        let last = first + "approximate".len() - 1;
        pdf.selection = Some((first, last));
        assert!(view.highlight_selection(Some(Hue::Orchid), false, window, cx));
        assert!(pdf_of(view).selection.is_none());
        // The drawn page's pixels over its scale are the points the canvas kept.
        assert!(
            (on_canvas.y - shown[0].lines[0][1] / scale).abs() < 0.5,
            "{on_canvas:?}"
        );
        assert!(
            (on_canvas.x - shown[0].lines[0][0] / scale).abs() < 0.5,
            "{on_canvas:?}"
        );
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let notes = passages(view);
        assert_eq!(notes.len(), 2);
        let (Kind::Passage(networks), Kind::Passage(approximate)) = (&notes[0].kind, &notes[1].kind) else {
            panic!("two passages");
        };
        assert_eq!(approximate.text, "approximate");
        assert_eq!(approximate.anchor.quote.exact, "approximate");
        // The same line, so the same height in points whichever layout marked it.
        assert!(
            (approximate.at.y - networks.at.y).abs() < 0.5,
            "{approximate:?} {networks:?}"
        );
    });
}

#[gpui_kit::test]
fn a_highlight_skips_the_margin_note_between_its_ends(cx: &mut TestAppContext) {
    use crate::pdf_blocks::tests::{PARA, margin_page};
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    std::fs::write(
        dir.0.join("passage.pdf"),
        crate::pdf::tests::pdf_pages(&[&margin_page()]),
    )
    .unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "passage.pdf", 0..1, cx);
    view.update_in(cx, |view, window, cx| {
        let first = word(view, 0, "Alpha").0;
        let last = word(view, 0, PARA[3]).1;
        select(view, (0, first), (0, last));
        assert!(view.highlight_selection(Some(Hue::Ice), false, window, cx));
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        let text = &pdf.canvas.as_ref().unwrap().texts[&0];
        let draw = |blocks| {
            drawn_on(
                pdf.notes.notes.as_ref().unwrap(),
                &pdf.notes.passages,
                0,
                &text.glyphs,
                blocks,
            )
        };
        let shown = draw(Some(&text.blocks));
        assert_eq!(shown[0].lines.len(), 4);
        assert!(shown[0].lines.iter().all(|r| r[0] >= 149.));
        assert!(draw(None)[0].lines.iter().any(|r| r[0] < 149.));
    });
}

#[test]
fn an_anchor_over_a_paragraph_beside_a_margin_note_holds_only_the_paragraph() {
    use crate::pdf_blocks::tests::at;
    use crate::pdf_find::order_tests::{columns, paragraph};

    let quote = |g: Vec<PageGlyph>, start: &str, end: &str| {
        let from = Mark {
            page: 0,
            glyph: at(&g, start),
        };
        let to = Mark {
            page: 0,
            glyph: at(&g, end) + end.len() - 1,
        };
        let spans = spans_of(from, to, |_| g.len());
        let by_page = HashMap::from([(0, PageIndex::of(&g))]);
        anchor_of(&spans, &by_page).unwrap().quote.exact
    };
    assert_eq!(
        quote(paragraph(), "Alpha", "alpha four ends the paragraph."),
        "alpha one begins the paragraph and is similar to the next line of the column \
         alpha three goes on with more of the words alpha four ends the paragraph."
    );
    assert_eq!(
        quote(columns(), "Left three", "Right two goes on in column two."),
        "left three is the middle of column one. left four goes on in column one. \
         left five ends column generalize right one opens the second column. right two goes on in column two."
    );
}
