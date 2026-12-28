use super::*;
use crate::pdf_anchor::{TextAnchor, TextPosition, TextQuote};
use crate::pdf_layout::Spot;
use crate::pdf_notes::{Card, DeskSpot, Hue, Ink, NoteId, PagePoint, Passage};

fn highlight(id: &str, page: usize, y: f32, text: &str, words: Option<&str>) -> Note {
    Note {
        id: NoteId(id.into()),
        hue: Hue::Mint,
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

fn sticky(id: &str, page: usize, y: f32, words: &str) -> Note {
    Note::new(
        Kind::Spot {
            at: PagePoint::new(page, 40., y),
        },
        Hue::Apricot,
        Some(Card {
            text: words.into(),
            ..Card::default()
        }),
    )
    .with_id(id)
}

fn drawn(id: &str, page: usize) -> Note {
    Note::new(
        Kind::Ink {
            page,
            ink: Ink {
                width: 1.5,
                strokes: vec![vec![[10., 10.], [20., 30.]]],
            },
        },
        Hue::Iris,
        None,
    )
    .with_id(id)
}

fn loose(id: &str, words: &str) -> Note {
    Note::new(
        Kind::Desk {
            at: DeskSpot { x: 20., y: 20. },
        },
        Hue::Orchid,
        Some(Card {
            text: words.into(),
            ..Card::default()
        }),
    )
    .with_id(id)
}

trait WithId {
    fn with_id(self, id: &str) -> Self;
}
impl WithId for Note {
    fn with_id(mut self, id: &str) -> Self {
        self.id = NoteId(id.into());
        self
    }
}

fn entry_at(title: &str, depth: usize, page: usize) -> Entry {
    Entry {
        title: title.into(),
        depth,
        to: Some(Spot { page, down: 0. }),
        open: true,
        end: 0,
    }
}

fn outline() -> Vec<Chapter> {
    chapters(&[
        entry_at("1 Introduction", 0, 15),
        entry_at("1.1 Supervised learning", 1, 16),
        entry_at("5 Loss functions", 0, 70),
        entry_at("5.1 Maximum likelihood", 1, 71),
        entry_at("Notes", 0, 500),
    ])
}

/// Labels as the book prints them: the file's pages 15 on are 1 and up.
fn printed(page: usize) -> Option<String> {
    page.checked_sub(14).filter(|n| *n > 0).map(|n| n.to_string())
}

fn book() -> Info {
    Info {
        title: Some("Understanding Deep Learning: A Primer".into()),
        author: Some("Simon J. D. Prince".into()),
    }
}

/// Seven notes of a book: two before its first chapter, one in each of two chapters, ink, and two on the desk.
fn fixture() -> Vec<Note> {
    vec![
        sticky("a", 3, 100., "Read the preface first."),
        highlight("b", 16, 200., "A model is a family of functions.", None),
        highlight(
            "c",
            71,
            300.,
            "Maximum likelihood picks the parameters\nthat make the data likely.",
            Some("The core idea of the chapter."),
        ),
        drawn("d", 71),
        highlight("e", 72, 50., "Cross-entropy loss.", Some("# not a heading")),
        loose("f", "Ask about the proof."),
        loose("g", "Email the author."),
    ]
}

fn in_order(notes: &[Note]) -> Vec<&Note> {
    let mut store = crate::pdf_notes::Notes::new(crate::pdf_notes::NotesKey("k".into()));
    for note in notes {
        store.add(note.clone()).unwrap();
    }
    let ids: Vec<NoteId> = store.in_page_order().iter().map(|note| note.id.clone()).collect();
    ids.iter()
        .map(|id| notes.iter().find(|note| &note.id == id).unwrap())
        .collect()
}

#[test]
fn chapters_are_the_top_level_entries_that_go_somewhere_in_page_order() {
    let mut entries = vec![
        entry_at("2 Later", 0, 90),
        entry_at("1 Earlier", 0, 20),
        entry_at("1.1 Inside", 1, 21),
    ];
    entries.push(Entry {
        to: None,
        ..entry_at("Dangling", 0, 1)
    });
    let titles: Vec<String> = chapters(&entries).into_iter().map(|chapter| chapter.title).collect();
    assert_eq!(titles, ["1 Earlier", "2 Later"]);
}

#[test]
fn notes_group_by_chapter_in_page_order_with_the_desk_last() {
    let notes = fixture();
    let ordered = in_order(&notes);
    let groups = group(&ordered, &outline());
    let seen: Vec<(&str, Vec<&str>)> = groups
        .iter()
        .map(|group| {
            (
                group.title.as_str(),
                group.notes.iter().map(|note| note.id.0.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("Notes", vec!["a"]),
            ("1 Introduction", vec!["b"]),
            // The drawing's top is above the highlight's line.
            ("5 Loss functions", vec!["d", "c", "e"]),
            ("On the desk", vec!["f", "g"]),
        ]
    );
    assert!(groups[3].desk && !groups[2].desk);
}

#[test]
fn a_pdf_without_an_outline_has_one_group_and_the_desk() {
    let notes = fixture();
    let ordered = in_order(&notes);
    let groups = group(&ordered, &[]);
    let titles: Vec<&str> = groups.iter().map(|group| group.title.as_str()).collect();
    assert_eq!(titles, ["Notes", "On the desk"]);
    assert_eq!(groups[0].notes.len(), 5);
    assert!(group(&[], &outline()).is_empty());
}

#[test]
fn a_chapter_heading_splits_its_number_from_its_title() {
    assert_eq!(heading("5 Loss functions"), "5 · LOSS FUNCTIONS");
    assert_eq!(heading("12.3 Why it works"), "12.3 · WHY IT WORKS");
    assert_eq!(heading("Preface"), "PREFACE");
    assert_eq!(heading("2020 vision"), "2020 · VISION");
    assert_eq!(heading("7"), "7");
}

#[test]
fn the_export_is_markdown_grouped_by_chapter_with_quotes_words_and_citations() {
    let notes = fixture();
    let ordered = in_order(&notes);
    let groups = group(&ordered, &outline());
    let info = book();
    let source = Source {
        info: &info,
        path: "/books/udl.pdf",
        printed: &printed,
    };
    let expected = "\
# Notes on Understanding Deep Learning

## Notes

Read the preface first.

— Simon J. D. Prince, Understanding Deep Learning, p. 3 of the PDF

## 1 Introduction

> A model is a family of functions.

— Simon J. D. Prince, Understanding Deep Learning, p. 2

## 5 Loss functions

(drawing) p. 57

---

> Maximum likelihood picks the parameters
> that make the data likely.

The core idea of the chapter.

— Simon J. D. Prince, Understanding Deep Learning, p. 57

---

> Cross-entropy loss.

\\# not a heading

— Simon J. D. Prince, Understanding Deep Learning, p. 58

## On the desk

Ask about the proof.

---

Email the author.
";
    assert_eq!(markdown(&groups, &source), expected);
}

#[test]
fn the_export_of_a_pdf_without_an_outline_has_one_heading() {
    let notes = vec![
        highlight("x", 20, 10., "Only a quote.", None),
        sticky("y", 21, 10., "Only words."),
    ];
    let ordered = in_order(&notes);
    let groups = group(&ordered, &[]);
    let info = Info {
        title: None,
        author: None,
    };
    let source = Source {
        info: &info,
        path: "/books/scan.pdf",
        printed: &|_| None,
    };
    assert_eq!(
        markdown(&groups, &source),
        "\
# Notes on scan

## Notes

> Only a quote.

— scan, p. 20 of the PDF

---

Only words.

— scan, p. 21 of the PDF
"
    );
}

#[test]
fn a_pdf_with_no_title_or_author_cites_its_file_name_and_the_printed_page() {
    let notes = vec![highlight("x", 70, 100., "Words.", None), drawn("y", 70)];
    let ordered = in_order(&notes);
    let groups = group(&ordered, &[]);
    let info = Info::default();
    let source = Source {
        info: &info,
        path: "reading/UnderstandingDeepLearning.pdf",
        printed: &printed,
    };
    let text = markdown(&groups, &source);
    assert!(text.contains("— UnderstandingDeepLearning, p. 56\n"), "{text}");
    assert!(text.contains("(drawing) p. 56\n"), "{text}");
    assert!(text.starts_with("# Notes on UnderstandingDeepLearning\n"), "{text}");
}

#[test]
fn an_empty_note_and_a_pdf_without_notes_say_so() {
    let notes = vec![sticky("x", 16, 10., "  ")];
    let ordered = in_order(&notes);
    let groups = group(&ordered, &outline());
    let info = book();
    let source = Source {
        info: &info,
        path: "b.pdf",
        printed: &printed,
    };
    assert!(markdown(&groups, &source).contains("(empty note)\n\n— Simon J. D. Prince"));
    assert_eq!(
        markdown(&[], &source),
        "# Notes on Understanding Deep Learning\n\nNo notes.\n"
    );
}

#[test]
fn what_a_note_says_is_its_quote_its_words_or_its_drawing() {
    let both = highlight("a", 1, 0., "Quote.", Some("Words."));
    assert_eq!(
        words(&both),
        Words {
            quote: Some("Quote."),
            words: Some("Words."),
            drawing: false
        }
    );
    assert!(words(&drawn("b", 1)).drawing);
    assert!(!words(&sticky("c", 1, 0., "")).drawing, "no ink, no drawing");
}
