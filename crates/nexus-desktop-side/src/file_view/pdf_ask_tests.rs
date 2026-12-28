//! Ask the agent about a selection: the passage with its printed and file page, the title and the path, over pages
//! whose text has not come yet, and the menu's row.
use core::prelude::v1::test;
use std::sync::Arc;

use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window, WindowAppearance, div};

use super::super::super::reader::Mark;
use super::super::{Body, FileView, FileViewState, State};
use super::*;

/// Own only this fixture's UUID directory; never touch application stores or settings.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus ask fixture {}", uuid::Uuid::new_v4()));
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

/// Three pages, printed 55 to 57, with an author and a title, a sentence on each.
fn book_pdf() -> Vec<u8> {
    let streams: Vec<String> = [
        "Deep networks generalize.",
        "Depth buys expressive power.",
        "Width buys parallel work.",
    ]
    .iter()
    .map(|sentence| format!("BT /F1 12 Tf 72 600 Td ({sentence}) Tj ET"))
    .collect();
    crate::pdf::tests::pdf_described(
        &streams.iter().map(String::as_str).collect::<Vec<_>>(),
        "/PageLabels << /Nums [0 << /S /D /St 55 >>] >>",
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

/// Open `book.pdf` in a 640 px pane and draw until its canvas is laid out.
fn open<'a>(
    dir: &TempDir,
    cx: &'a mut TestAppContext,
) -> (gpui_kit::Entity<FileView>, &'a mut gpui_kit::VisualTestContext) {
    init(cx);
    std::fs::write(dir.0.join("book.pdf"), book_pdf()).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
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
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        let laid_out = view.update(cx, |view, _| {
            matches!(&view.state, State::Ready { body: Body::Pdf(pdf), .. }
                if pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some()))
        });
        if laid_out {
            return (view, cx);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never laid out");
}

/// Select the whole of page `page` (from 0).
fn select_page(view: &mut FileView, page: usize) {
    pdf_of(view).canvas.as_mut().unwrap().selection = Some((
        Mark { page, glyph: 0 },
        Mark {
            page,
            glyph: usize::MAX,
        },
    ));
}

#[gpui_kit::test]
fn the_passage_comes_with_its_printed_page_its_file_page_the_title_and_the_full_path(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    // Nothing selected: nothing to ask about.
    assert_eq!(view.update(cx, |view, _| view.ask_selection()), PdfAsk::Nothing);
    // Page 2 of the file is printed 56; read its text first.
    for _ in 0..400 {
        view.update_in(cx, |view, window, cx| {
            pdf_of(view).canvas.as_mut().unwrap().engine.text(1);
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        if view.update(cx, |view, _| {
            pdf_of(view).canvas.as_ref().unwrap().texts.contains_key(&1)
        }) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let asked = view.update(cx, |view, _| {
        select_page(view, 1);
        view.ask_selection()
    });
    assert_eq!(
        asked,
        PdfAsk::Passage(PdfPassage {
            text: "Depth buys expressive power.".into(),
            book: "Understanding Deep Learning".into(),
            pages: "p. 56 (file 2)".into(),
            path: dir.0.join("book.pdf").to_string_lossy().into_owned(),
        })
    );
}

#[gpui_kit::test]
fn a_selection_over_a_page_not_read_yet_waits_for_its_text_and_then_answers(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    let mut waited = false;
    for _ in 0..400 {
        let asked = view.update(cx, |view, _| {
            select_page(view, 2);
            view.ask_selection()
        });
        match asked {
            PdfAsk::Waiting => waited = true,
            PdfAsk::Passage(passage) => {
                assert!(waited, "the third page's text was read before the first ask");
                assert_eq!(passage.text, "Width buys parallel work.");
                assert_eq!(passage.pages, "p. 57 (file 3)");
                return;
            }
            PdfAsk::Nothing => panic!("a selection is made"),
        }
        view.update_in(cx, |view, window, cx| view.draw_pdf(window, cx));
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the passage never came");
}

#[gpui_kit::test]
fn the_menus_ask_row_closes_the_menu(cx: &mut TestAppContext) {
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    view.update_in(cx, |view, window, cx| {
        select_page(view, 0);
        view.open_pdf_menu(gpui_kit::point(gpui_kit::px(100.), gpui_kit::px(100.)), window, cx);
        assert!(
            pdf_of(view).menu.is_some(),
            "a right click over a selection opens the menu"
        );
        view.ask_from_menu(window, cx);
        assert!(pdf_of(view).menu.is_none(), "asking closes it");
    });
}
