//! Following a checked citation: the links an answer's citations become, and showing a quote in the PDF.
use core::prelude::v1::test;
use std::sync::Arc;

use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window, WindowAppearance, div};

use super::super::super::pdf_anchor::DocText;
use super::super::super::pdf_labels::PageLabels;
use super::super::pdf_flash::SHOWN;
use super::super::{Body, FileView, FileViewState, State};
use super::*;

fn book() -> DocText {
    DocText::new([
        Some("chapter one begins here"),
        Some("nothing to see on this page"),
        Some("every layer folds the input space again and again"),
    ])
}

fn render(answer: &str) -> String {
    let citations = pdf_citation_check::check(answer, &book(), &PageLabels::default());
    render_citations(answer, "/books/udl.pdf", &citations)
}

#[test]
fn a_verified_citation_renders_as_a_link_and_the_stored_text_is_unchanged() {
    let answer = "Depth matters [p.3: \"every layer folds the input space\"] a lot.".to_string();
    let stored = answer.clone();
    let drawn = render(&answer);
    assert_eq!(answer, stored, "the stored answer is never rewritten");
    assert!(
        drawn.starts_with("Depth matters [\\[p.3: \"every layer folds the input space\"\\]]("),
        "{drawn}"
    );
    assert!(drawn.ends_with(") a lot."), "{drawn}");
    let href = &drawn[drawn.find("(nexus-pdf").unwrap() + 1..drawn.rfind(')').unwrap()];
    assert_eq!(
        QuoteLink::parse(href),
        Some(QuoteLink {
            path: "/books/udl.pdf".into(),
            page: 3,
            quote: Some("every layer folds the input space".into()),
            check: false,
        })
    );
}

#[test]
fn a_paragraph_without_a_verified_citation_is_marked_as_the_models_own_and_a_cited_one_is_not() {
    let answer = "Depth matters [p.3: \"every layer folds the input space\"].\n\n\
                  This part is my own reading of it.\n\n\
                  It also says [p.2: \"deep networks always generalize perfectly\"].\n\n\
                  # A heading\n\n\
                  ```\ncode stays code\n\n    with a blank line\n```";
    let drawn = render(answer);
    let paragraphs: Vec<&str> = drawn.split("\n\n").collect();
    assert!(
        !paragraphs[0].starts_with('>'),
        "a verified quote stays as it is: {drawn}"
    );
    assert!(
        paragraphs[1].starts_with("> This part is my own"),
        "no citation: the model's own: {drawn}"
    );
    assert!(
        paragraphs[2].starts_with("> "),
        "a citation found nowhere does not make it the book's: {drawn}"
    );
    assert!(!paragraphs[3].starts_with('>'), "a heading is not prose: {drawn}");
    assert!(
        drawn.contains("```\ncode stays code\n\n    with a blank line\n```"),
        "code is left whole: {drawn}"
    );
    assert!(drawn.ends_with(OWN_WORDS_LEGEND), "the bar is explained once: {drawn}");
    assert_eq!(drawn.matches(OWN_WORDS_LEGEND).count(), 1);
}

#[test]
fn an_answer_whose_paragraphs_all_hold_a_verified_citation_has_no_model_s_own_mark() {
    let drawn = render("Depth matters [p.3: \"every layer folds the input space\"].");
    assert!(!drawn.contains("\n> ") && !drawn.starts_with('>'), "{drawn}");
    assert!(!drawn.contains(OWN_WORDS_LEGEND), "{drawn}");
}

#[test]
fn a_list_with_no_verified_citation_is_marked_line_by_line() {
    let drawn = render("Own list:\n- one\n- two\n\nSee [p.3: \"every layer folds the input space\"].");
    assert!(drawn.starts_with("> Own list:\n> - one\n> - two\n\nSee ["), "{drawn}");
}

#[test]
fn a_not_found_citation_is_not_a_link() {
    let drawn = render("It says [p.2: \"deep networks always generalize perfectly\"].");
    assert!(!drawn.contains("nexus-pdf"), "{drawn}");
    assert!(drawn.contains("\u{26a0}"), "a warning stands by it: {drawn}");
    assert!(
        drawn.contains("[p.2: \"deep networks always generalize perfectly\"]"),
        "{drawn}"
    );
    assert!(drawn.contains("not found"), "{drawn}");
}

#[test]
fn a_citation_only_the_page_can_settle_links_to_the_page_and_says_to_check_it() {
    let drawn = render("See [p.1: \"x\"].");
    assert!(drawn.contains("page=1"), "{drawn}");
    assert!(
        drawn.contains("check=1"),
        "its quote is looked for on the page: {drawn}"
    );
    assert!(drawn.contains("check on the page"), "{drawn}");
    let from = drawn.find("(nexus-pdf").unwrap() + 1;
    let href = &drawn[from..from + drawn[from..].find(')').unwrap()];
    let link = QuoteLink::parse(href).expect("a link of ours");
    assert!(
        link.check && link.page == 1 && link.quote.as_deref() == Some("x"),
        "{link:?}"
    );
}

#[test]
fn a_link_keeps_a_path_and_a_quote_with_odd_characters_whole() {
    let link = QuoteLink {
        path: "/My Books/a&b (2).pdf".into(),
        page: 12,
        quote: Some("50% of \"x\" & y=z #1".into()),
        check: true,
    };
    assert_eq!(QuoteLink::parse(&link.href()), Some(link));
    assert_eq!(QuoteLink::parse("https://example.com"), None);
    assert_eq!(QuoteLink::parse("nexus-pdf://open?page=3"), None, "no path");
}

#[test]
fn the_pdf_an_ask_draft_names_is_found_in_its_message() {
    let draft = "> words\n\nFrom A Book, p. 5 (file 9).\nPDF: /books/a book.pdf\n\nCite the book.";
    assert_eq!(ask_path(draft).as_deref(), Some("/books/a book.pdf"));
    assert_eq!(ask_path("no path here"), None);
}

// A quote in a view.

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus quotes fixture {}", uuid::Uuid::new_v4()));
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

fn pdf() -> Vec<u8> {
    crate::pdf::tests::pdf_pages(&[
        "BT /F1 12 Tf 72 720 Td (Chapter one begins here.) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Nothing to see on this page.) Tj ET",
        "BT /F1 12 Tf 72 720 Td (Every layer folds the input space again and again.) Tj ET",
    ])
}

fn pdf_of(view: &mut FileView) -> &mut super::super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// A view of `pdf()` that has not read yet.
fn closed(
    host: &gpui_kit::Entity<Host>,
    dir: &TempDir,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    std::fs::write(dir.0.join("book.pdf"), pdf()).unwrap();
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
        path: dir.0.clone(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: "book.pdf".into(),
        ..Default::default()
    };
    host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx))
    })
}

/// Draw until `done` holds of the view.
fn draw_until(
    view: &gpui_kit::Entity<FileView>,
    cx: &mut gpui_kit::VisualTestContext,
    done: impl Fn(&mut FileView) -> bool,
) {
    for _ in 0..600 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
            view.keep_quote_followed(cx);
            if let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &mut view.state
                && let Some(canvas) = pdf.canvas.as_mut()
            {
                canvas.engine.text(2);
            }
        });
        cx.run_until_parked();
        if view.update(cx, |view, _| done(view)) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the view never got there");
}

fn laid_out(view: &mut FileView) -> bool {
    matches!(&view.state, State::Ready { body: Body::Pdf(pdf), .. }
        if pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some()))
}

/// What the view flashes now, and where.
fn flashed(view: &mut FileView) -> Option<(Look, Where)> {
    pdf_of(view).flash.showing()
}

#[gpui_kit::test]
fn goto_quote_flashes_the_quote_and_records_history(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let dir = TempDir::new();
    let view = closed(&host, &dir, cx);
    draw_until(&view, cx, laid_out);
    view.update(cx, |view, cx| view.goto_quote(3, "layer folds the input", cx));
    draw_until(&view, cx, |view| flashed(view).is_some());
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.page, 3);
        assert_eq!(pdf.back_label(), Some("Back to page 1".to_string()));
        let Some((Look::Tint, Where::Lines(span))) = flashed(view) else {
            panic!("the quote's lines are tinted");
        };
        assert_eq!(span.page, 2);
        let pdf = pdf_of(view);
        let glyphs: String = pdf.canvas.as_ref().unwrap().texts[&2].glyphs[span.first..=span.last]
            .iter()
            .map(|glyph| glyph.text.as_str())
            .collect();
        assert!(glyphs.contains("layer folds the input"), "{glyphs:?}");
        assert!(!glyphs.contains("Chapter"), "{glyphs:?}");
        assert!(
            pdf.canvas.as_ref().unwrap().selection.is_none(),
            "the flash replaces the selection"
        );
    });
}

#[gpui_kit::test]
fn the_flash_appears_and_is_gone_after_its_time_and_is_never_saved(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let dir = TempDir::new();
    let view = closed(&host, &dir, cx);
    draw_until(&view, cx, laid_out);
    draw_until(&view, cx, |view| pdf_of(view).notes.notes.is_some());
    let before = view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        (
            pdf.notes.notes.as_ref().map(|notes| notes.revision()),
            pdf.notes.undo.len(),
        )
    });
    view.update(cx, |view, cx| {
        view.goto_quote(3, "every layer folds the input space", cx)
    });
    draw_until(&view, cx, |view| flashed(view).is_some());
    cx.executor().advance_clock(SHOWN / 2);
    cx.run_until_parked();
    assert!(
        view.update(cx, |view, _| flashed(view).is_some()),
        "still showing half way"
    );
    cx.executor().advance_clock(SHOWN);
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert_eq!(flashed(view), None, "gone when its time is up");
        let pdf = pdf_of(view);
        assert_eq!(
            (
                pdf.notes.notes.as_ref().map(|notes| notes.revision()),
                pdf.notes.undo.len()
            ),
            before,
            "not in the notes, not in the undo history"
        );
        assert!(pdf.canvas.as_ref().unwrap().selection.is_none());
    });
}

#[gpui_kit::test]
fn check_on_the_page_outlines_the_near_match_and_else_the_page(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let dir = TempDir::new();
    let view = closed(&host, &dir, cx);
    draw_until(&view, cx, laid_out);
    // Words a little off from the page's: a near match.
    view.update(cx, |view, cx| {
        view.goto_check(3, "every layer folds the inputs space again and agin", cx)
    });
    draw_until(&view, cx, |view| flashed(view).is_some());
    view.update(cx, |view, _| {
        assert_eq!(pdf_of(view).page, 3, "the page opens");
        let Some((Look::Outline, Where::Lines(span))) = flashed(view) else {
            panic!("the near match is outlined: {:?}", flashed(view));
        };
        assert_eq!(span.page, 2);
        assert!(pdf_of(view).canvas.as_ref().unwrap().selection.is_none());
    });
    // Nothing like it on the page: the page itself.
    view.update(cx, |view, cx| {
        view.goto_check(2, "an equation with no words at all in it", cx)
    });
    draw_until(&view, cx, |view| {
        matches!(flashed(view), Some((Look::Outline, Where::Page(1))))
    });
}

#[gpui_kit::test]
fn a_pdf_not_read_yet_is_jumped_to_the_quote_once_it_is(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let dir = TempDir::new();
    let view = closed(&host, &dir, cx);
    view.update(cx, |view, cx| {
        view.goto_quote(3, "every layer folds the input space", cx)
    });
    assert!(
        view.update(cx, |view, _| matches!(view.state, State::Opening)),
        "asked before it read"
    );
    draw_until(&view, cx, |view| {
        matches!(&view.state, State::Ready { body: Body::Pdf(_), .. }) && flashed(view).is_some()
    });
    view.update(cx, |view, _| {
        assert_eq!(pdf_of(view).page, 3);
        assert!(view.quotes.waiting.is_none(), "nothing is left to show");
    });
}

#[gpui_kit::test]
fn a_quote_that_is_not_on_the_page_goes_to_the_page_and_flashes_nothing(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let dir = TempDir::new();
    let view = closed(&host, &dir, cx);
    draw_until(&view, cx, laid_out);
    view.update(cx, |view, cx| {
        view.goto_quote(2, "words that are nowhere in this book", cx)
    });
    draw_until(&view, cx, |view| view.quotes.waiting.is_none());
    view.update(cx, |view, _| {
        let pdf = pdf_of(view);
        assert_eq!(pdf.page, 2);
        assert!(pdf.canvas.as_ref().unwrap().selection.is_none());
        assert_eq!(flashed(view), None);
    });
}
