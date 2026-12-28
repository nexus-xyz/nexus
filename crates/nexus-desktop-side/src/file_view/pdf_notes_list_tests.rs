//! The Notes list: its groups, its filters, the current row, jumps with history, its keys and its export.
use core::prelude::v1::test;
use std::sync::Arc;

use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window, WindowAppearance, div};

use super::super::super::pdf_anchor::{TextAnchor, TextPosition, TextQuote};
use super::super::super::pdf_layout::Spot;
use super::super::super::pdf_notes::{Card, DeskSpot, Hue, Ink, NoteId, Notes, NotesKey, Passage};
use super::super::{Body, FileView, FileViewState, State};
use super::*;

/// Own only this fixture's UUID directory; never touch application stores or settings.
struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("nexus notes list fixture {}", uuid::Uuid::new_v4()));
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

/// Forty pages with an outline: 1 Introduction (page 1), 2 Shallow networks (page 10), 3 Deep networks (page 20).
fn outlined_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Outlines /First 84 0 R /Count 3 >>",
        "<< /Title (1 Introduction) /Next 85 0 R /Dest [3 0 R /XYZ 0 792 null] >>",
        "<< /Title (2 Shallow networks) /Next 86 0 R /Dest [21 0 R /XYZ 0 792 null] >>",
        "<< /Title (3 Deep networks) /Dest [41 0 R /XYZ 0 792 null] >>",
    ]
    .map(String::from);
    let catalog = "/Outlines 83 0 R";
    super::super::super::pdf::tests::pdf_with_objects(&[""; 40], catalog, &objects)
}

fn pdf_of(view: &mut FileView) -> &mut PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// Open `name` with `bytes` in a 640 px pane, drawn until its canvas is laid out and its notes are loaded.
fn open(
    host: &gpui_kit::Entity<Host>,
    dir: &TempDir,
    name: &str,
    bytes: Vec<u8>,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    std::fs::write(dir.0.join(name), bytes).unwrap();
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
        });
        cx.run_until_parked();
        let ready = view.update(cx, |view, _| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                return false;
            };
            // The outline reads with the document, off the UI thread: a PDF that has one waits for it.
            let outlined = name != "book.pdf" || !pdf.contents.outline.is_empty();
            outlined && pdf.notes.notes.is_some() && pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some())
        });
        if ready {
            return view;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never laid out with its notes");
}

fn highlight(id: &str, page: usize, y: f32, text: &str, words: Option<&str>, hue: Hue) -> Note {
    Note {
        id: NoteId(id.into()),
        hue,
        kind: Kind::Passage(Passage {
            anchor: TextAnchor {
                quote: TextQuote {
                    exact: text.to_lowercase(),
                    prefix: String::new(),
                    suffix: String::new(),
                },
                position: TextPosition { page, start: 0 },
            },
            at: PagePoint::new(page, 72., y),
            text: text.into(),
        }),
        card: words.map(|words| Card {
            text: words.into(),
            ..Card::default()
        }),
        created: 1,
        edited: 1,
        lifted: None,
    }
    .normal()
}

fn sticky(id: &str, page: usize, y: f32, words: &str, hue: Hue) -> Note {
    Note {
        id: NoteId(id.into()),
        ..Note::new(
            Kind::Spot {
                at: PagePoint::new(page, 40., y),
            },
            hue,
            Some(Card {
                text: words.into(),
                ..Card::default()
            }),
        )
    }
}

fn loose(id: &str, words: &str) -> Note {
    Note {
        id: NoteId(id.into()),
        ..Note::new(
            Kind::Desk {
                at: DeskSpot { x: 10., y: 10. },
            },
            Hue::Orchid,
            Some(Card {
                text: words.into(),
                ..Card::default()
            }),
        )
    }
}

fn drawing(id: &str, page: usize) -> Note {
    Note {
        id: NoteId(id.into()),
        ..Note::new(
            Kind::Ink {
                page,
                ink: Ink {
                    width: 1.5,
                    strokes: vec![vec![[300., 100.], [320., 140.]]],
                },
            },
            Hue::Iris,
            None,
        )
    }
}

/// Notes on pages 3 (a highlight), 12 (a note and ink), 14 (a highlight with words) and 25, and two on the desk.
fn book_notes() -> Vec<Note> {
    vec![
        highlight("h3", 3, 100., "Models map inputs to outputs.", None, Hue::Mint),
        sticky("s12", 12, 200., "Compare with the affine case.", Hue::Apricot),
        drawing("d12", 12),
        highlight(
            "h14",
            14,
            50.,
            "Least squares has a closed form.",
            Some("Prove it."),
            Hue::Ice,
        ),
        sticky("s25", 25, 10., "Skim.", Hue::Apricot),
        loose("l1", "Ask about the proof."),
        loose("l2", "Email the author."),
    ]
}

fn store(notes: Vec<Note>) -> Notes {
    let mut store = Notes::new(NotesKey("fixture".into()));
    for note in notes {
        store.add(note).unwrap();
    }
    store
}

fn chapters() -> Vec<Chapter> {
    vec![
        Chapter {
            title: "1 Introduction".into(),
            page: 1,
        },
        Chapter {
            title: "2 Shallow networks".into(),
            page: 10,
        },
        Chapter {
            title: "3 Deep networks".into(),
            page: 20,
        },
    ]
}

fn name(page: usize) -> String {
    page.to_string()
}

/// The list as lines: a heading as "# title", a note as its row's text.
fn lines(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|item| match item {
            Item::Heading { title, .. } => format!("# {title}"),
            Item::Note(row) if row.quoted => format!("“{}”", row.text),
            Item::Note(row) => row.text.clone(),
        })
        .collect()
}

/// Load `notes` into the open PDF, and bring its list up to date for the view at the top of page 1.
fn load(view: &mut FileView, notes: Vec<Note>) {
    let pdf = pdf_of(view);
    pdf.notes.notes = Some(store(notes));
    keep(pdf, Spot::top(1));
}

#[test]
fn the_list_is_in_page_order_grouped_by_chapter() {
    let notes = store(book_notes());
    let list = items(&notes, &chapters(), &Filter::default(), &name);
    assert_eq!(
        lines(&list),
        [
            "# 1 Introduction",
            "“Models map inputs to outputs.”",
            "# 2 Shallow networks",
            // The drawing's top is above the note's.
            "(drawing)",
            "Compare with the affine case.",
            "Prove it.",
            "# 3 Deep networks",
            "Skim.",
            "# On the desk",
            "Ask about the proof.",
            "Email the author.",
        ]
    );
    let Item::Heading { count, .. } = &list[2] else {
        panic!("a heading");
    };
    assert_eq!(*count, 3);
    let Item::Note(row) = &list[1] else {
        panic!("a note");
    };
    assert_eq!(row.name.as_deref(), Some("3"));
    assert_eq!(row.hue, Hue::Mint);
    assert_eq!(row.label, "Highlight, page 3: Models map inputs to outputs.");
}

#[test]
fn a_pdf_without_an_outline_lists_one_group_called_notes() {
    let notes = store(book_notes());
    let list = items(&notes, &[], &Filter::default(), &name);
    let headings: Vec<String> = lines(&list).into_iter().filter(|line| line.starts_with("# ")).collect();
    assert_eq!(headings, ["# Notes", "# On the desk"]);
}

#[test]
fn the_desk_group_holds_only_loose_notes_and_comes_last() {
    let mut lifted = sticky("up", 4, 10., "Lifted off its page.", Hue::Mint);
    lifted.lifted = Some(DeskSpot { x: 5., y: 5. });
    let notes = store(vec![lifted, loose("l1", "Loose.")]);
    let list = items(&notes, &chapters(), &Filter::default(), &name);
    assert_eq!(
        lines(&list),
        ["# 1 Introduction", "Lifted off its page.", "# On the desk", "Loose."],
        "a lifted note stays with its chapter"
    );
    let Item::Note(row) = &list[3] else {
        panic!("a note");
    };
    assert_eq!(
        (row.name.as_deref(), row.point),
        (None, None),
        "no page, nowhere to jump"
    );
    assert!(row.label.starts_with("Note on the desk: "));
}

#[test]
fn colours_toggle_and_the_text_filter_matches_words_and_quotes() {
    let notes = store(book_notes());
    let mut by = Filter::default();
    by.toggle(Hue::Apricot);
    let list = items(&notes, &chapters(), &by, &name);
    assert_eq!(
        lines(&list),
        [
            "# 2 Shallow networks",
            "Compare with the affine case.",
            "# 3 Deep networks",
            "Skim."
        ],
        "headings of empty groups go"
    );
    by.toggle(Hue::Mint);
    assert_eq!(items(&notes, &chapters(), &by, &name).len(), 6, "two colours on");
    by.toggle(Hue::Apricot);
    by.toggle(Hue::Mint);
    assert_eq!(items(&notes, &chapters(), &by, &name).len(), 11, "none on is all");

    let by = Filter {
        text: " CLOSED form ".into(),
        ..Filter::default()
    };
    assert_eq!(
        lines(&items(&notes, &chapters(), &by, &name)),
        ["# 2 Shallow networks", "Prove it."],
        "the quote matches, ignoring case, though the row shows the words"
    );
    let by = Filter {
        text: "proof".into(),
        hues: vec![Hue::Orchid],
    };
    assert_eq!(
        lines(&items(&notes, &chapters(), &by, &name)),
        ["# On the desk", "Ask about the proof."],
        "a colour and a text together"
    );
}

#[test]
fn the_row_nearest_the_view_is_current() {
    let notes = store(book_notes());
    let list = items(&notes, &chapters(), &Filter::default(), &name);
    let tall = |_: usize| Some(800.);
    let at = |page, down| Spot { page, down };
    // Item 1 is the highlight on page 3, 3 and 4 the drawing and the note on page 12 (the drawing's top is higher).
    assert_eq!(
        nearest(&list, at(1, 0.), &tall),
        Some(1),
        "before every note: the first"
    );
    assert_eq!(nearest(&list, at(3, 0.5), &tall), Some(1));
    assert_eq!(
        nearest(&list, at(12, 0.), &tall),
        Some(3),
        "the drawing, near the top of 12"
    );
    assert_eq!(
        nearest(&list, at(12, 0.3), &tall),
        Some(4),
        "the note, a quarter of the way down"
    );
    assert_eq!(
        nearest(&list, at(40, 0.), &tall),
        Some(7),
        "past the last: the last on a page"
    );
    assert_eq!(nearest(&[], at(1, 0.), &tall), None);
    // Without page heights a note is at its page's top.
    assert_eq!(nearest(&list, at(14, 0.9), &|_| None), Some(5));
}

#[gpui_kit::test]
fn the_notes_key_opens_the_tab_and_the_contents_key_switches_back(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", outlined_pdf(), cx);
    view.update_in(cx, |view, window, cx| {
        assert!(!pdf_of(view).contents.shows());
        view.toggle_notes(window, cx);
        let contents = &pdf_of(view).contents;
        assert!(contents.shows() && contents.tab == Tab::Notes);
        assert!(contents.list.filter.is_some(), "its filter is made, and has focus");
        // ⌥⌘3 with the notes shown shows the contents; again, it closes.
        view.toggle_contents(window, cx);
        let contents = &pdf_of(view).contents;
        assert!(contents.shows() && contents.tab == Tab::Contents);
        view.toggle_contents(window, cx);
        assert!(!pdf_of(view).contents.shows());
        // ⌥⌘4 from the contents shows the notes; again, it closes.
        view.toggle_contents(window, cx);
        view.toggle_notes(window, cx);
        assert!(pdf_of(view).contents.tab == Tab::Notes && pdf_of(view).contents.shows());
        view.toggle_notes(window, cx);
        assert!(!pdf_of(view).contents.shows());
    });
}

#[gpui_kit::test]
fn the_notes_tab_shows_in_a_pdf_without_an_outline(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "plain.pdf", super::super::super::pdf::tests::pdf(3), cx);
    view.update_in(cx, |view, window, cx| {
        view.toggle_contents(window, cx);
        assert!(!pdf_of(view).contents.shows(), "no contents to show");
        view.toggle_notes(window, cx);
        assert!(pdf_of(view).contents.shows());
        view.toggle_contents(window, cx);
        assert!(
            pdf_of(view).contents.tab == Tab::Notes,
            "the contents key does nothing here"
        );
    });
}

#[gpui_kit::test]
fn a_row_jumps_to_its_note_records_history_and_back_returns(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", outlined_pdf(), cx);
    view.update_in(cx, |view, window, cx| {
        load(view, book_notes());
        view.toggle_notes(window, cx);
        assert_eq!(pdf_of(view).back_label(), None);
        view.jump_to_note(&NoteId("h14".into()), window, cx);
        let pdf = pdf_of(view);
        assert_eq!(pdf.page, 14);
        assert_eq!(pdf.back_label(), Some("Back to page 1".into()));
        assert!(pdf.contents.shows(), "beside the pages the sidebar stays");
        let chosen = pdf.contents.list.chosen.and_then(|ix| pdf.contents.list.id_at(ix));
        assert_eq!(chosen, Some(NoteId("h14".into())));
        // A note on the desk has no page: nothing moves, and no jump is recorded.
        view.jump_to_note(&NoteId("l1".into()), window, cx);
        assert_eq!(pdf_of(view).page, 14);
        assert!(view.travel(true, cx), "back goes where the one jump left");
    });
}

#[gpui_kit::test]
fn in_a_narrow_pane_the_notes_list_closes_after_a_jump(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", outlined_pdf(), cx);
    view.update_in(cx, |view, window, cx| {
        load(view, book_notes());
        view.width = 380.;
        view.toggle_notes(window, cx);
        view.jump_to_note(&NoteId("s25".into()), window, cx);
        assert_eq!(pdf_of(view).page, 25);
        assert!(!pdf_of(view).contents.shows());
    });
}

#[gpui_kit::test]
fn the_arrow_keys_pass_over_headings_and_enter_jumps_and_escape_clears_the_filter(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", outlined_pdf(), cx);
    view.update_in(cx, |view, window, cx| {
        load(view, book_notes());
        view.toggle_notes(window, cx);
        let chosen = |view: &mut FileView| {
            let list = &pdf_of(view).contents.list;
            list.chosen_id().map(|id| id.0)
        };
        assert_eq!(chosen(view), None);
        assert!(view.notes_key("down", window, cx));
        assert_eq!(chosen(view).as_deref(), Some("h3"));
        assert!(view.notes_key("down", window, cx));
        assert_eq!(
            chosen(view).as_deref(),
            Some("d12"),
            "the heading between is passed over"
        );
        assert!(view.notes_key("up", window, cx));
        assert!(view.notes_key("up", window, cx));
        assert_eq!(chosen(view).as_deref(), Some("h3"), "and the first is the first");
        for _ in 0..20 {
            view.notes_key("down", window, cx);
        }
        assert_eq!(chosen(view).as_deref(), Some("l2"), "stops at the last");
        assert!(view.notes_key("enter", window, cx));
        assert_eq!(pdf_of(view).page, 1, "a desk note has no page");

        pdf_of(view).contents.list.filter_by("skim");
        keep(pdf_of(view), Spot::top(1));
        assert_eq!(
            chosen(view).as_deref(),
            Some("s25"),
            "a filter starts the keys on its first row"
        );
        assert!(view.notes_key("enter", window, cx));
        assert_eq!(pdf_of(view).page, 25);
        assert!(view.notes_key("escape", window, cx));
        keep(pdf_of(view), Spot::top(1));
        assert_eq!(pdf_of(view).contents.list.count(), 7);
        assert!(
            !view.notes_key("escape", window, cx),
            "with none to clear the key goes on"
        );
        assert!(!view.notes_key("a", window, cx));
    });
}

#[gpui_kit::test]
fn the_list_follows_the_notes_and_marks_the_row_nearest_the_reading(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", outlined_pdf(), cx);
    view.update_in(cx, |view, window, cx| {
        load(view, book_notes());
        view.toggle_notes(window, cx);
        let pdf = pdf_of(view);
        assert_eq!(pdf.contents.list.count(), 7);
        assert_eq!(pdf.contents.list.current, Some(1), "the first note, before them all");
        keep(pdf, Spot::top(25));
        let list = &pdf.contents.list;
        assert_eq!(list.current.and_then(|ix| list.id_at(ix)), Some(NoteId("s25".into())));
        // A note added later shows without a rebuild by hand.
        pdf.notes
            .notes
            .as_mut()
            .unwrap()
            .add(sticky("new", 26, 5., "Added later.", Hue::Iris))
            .unwrap();
        keep(pdf, Spot::top(26));
        let list = &pdf.contents.list;
        assert_eq!(list.count(), 8);
        assert_eq!(list.current.and_then(|ix| list.id_at(ix)), Some(NoteId("new".into())));
    });
}

#[gpui_kit::test]
fn export_copies_the_markdown_of_the_notes_the_list_shows(cx: &mut TestAppContext) {
    let _settings = crate::paths::IsolatedAppSettings::new();
    init(cx);
    let dir = TempDir::new();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, &dir, "book.pdf", outlined_pdf(), cx);
    view.update_in(cx, |view, window, cx| {
        load(view, book_notes());
        view.toggle_notes(window, cx);
        view.copy_notes_markdown(cx);
        let all = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
        assert!(
            all.starts_with(
                "# Notes on book\n\n## 1 Introduction\n\n> Models map inputs to outputs.\n\n— book, p. 3 of the PDF\n"
            ),
            "{all}"
        );
        assert!(
            all.contains("## 2 Shallow networks\n\n(drawing) p. 12 of the PDF\n"),
            "{all}"
        );
        assert!(
            all.ends_with("## On the desk\n\nAsk about the proof.\n\n---\n\nEmail the author.\n"),
            "{all}"
        );

        // With a colour on, the export holds what the list shows.
        pdf_of(view).contents.list.by.toggle(Hue::Apricot);
        view.copy_notes_markdown(cx);
        let apricot = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
        assert!(
            apricot.contains("Compare with the affine case.") && apricot.contains("Skim."),
            "{apricot}"
        );
        assert!(
            !apricot.contains("Models map") && !apricot.contains("On the desk"),
            "{apricot}"
        );
        assert!(export_text(pdf_of(view)).is_some());
    });
    view.update_in(cx, |view, _, _| {
        // No notes: nothing to export.
        pdf_of(view).notes.notes = Some(store(Vec::new()));
        assert_eq!(export_text(pdf_of(view)), None);
    });
}
