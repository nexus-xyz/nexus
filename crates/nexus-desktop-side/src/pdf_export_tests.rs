use super::*;
use crate::pdf_anchor::{DocText, locate};
use crate::pdf_engine::{Done, Engine, PageText};
use crate::pdf_export_syntax::{Layout, LayoutError, Value, read_layout};
use crate::pdf_find::PageIndex;
use crate::pdf_notes::{
    Card, DeskSpot, Hue, Ink, Kind, Note, NoteId, PagePoint, Passage, from_annotations, to_annotations,
};

pub(crate) fn note(id: &str, kind: Kind, hue: Hue, card: Option<Card>) -> Note {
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

pub(crate) fn card(text: &str, strokes: Vec<Vec<[f32; 2]>>) -> Card {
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

/// The notes on page `page` of a PDF: a card with words and ink, a highlight and a passage note on words of the page
/// (found by the anchor, as the reader finds them), ink on the page, a lifted card and a desk note.
pub(crate) fn notes_on(bytes: &[u8], page: usize) -> (Vec<Note>, impl Fn(&Note) -> Option<Vec<(usize, [f32; 4])>>) {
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

pub(crate) fn three_pages() -> Vec<u8> {
    let line = "BT /F1 12 Tf 72 700 Td (We now apply the recipe to a model that returns one real number. The \
                network therefore predicts the mean of a normal distribution over the target, not the target \
                itself.) Tj 0 -16 Td (Writing out the likelihood of the training set and taking the negative \
                logarithm, every term that does not depend on the parameters drops away.) Tj ET";
    crate::pdf::tests::pdf_pages(&[line, line, line])
}

#[test]
fn notes_saved_into_a_copy_of_a_pdf_read_back_as_they_were() {
    let bytes = three_pages();
    let (written, _) = round_trip(&bytes, 2);
    let again = read_annotations(&written).unwrap();
    assert_eq!(again.len(), 10);
    if let Ok(out) = std::env::var("EXPORT_FIXTURE_OUT") {
        std::fs::write(out, &written).unwrap();
    }
}

// Odd and plain PDFs, built object by object.

/// A PDF made object by object, with the cross-reference section the test chooses.
struct Doc {
    out: Vec<u8>,
    offsets: Vec<(u32, usize)>,
}

impl Doc {
    fn new() -> Self {
        Doc {
            out: b"%PDF-1.5\n".to_vec(),
            offsets: Vec::new(),
        }
    }

    fn object(&mut self, number: u32, body: &str) -> &mut Self {
        self.offsets.push((number, self.out.len()));
        self.out
            .extend_from_slice(format!("{number} 0 obj\n{body}\nendobj\n").as_bytes());
        self
    }

    fn stream(&mut self, number: u32, dict: &str, data: &[u8]) -> &mut Self {
        self.offsets.push((number, self.out.len()));
        self.out
            .extend_from_slice(format!("{number} 0 obj\n<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes());
        self.out.extend_from_slice(data);
        self.out.extend_from_slice(b"\nendstream\nendobj\n");
        self
    }

    fn at(&self, number: u32) -> usize {
        self.offsets.iter().find(|(n, _)| *n == number).expect("an object").1
    }

    /// The catalog, the page tree, one page (with `page` added to its dictionary) and its content.
    fn base(&mut self, page: &str, content: &str) -> &mut Self {
        self.object(1, "<< /Type /Catalog /Pages 2 0 R >>")
            .object(2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .object(
                3,
                &format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
                     /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> {page} >>"
                ),
            )
            .stream(4, "", content.as_bytes())
    }

    /// A table over every object so far, one subsection each, then a trailer with `trailer` in it.
    fn table(&mut self, size: u32, trailer: &str) -> &mut Self {
        let at = self.out.len();
        let mut table = String::from("xref\n0 1\n0000000000 65535 f \n");
        let mut sorted = self.offsets.clone();
        sorted.sort_unstable();
        for (number, offset) in sorted {
            table.push_str(&format!("{number} 1\n{offset:010} 00000 n \n"));
        }
        table.push_str(&format!(
            "trailer\n<< /Size {size} {trailer} >>\nstartxref\n{at}\n%%EOF\n"
        ));
        self.out.extend_from_slice(table.as_bytes());
        self
    }
}

const HELLO: &str = "BT /F1 12 Tf 72 700 Td (Hello there) Tj ET";

/// A card and its ink on page `page`: two annotations, the ink a reply to the card.
pub(crate) fn a_card(page: usize, words: &str) -> Vec<Annotation> {
    let notes = vec![note(
        "card",
        Kind::Spot {
            at: PagePoint::new(page, 380., 80.),
        },
        Hue::Apricot,
        Some(card(words, vec![vec![[12., 80.], [40., 96.], [70., 84.]]])),
    )];
    to_annotations(&notes, |_| None)
}

pub(crate) fn qpdf_accepts(name: &str, bytes: &[u8]) {
    let Ok(version) = std::process::Command::new("qpdf").arg("--version").output() else {
        println!("qpdf is not installed: {name} not checked");
        return;
    };
    assert!(version.status.success());
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("checked.pdf");
    std::fs::write(&path, bytes).unwrap();
    let checked = std::process::Command::new("qpdf")
        .arg("--check")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "qpdf --check refused {name}: {}{}",
        String::from_utf8_lossy(&checked.stdout),
        String::from_utf8_lossy(&checked.stderr)
    );
}

#[test]
fn qpdf_checks_the_copy_the_writer_makes() {
    let bytes = three_pages();
    let (written, _) = round_trip(&bytes, 2);
    qpdf_accepts("a copy of a table PDF", &written);
}

#[test]
fn a_page_whose_annotations_are_an_object_of_its_own_keeps_them_and_gets_the_new_ones_there() {
    let mut doc = Doc::new();
    doc.base("/Annots 6 0 R", HELLO)
        .object(
            5,
            "<< /Type /Annot /Subtype /Highlight /Rect [72 690 120 712] /C [1 1 0] /P 3 0 R \
             /QuadPoints [72 712 120 712 72 690 120 690] >>",
        )
        .object(6, "[5 0 R]")
        .table(7, "/Root 1 0 R");
    let original = doc.out.clone();
    let written = write_copy(&original, &a_card(1, "Check this.")).expect("written");
    let update = String::from_utf8_lossy(&written[original.len()..]);
    assert!(
        update.contains("6 0 obj\n[5 0 R 7 0 R"),
        "the array object is written again: {update}"
    );
    assert!(!update.contains("3 0 obj"), "the page itself is untouched");
    let back = read_annotations(&written).unwrap();
    // The other app's highlight stays, and the card and its ink join it.
    assert_eq!(back.len(), 3);
    assert!(back.iter().any(|annotation| annotation.subtype == Subtype::Highlight));
    qpdf_accepts("indirect annotations", &written);
}

#[test]
fn a_cross_reference_stream_original_gets_one_in_the_update() {
    let mut doc = Doc::new();
    doc.base("", HELLO);
    let at = doc.out.len();
    let entry = |kind: u8, offset: usize| {
        let mut bytes = vec![kind];
        bytes.extend_from_slice(&(offset as u32).to_be_bytes());
        bytes.extend_from_slice(&[0, 0]);
        bytes
    };
    let mut data = vec![0, 0, 0, 0, 0, 0xFF, 0xFF];
    for number in 1..=4 {
        data.extend(entry(1, doc.at(number)));
    }
    data.extend(entry(1, at));
    doc.stream(5, "/Type /XRef /Size 6 /W [1 4 2] /Root 1 0 R", &data);
    doc.out
        .extend_from_slice(format!("startxref\n{at}\n%%EOF\n").as_bytes());
    let original = doc.out.clone();
    let layout = read_layout(&original).expect("a layout");
    assert!(layout.stream);
    assert_eq!(layout.size, 6);
    let written = write_copy(&original, &a_card(1, "Check this.")).expect("written");
    let update = String::from_utf8_lossy(&written[original.len()..]);
    assert!(
        update.contains("/Type /XRef"),
        "a stream section follows a stream section"
    );
    assert!(update.contains(&format!("/Prev {at}")));
    assert_eq!(read_annotations(&written).unwrap().len(), 2);
    qpdf_accepts("a cross-reference stream", &written);
}

#[test]
fn a_hybrid_file_is_followed_through_its_table_and_its_stream() {
    // Object 3, the page, is free in the table and lives in the cross-reference stream only newer readers use.
    let mut doc = Doc::new();
    doc.base("", HELLO);
    let at = doc.out.len();
    let mut data = vec![1];
    data.extend_from_slice(&(doc.at(3) as u32).to_be_bytes());
    data.extend_from_slice(&[0, 0]);
    doc.stream(5, "/Type /XRef /Size 6 /W [1 4 2] /Index [3 1]", &data);
    let table_at = doc.out.len();
    let table = format!(
        "xref\n0 3\n0000000000 65535 f \n{:010} 00000 n \n{:010} 00000 n \n3 1\n0000000000 00000 f \n4 2\n{:010} 00000 n \n{:010} 00000 n \n\
         trailer\n<< /Size 6 /Root 1 0 R /XRefStm {at} >>\nstartxref\n{table_at}\n%%EOF\n",
        doc.at(1),
        doc.at(2),
        doc.at(4),
        at
    );
    doc.out.extend_from_slice(table.as_bytes());
    let original = doc.out.clone();
    let layout = read_layout(&original).expect("a layout");
    assert!(!layout.stream, "the last section is the table");
    assert_eq!(layout.size, 6);
    let written = write_copy(&original, &a_card(1, "Check this.")).expect("written");
    assert_eq!(read_annotations(&written).unwrap().len(), 2);
    qpdf_accepts("a hybrid file", &written);
}

#[test]
fn text_that_only_looks_like_a_trailer_inside_the_file_is_not_read_as_one() {
    let mut doc = Doc::new();
    doc.base(
        "",
        "BT /F1 12 Tf 72 700 Td (Hello) Tj ET\n% startxref 12 %%EOF /Root 99 0 R /Size 5000 /Prev 7\n",
    )
    .table(5, "/Root 1 0 R");
    let layout: Layout = read_layout(&doc.out).expect("a layout");
    assert_eq!(layout.size, 5);
    assert_eq!(layout.root, Value::Ref(1, 0));
    let written = write_copy(&doc.out, &a_card(1, "Check this.")).expect("written");
    let update = String::from_utf8_lossy(&written[doc.out.len()..]);
    assert!(
        update.contains("/Size 9"),
        "new objects number from the real size: {update}"
    );
    assert!(update.contains("/Root 1 0 R"));
}

#[test]
fn several_eof_markers_and_trailing_bytes_are_read_from_the_last_section() {
    let bytes = three_pages();
    let (once, _) = round_trip(&bytes, 1);
    assert!(once.windows(5).filter(|w| *w == b"%%EOF").count() >= 2);
    let mut padded = once.clone();
    padded.extend_from_slice(&[0; 300]);
    let layout = read_layout(&padded).expect("a layout past the padding");
    let text = String::from_utf8_lossy(&once);
    let last: usize = text
        .rsplit("startxref\n")
        .next()
        .and_then(|tail| tail.split_whitespace().next())
        .and_then(|at| at.parse().ok())
        .expect("the last startxref");
    assert_eq!(layout.last, last);
    assert!(last > bytes.len(), "it is the update's section, not the original's");
}

#[test]
fn writing_again_replaces_each_note_by_its_name_and_adds_none_twice() {
    let bytes = three_pages();
    let (first, _) = round_trip(&bytes, 2);
    let mut edited = read_annotations(&first).unwrap();
    let card = edited
        .iter_mut()
        .find(|annotation| annotation.name == "card")
        .expect("the card");
    card.contents = Some("Edited words.".into());
    let second = write_copy(&first, &edited).expect("written again");
    assert!(second.starts_with(&first));
    let back = read_annotations(&second).unwrap();
    assert_eq!(back.len(), 10, "no note twice");
    assert_eq!(
        back.iter()
            .find(|annotation| annotation.name == "card")
            .unwrap()
            .contents
            .as_deref(),
        Some("Edited words.")
    );
    qpdf_accepts("a copy written again", &second);
}

#[test]
fn an_encrypted_pdf_is_refused_and_nothing_is_written() {
    let mut doc = Doc::new();
    doc.base("", HELLO)
        .object(
            5,
            "<< /Filter /Standard /V 1 /R 2 /P -4 /O <00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF> \
             /U <00112233445566778899AABBCCDDEEFF00112233445566778899AABBCCDDEEFF> >>",
        )
        .table(6, "/Root 1 0 R /Encrypt 5 0 R /ID [<0123456789ABCDEF0123456789ABCDEF> <0123456789ABCDEF0123456789ABCDEF>]");
    assert_eq!(read_layout(&doc.out).unwrap_err(), LayoutError::Encrypted);
    assert_eq!(write_copy(&doc.out, &a_card(1, "Words.")), Err(CopyError::Encrypted));
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("locked.pdf");
    std::fs::write(&source, &doc.out).unwrap();
    let copy = folder.path().join("locked (with notes).pdf");
    assert_eq!(
        save_copy(&doc.out, &source, &copy, &a_card(1, "Words.")),
        Err(CopyError::Encrypted)
    );
    assert!(!copy.exists());
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1, "no stray file");
}

#[test]
fn a_pdf_that_is_odd_fails_softly() {
    let words = a_card(1, "Words.");
    assert!(write_copy(b"not a pdf at all", &words).is_err());
    assert!(write_copy(b"%PDF-1.4\n1 0 obj\n<< >>\nendobj\nstartxref\n0\n%%EOF\n", &words).is_err());
    // A page that is not in the file.
    let mut doc = Doc::new();
    doc.base("", HELLO).table(5, "/Root 1 0 R");
    assert!(matches!(
        write_copy(&doc.out, &a_card(2, "Words.")),
        Err(CopyError::Unsupported(_))
    ));
    // Nothing to write.
    assert_eq!(write_copy(&doc.out, &[]), Err(CopyError::Nothing));
    // A startxref that points at nothing.
    let cut = doc.out.windows(9).rposition(|word| word == b"startxref").unwrap();
    let mut broken = doc.out[..cut].to_vec();
    broken.extend_from_slice(b"startxref\n77\n%%EOF\n");
    assert!(write_copy(&broken, &words).is_err());
}

#[test]
fn a_copy_is_written_beside_the_original_which_is_never_touched() {
    let bytes = three_pages();
    let (notes, lines) = notes_on(&bytes, 2);
    let annotations = to_annotations(&notes, &lines);
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("paper.pdf");
    std::fs::write(&source, &bytes).unwrap();
    let copy = folder.path().join("paper (with notes).pdf");
    let saved = save_copy(&bytes, &source, &copy, &annotations).expect("saved");
    assert_eq!(saved.path, copy);
    assert_eq!(saved.annotations, annotations.len());
    let written = std::fs::read(&copy).unwrap();
    assert_eq!(saved.added, written.len() - bytes.len());
    assert!(written.starts_with(&bytes), "the old bytes are an exact prefix");
    assert_eq!(std::fs::read(&source).unwrap(), bytes, "the original is as it was");
    assert_eq!(
        std::fs::read_dir(folder.path()).unwrap().count(),
        2,
        "no staging file is left"
    );
    let (read_notes, skipped) = from_annotations(&read_annotations(&written).unwrap());
    assert_eq!(skipped, 0);
    assert_eq!(read_notes.len(), notes.len());
    // Saving again over the copy leaves one whole copy.
    save_copy(&bytes, &source, &copy, &annotations).expect("saved again");
    assert_eq!(std::fs::read(&copy).unwrap(), written);
}

#[test]
fn a_copy_is_never_written_over_the_original() {
    let bytes = three_pages();
    let annotations = a_card(1, "Words.");
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("paper.pdf");
    std::fs::write(&source, &bytes).unwrap();
    assert!(save_copy(&bytes, &source, &source, &annotations).is_err());
    let around = folder.path().join(".").join("paper.pdf");
    assert!(save_copy(&bytes, &source, &around, &annotations).is_err());
    assert_eq!(std::fs::read(&source).unwrap(), bytes);
}

#[test]
fn an_original_that_changed_since_it_was_opened_refuses_a_copy() {
    let bytes = three_pages();
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("paper.pdf");
    // Same size, one byte different: the size alone would not tell.
    let mut changed = bytes.clone();
    let at = changed.len() / 2;
    changed[at] ^= 1;
    std::fs::write(&source, &changed).unwrap();
    let copy = folder.path().join("paper (with notes).pdf");
    assert_eq!(
        save_copy(&bytes, &source, &copy, &a_card(1, "Words.")),
        Err(CopyError::Changed)
    );
    assert!(!copy.exists());
    // Longer: the size tells.
    changed.push(b'\n');
    std::fs::write(&source, &changed).unwrap();
    assert_eq!(
        save_copy(&bytes, &source, &copy, &a_card(1, "Words.")),
        Err(CopyError::Changed)
    );
    assert!(!copy.exists());
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1);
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
