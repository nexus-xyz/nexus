use super::*;
use crate::pdf_anchor::{DocText, locate};
use crate::pdf_engine::{Done, Engine, PageText};
use crate::pdf_find::PageIndex;
use crate::pdf_notes::{
    Card, DeskSpot, Hue, Ink, Kind, Note, NoteId, PagePoint, Passage, from_annotations, to_annotations,
};

fn note(id: &str, kind: Kind, hue: Hue, card: Option<Card>) -> Note {
    Note {
        id: NoteId(id.into()),
        hue,
        kind,
        card,
        created: 1_766_400_000,
        edited: 1_766_486_400,
        lifted: None,
    }
    .normal()
}

fn card(text: &str, strokes: Vec<Vec<[f32; 2]>>) -> Card {
    Card {
        text: text.into(),
        ink: Ink { width: 1.5, strokes },
        ..Card::default()
    }
}

/// Every page's text index and glyphs, read by the reader's engine.
fn read(bytes: &[u8]) -> (Vec<Arc<PageIndex>>, Vec<Arc<PageText>>) {
    let (mut engine, opened, mut answered) = Engine::open(Arc::new(bytes.to_vec())).expect("opens");
    let pages = opened.sizes.len();
    engine.index(0);
    for page in 0..pages {
        engine.text(page);
    }
    let mut indexes = vec![None; pages];
    let mut texts = vec![None; pages];
    let mut got = 0;
    while got < 2 * pages {
        match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
            Done::Indexed(page, index) => {
                indexes[page] = Some(index);
                got += 1;
            }
            Done::Text(page, text) => {
                texts[page] = Some(text);
                got += 1;
            }
            _ => {}
        }
    }
    (
        indexes.into_iter().map(Option::unwrap_or_default).collect(),
        texts.into_iter().map(Option::unwrap_or_default).collect(),
    )
}

/// The notes of the prototype on page `page` of a PDF: a card with words and ink, a highlight and a passage note on
/// words of the page (found by the anchor, as the reader finds them), ink on the page, a lifted card and a desk note.
fn notes_on(bytes: &[u8], page: usize) -> (Vec<Note>, impl Fn(&Note) -> Option<Vec<(usize, [f32; 4])>>) {
    let (indexes, texts) = read(bytes);
    let doc = DocText::new(indexes.iter().map(|index| Some(index.folded())));
    let text = doc.page(page).to_owned();
    // Two passages: the first dozen words after the page's first 40 bytes, and a sentence's worth further down.
    let word_start = |from: usize| {
        let from = from.min(text.len());
        text[from..].find(' ').map_or(text.len() + 1, |space| from + space + 1)
    };
    let a = word_start(40.min(text.len() / 4));
    let a_end = word_start(a + 60) - 1;
    let b = word_start(text.len() / 2);
    let b_end = (word_start(b + 100) - 1).min(text.len());
    let passage = |from: usize, to: usize| {
        let anchor = doc.anchor((page, from), (page, to)).expect("an anchor");
        let located = locate(&anchor, &doc).expect("found");
        let (first, _) = indexes[page - 1].glyphs_in(from..to).expect("glyphs");
        let glyph = &texts[page - 1].glyphs[first];
        Passage {
            text: text[from..to].to_owned(),
            anchor,
            at: PagePoint::new(located.start.0, glyph.rect[0], glyph.rect[1]),
        }
    };
    let mut lifted = note(
        "lifted",
        Kind::Spot {
            at: PagePoint::new(page, 60., 600.),
        },
        Hue::Orchid,
        Some(card("Lifted onto the desk; its home stays here.", Vec::new())),
    );
    lifted.lifted = Some(DeskSpot { x: 20., y: 300. });
    let mut with_card = card(
        "This is why the loss falls out of the likelihood.",
        vec![vec![[10., 70.], [60., 74.], [120., 68.]]],
    );
    with_card.offset = [0., -130.];
    let notes = vec![
        note(
            "card",
            Kind::Spot {
                at: PagePoint::new(page, 380., 80.),
            },
            Hue::Apricot,
            Some(card(
                "assumption! Gaussian noise, fixed variance. Check what changes with Laplace noise.",
                vec![
                    vec![[12., 80.], [40., 96.], [70., 84.], [100., 100.]],
                    vec![[20., 105.], [140., 105.]],
                ],
            )),
        ),
        note("highlight", Kind::Passage(passage(a, a_end)), Hue::Mint, None),
        note("passage", Kind::Passage(passage(b, b_end)), Hue::Iris, Some(with_card)),
        note(
            "ink",
            Kind::Ink {
                page,
                ink: Ink {
                    width: 2.,
                    strokes: vec![vec![[60., 700.], [120., 690.], [200., 720.], [260., 700.]]],
                },
            },
            Hue::Ice,
            None,
        ),
        lifted,
        note(
            "desk",
            Kind::Desk {
                at: DeskSpot { x: 900., y: 64. },
            },
            Hue::Apricot,
            Some(card(
                "Heavy-tailed noise: still MSE?",
                vec![vec![[10., 10.], [40., 12.]]],
            )),
        ),
    ];
    // Where each passage is now: its glyphs' line boxes, as the reader tints them.
    let lines = move |note: &Note| {
        let Kind::Passage(passage) = &note.kind else {
            return None;
        };
        let located = locate(&passage.anchor, &doc)?;
        let mut out = Vec::new();
        for (page, range) in doc.pages_of(&located) {
            let (first, last) = indexes[page - 1].glyphs_in(range)?;
            for line in crate::reader::line_boxes(&texts[page - 1].glyphs, first, last) {
                out.push((page, line));
            }
        }
        Some(out)
    };
    (notes, lines)
}

/// Export, read back, compare: the notes come back as they were.
fn round_trip(bytes: &[u8], page: usize) -> (Vec<u8>, Vec<Note>) {
    let (notes, lines) = notes_on(bytes, page);
    let annotations = to_annotations(&notes, &lines);
    let written = write_copy(bytes, &annotations).unwrap_or_else(|error| panic!("not written: {error}"));
    assert!(
        written.starts_with(bytes),
        "an incremental update keeps the original bytes"
    );
    let back = read_annotations(&written).expect("read back");
    let (mut read_notes, skipped) = from_annotations(&back);
    assert_eq!(skipped, 0);
    // The PDF keeps them by page: compare in the order they were made.
    read_notes.sort_by_key(|note| notes.iter().position(|kept| kept.id == note.id));
    assert_eq!(read_notes, notes, "the notes round-trip through the PDF");
    (written, notes)
}

#[test]
fn notes_written_into_a_copy_of_a_pdf_read_back_as_they_were() {
    let line = "BT /F1 12 Tf 72 700 Td (We now apply the recipe to a model that returns one real number. The \
                network therefore predicts the mean of a normal distribution over the target, not the target \
                itself.) Tj 0 -16 Td (Writing out the likelihood of the training set and taking the negative \
                logarithm, every term that does not depend on the parameters drops away.) Tj ET";
    let bytes = crate::pdf::tests::pdf_pages(&[line, line, line]);
    let (written, _) = round_trip(&bytes, 2);
    let again = read_annotations(&written).unwrap();
    assert_eq!(again.len(), 10);
    if let Ok(out) = std::env::var("EXPORT_FIXTURE_OUT") {
        std::fs::write(out, &written).unwrap();
    }
}

/// `EXPORT_PDF=book.pdf EXPORT_PAGE=76 EXPORT_OUT=copy.pdf cargo test -p nexus-desktop-side -- pdf_export --ignored
/// --nocapture`: notes on a page of a real PDF, written into a copy, read back and compared.
#[test]
#[ignore]
fn export_a_real_pdf() {
    let Ok(path) = std::env::var("EXPORT_PDF") else {
        return;
    };
    let page: usize = std::env::var("EXPORT_PAGE")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(1);
    let bytes = std::fs::read(&path).unwrap();
    let started = std::time::Instant::now();
    let (written, notes) = round_trip(&bytes, page);
    println!(
        "{path}: {} notes on page {page} written ({} bytes added) and read back equal in {:.0} ms",
        notes.len(),
        written.len() - bytes.len(),
        started.elapsed().as_secs_f64() * 1000.
    );
    std::fs::write(std::env::var("EXPORT_OUT").unwrap(), &written).unwrap();
}
