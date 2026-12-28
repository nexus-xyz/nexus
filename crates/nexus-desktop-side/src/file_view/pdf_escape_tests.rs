//! Esc across every notes feature of the PDF reader at once: a stroke being drawn, a note typed in, every popover open,
//! a tool in hand, a note selected, the find bar, the go-to-page field and the Notes list's filter over the pages. Each
//! Esc closes the next in the design's order, and only then is Esc the window's.

use core::prelude::v1::test;

use gpui_kit::{Entity, TestAppContext, VisualTestContext, WindowAppearance, point, px};

use super::pdf_ink::{Live, Target};
use super::pdf_marks::MarkupTool;
use super::*;
use crate::pdf_notes::{Hue, NoteId};
use crate::reader::Mark;

/// Own only this fixture's directory.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus pdf escape {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).expect("create the fixture directory");
        std::fs::write(
            path.join("paper.pdf"),
            crate::pdf::tests::pdf_pages(&[
                "BT /F1 12 Tf 72 700 Td (Shallow networks can approximate any function.) Tj ET",
                "BT /F1 12 Tf 72 700 Td (Deep ones generalize better with fewer parameters.) Tj ET",
            ]),
        )
        .unwrap();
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
        )))
    });
}

fn pdf_of(view: &mut FileView) -> &mut PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// Draw until the canvas shows its pages with the notes loaded.
fn settle(view: &Entity<FileView>, cx: &mut VisualTestContext) {
    for _ in 0..400 {
        cx.run_until_parked();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let ready = view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            pdf.notes.notes.is_some()
                && pdf
                    .canvas
                    .as_ref()
                    .is_some_and(|canvas| canvas.layout.is_some() && !canvas.shown.is_empty())
        });
        if ready && cx.debug_bounds("pdf-toolbar").is_some() {
            cx.executor().advance_clock(FLIP * 2);
            cx.run_until_parked();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never showed");
}

/// Open the fixture in a window 520 wide: narrow enough that the sidebar lies over the pages.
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
    cx.simulate_resize(gpui_kit::size(px(520.), px(700.)));
    settle(&view, cx);
    view.update_in(cx, |view, window, cx| view.focus_pdf(window, cx));
    cx.run_until_parked();
    (view, cx)
}

/// Ask for page `page`'s (from 0) text until it has come.
fn read_text(view: &Entity<FileView>, page: usize, cx: &mut VisualTestContext) {
    for _ in 0..400 {
        let read = view.update(cx, |view, _| {
            let canvas = pdf_of(view).canvas.as_mut().unwrap();
            canvas.engine.text(page);
            canvas.texts.contains_key(&page)
        });
        if read {
            return;
        }
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("page {page}'s text never came");
}

fn takes_escape(view: &Entity<FileView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| view.read(cx).pdf_takes_escape(window, cx))
}

fn escape(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
}

/// What is open, in the design's order.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Open {
    stroke: bool,
    typing: bool,
    passage_popover: bool,
    flag_preview: bool,
    view_menu: bool,
    card_menu: bool,
    desk_pile: bool,
    tool: bool,
    selected: bool,
    find: bool,
    goto: bool,
    filter: bool,
    sidebar: bool,
}

fn open_now(view: &Entity<FileView>, cx: &mut VisualTestContext) -> Open {
    let card_menu = cx.debug_bounds("pdf-note-menu").is_some();
    view.update(cx, |view, _| {
        let flag_preview = view.flag_preview_shown();
        let pdf = pdf_of(view);
        Open {
            stroke: pdf.notes.ink.live.is_some(),
            typing: pdf.notes.editing().is_some(),
            passage_popover: pdf.notes.passages.open(),
            flag_preview,
            view_menu: pdf.view_menu,
            card_menu,
            desk_pile: pdf.notes.lift.pile_open,
            tool: pdf.notes.tool != MarkupTool::None,
            selected: pdf.notes.selected.is_some(),
            find: pdf.find.open,
            goto: pdf.goto.is_some(),
            filter: pdf.contents.list.filtering(),
            sidebar: pdf.contents.sidebar.open,
        }
    })
}

#[gpui_kit::test]
fn escape_closes_every_open_thing_of_the_pdf_reader_one_at_a_time_in_the_designs_order(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (view, cx) = open(&dir, cx);
    read_text(&view, 0, cx);

    // The Notes list over the pages, its filter holding words.
    view.update_in(cx, |view, window, cx| view.toggle_notes(window, cx));
    cx.run_until_parked();
    cx.simulate_input("zz");
    cx.run_until_parked();
    // The find bar.
    view.update_in(cx, |view, window, cx| view.open_find(window, cx));
    cx.run_until_parked();
    // A highlight, its popover open.
    view.update_in(cx, |view, window, cx| {
        pdf_of(view).canvas.as_mut().unwrap().selection =
            Some((Mark { page: 0, glyph: 0 }, Mark { page: 0, glyph: 15 }));
        assert!(view.highlight_selection(Some(Hue::Ice), false, window, cx));
    });
    let mut line = None;
    for _ in 0..200 {
        view.update(cx, |view, cx| view.keep_passages_found(cx));
        cx.run_until_parked();
        line = view.update(cx, |view, _| {
            let pdf = pdf_of(view);
            let glyphs = &pdf.canvas.as_ref()?.texts.get(&0)?.glyphs;
            let drawn = super::pdf_passages::drawn_on(pdf.notes.notes.as_ref()?, &pdf.notes.passages, 0, glyphs, None);
            drawn.first().and_then(|drawn| drawn.lines.first().copied())
        });
        if line.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let line = line.expect("the highlight drawn");
    view.update(cx, |view, cx| {
        let middle = ((line[0] + line[2]) / 2., (line[1] + line[3]) / 2.);
        assert!(view.click_passage(0, middle, point(px(200.), px(300.)), cx));
    });
    // A note on the last page, its flag's preview showing.
    let ahead: NoteId = view.update_in(cx, |view, window, cx| {
        let id = view.place_note(2, [60., 80.], None, window, cx).expect("a note");
        view.stop_editing(true, window, cx);
        id
    });
    view.update(cx, |view, cx| view.hover_flag(ahead, true, cx));
    cx.executor().advance_clock(super::pdf_canvas::PREVIEW_DELAY * 2);
    cx.run_until_parked();
    // A card typed in, its menu open; the pen in hand, a stroke being drawn; the View menu; the desk's pile.
    view.update_in(cx, |view, window, cx| {
        let card = view.place_note(1, [60., 300.], None, window, cx).expect("a card");
        view.toggle_markup_tool(MarkupTool::Pen, window, cx);
        pdf_of(view).notes.ink.live = Some(Live::new(Target::Page(1), [100., 400.], std::time::Instant::now()));
        view.start_editing(&card, window, cx);
        view.open_card_menu(card, point(px(100.), px(100.)), window, cx);
        let pdf = pdf_of(view);
        pdf.view_menu = true;
        pdf.notes.lift.pile_open = true;
        cx.notify();
    });
    cx.run_until_parked();

    let all = Open {
        stroke: true,
        typing: true,
        passage_popover: true,
        flag_preview: true,
        view_menu: true,
        card_menu: true,
        desk_pile: true,
        tool: true,
        selected: true,
        find: true,
        goto: false,
        filter: true,
        sidebar: true,
    };
    assert_eq!(open_now(&view, cx), all, "everything open at once");
    assert!(takes_escape(&view, cx));

    // 1. The drag: the stroke is dropped.
    escape(cx);
    let after = Open { stroke: false, ..all };
    assert_eq!(open_now(&view, cx), after);
    // 2. Typing ends.
    escape(cx);
    let after = Open { typing: false, ..after };
    assert_eq!(open_now(&view, cx), after);
    // 3. Every popover at once.
    escape(cx);
    let after = Open {
        passage_popover: false,
        flag_preview: false,
        view_menu: false,
        card_menu: false,
        desk_pile: false,
        ..after
    };
    assert_eq!(open_now(&view, cx), after);
    // 4. The tool goes back to the pointer.
    escape(cx);
    let after = Open { tool: false, ..after };
    assert_eq!(open_now(&view, cx), after);
    // 5. The note selected is let go.
    escape(cx);
    let after = Open {
        selected: false,
        ..after
    };
    assert_eq!(open_now(&view, cx), after);
    // 6. The find bar.
    assert!(takes_escape(&view, cx), "the find bar holds the next Esc");
    escape(cx);
    let after = Open { find: false, ..after };
    assert_eq!(open_now(&view, cx), after);
    assert!(!takes_escape(&view, cx), "from the page, nothing is left: the window's");

    // 7. The go-to-page field, in its own field: only the field closes.
    view.update_in(cx, |view, window, cx| view.start_goto(window, cx));
    cx.run_until_parked();
    assert!(open_now(&view, cx).goto && takes_escape(&view, cx));
    escape(cx);
    assert_eq!(open_now(&view, cx), after);
    assert!(!takes_escape(&view, cx));

    // 8. The sidebar's filter: its words clear, then the sidebar over the pages closes.
    view.update_in(cx, |view, window, cx| {
        view.toggle_notes(window, cx);
        view.toggle_notes(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(open_now(&view, cx), after, "the filter keeps its words");
    assert!(takes_escape(&view, cx));
    escape(cx);
    let after = Open { filter: false, ..after };
    assert_eq!(open_now(&view, cx), after);
    assert!(takes_escape(&view, cx), "a sidebar over the pages still holds Esc");
    escape(cx);
    let after = Open {
        sidebar: false,
        ..after
    };
    assert_eq!(open_now(&view, cx), after);

    // 9. Nothing left: Esc is the window's.
    assert!(!takes_escape(&view, cx));
}
