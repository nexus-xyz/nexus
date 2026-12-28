use core::prelude::v1::test;
use std::fmt::Write as _;

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, MaybeRef};

use super::*;
use crate::pdf_export::tests::{notes_on, three_pages};
use crate::pdf_export::{dict_text_without, read_annotations, save_copy, value};
use crate::pdf_export_syntax::read_layout;
use crate::pdf_notes::{from_annotations, key_of, to_annotations};

/// The height of the fixture's pages, in points.
const HEIGHT: f32 = 792.;

/// A page's glyphs, read by the reader's engine.
fn glyphs_of(bytes: &[u8], page: usize) -> Vec<PageGlyph> {
    let (mut engine, _, mut answered) = Engine::open(Arc::new(bytes.to_vec())).expect("opens");
    engine.text(page - 1);
    loop {
        match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
            Done::Text(_, text) => return text.glyphs.clone(),
            _ => {}
        }
    }
}

/// The box around the glyphs that spell `words` on page `page`, in points from the top left, as a highlight's line.
pub(crate) fn box_of(bytes: &[u8], page: usize, words: &str) -> [f32; 4] {
    let glyphs = glyphs_of(bytes, page);
    let squeeze = |text: &str| text.split_whitespace().collect::<String>();
    let want = squeeze(words);
    for first in 0..glyphs.len() {
        if squeeze(&glyphs[first].text).is_empty() {
            continue;
        }
        let mut spelled = String::new();
        for (last, glyph) in glyphs.iter().enumerate().skip(first) {
            spelled.push_str(&squeeze(&glyph.text));
            if spelled == want {
                return reader::line_boxes(&glyphs, first, last)[0];
            }
            if !want.starts_with(&spelled) {
                break;
            }
        }
    }
    panic!("{words:?} is not on the page");
}

/// `[left, bottom, right, top]` of a box in the page's user space.
fn rect_of([l, t, r, b]: [f32; 4]) -> String {
    format!("[{l} {} {r} {}]", HEIGHT - b, HEIGHT - t)
}

fn quad_of([l, t, r, b]: [f32; 4]) -> String {
    let (t, b) = (HEIGHT - t, HEIGHT - b);
    format!("[{l} {t} {r} {t} {l} {b} {r} {b}]")
}

/// A highlight as Preview writes it: no name, no private entry.
pub(crate) fn highlight(line: [f32; 4], colour: &str) -> String {
    format!(
        "<< /Type /Annot /Subtype /Highlight /Rect {} /QuadPoints {} /C {colour} /F 4 >>",
        rect_of(line),
        quad_of(line)
    )
}

/// `bytes` with `annotations` (dictionaries) added to page `page` by an incremental update, written by hand as another
/// app would: new objects, the page again with the old and new references, a cross-reference table with `/Prev`.
pub(crate) fn foreign_update(bytes: &[u8], page: usize, annotations: &[String]) -> Vec<u8> {
    let layout = read_layout(bytes).expect("a layout");
    assert!(!layout.stream, "the fixture has a cross-reference table");
    let pdf = Pdf::new(Arc::new(bytes.to_vec())).expect("opens");
    let raw = pdf.pages()[page - 1].raw();
    let id = raw.obj_id().expect("an indirect page");
    let mut items: Vec<String> = match raw.get_raw::<Array<'_>>(b"Annots") {
        Some(MaybeRef::NotRef(list)) => list.raw_iter().filter_map(|item| value(&item)).collect(),
        Some(MaybeRef::Ref(_)) => panic!("the fixture's annotations are direct"),
        None => Vec::new(),
    };
    let first = layout.size;
    items.extend((0..annotations.len() as u32).map(|n| format!("{} 0 R", first + n)));
    let body = dict_text_without(raw, &["Annots"]).expect("a page dictionary");
    let body = body.trim_end_matches(">>").trim_end();
    let mut out = bytes.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    let at = |out: &mut Vec<u8>, number: u32, dict: String| {
        let offset = out.len();
        out.extend_from_slice(format!("{number} 0 obj\n{dict}\nendobj\n").as_bytes());
        offset
    };
    let page_at = at(
        &mut out,
        id.obj_number,
        format!("{body} /Annots [{}] >>", items.join(" ")),
    );
    let new_at: Vec<usize> = annotations
        .iter()
        .enumerate()
        .map(|(n, dict)| at(&mut out, first + n as u32, dict.clone()))
        .collect();
    let table_at = out.len();
    let mut table = format!(
        "xref\n{} 1\n{page_at:010} 00000 n \n{first} {}\n",
        id.obj_number,
        new_at.len()
    );
    for offset in new_at {
        let _ = writeln!(table, "{offset:010} 00000 n ");
    }
    let mut root = String::new();
    layout.root.write(&mut root);
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Prev {} /Root {root} >>\nstartxref\n{table_at}\n%%EOF\n",
        first + annotations.len() as u32,
        layout.last
    );
    out.extend_from_slice(table.as_bytes());
    out
}

fn brought(bytes: &[u8], marks: &[Annotation]) -> Brought {
    bring_in(&Arc::new(bytes.to_vec()), marks).expect("brought in")
}

#[test]
fn a_highlight_made_in_another_app_becomes_a_passage_note_with_the_words_under_it() {
    let bytes = three_pages();
    let line = box_of(&bytes, 2, "recipe to a model");
    let marked = foreign_update(&bytes, 2, &[highlight(line, "[1 1 0]")]);
    let found = scan(&marked).expect("scanned");
    assert_eq!((found.marks.len(), found.other), (1, 0));
    let made = brought(&marked, &found.marks);
    assert_eq!(made.left_out, 0);
    let [note] = made.notes.as_slice() else {
        panic!("one note")
    };
    let Kind::Passage(passage) = &note.kind else {
        panic!("a passage note")
    };
    assert_eq!(passage.text, "recipe to a model");
    assert_eq!(passage.anchor.quote.exact, "recipe to a model");
    assert_eq!(passage.at.page, 2);
    assert!(note.is_highlight(), "no words of its own, so no card");
    assert_eq!(note.id.0, found.marks[0].name);
    assert!(
        key_of(&marked) != key_of(&bytes) && marked.starts_with(&bytes),
        "the fixture is an update of the original"
    );
}

#[test]
fn an_underline_with_words_of_its_own_becomes_a_passage_note_with_a_card() {
    let bytes = three_pages();
    let line = box_of(&bytes, 1, "returns one real number");
    let underline = format!(
        "<< /Type /Annot /Subtype /Underline /Rect {} /QuadPoints {} /C [0 0.5 1] /Contents (Check this against the paper) >>",
        rect_of(line),
        quad_of(line)
    );
    let marked = foreign_update(&bytes, 1, &[underline]);
    let found = scan(&marked).unwrap();
    let made = brought(&marked, &found.marks);
    let [note] = made.notes.as_slice() else {
        panic!("one note")
    };
    assert_eq!(note.hue, Hue::Ice);
    let card = note.card.as_ref().expect("a card");
    assert_eq!(card.text, "Check this against the paper");
    assert!(card.offset[1] > 0., "the card sits under the passage");
    assert!(matches!(&note.kind, Kind::Passage(passage) if passage.text == "returns one real number"));
}

#[test]
fn a_highlight_over_no_text_is_left_out_and_counted() {
    let bytes = three_pages();
    let blank = [300., 500., 400., 512.];
    let marked = foreign_update(&bytes, 1, &[highlight(blank, "[1 1 0]")]);
    let found = scan(&marked).unwrap();
    assert_eq!(found.marks.len(), 1, "it is offered: only the words tell it has none");
    let made = brought(&marked, &found.marks);
    assert!(made.notes.is_empty());
    assert_eq!(made.left_out, 1);
}

#[test]
fn a_free_text_box_becomes_a_card_where_it_was_drawn() {
    let bytes = three_pages();
    let free = "<< /Type /Annot /Subtype /FreeText /Rect [100 600 250 660] /C [0.5 1 0.5] /Contents (Why not use Laplace?) \
                /DA (/Helv 10 Tf 0 g) >>";
    let marked = foreign_update(&bytes, 2, &[free.into()]);
    let found = scan(&marked).unwrap();
    let made = brought(&marked, &found.marks);
    let [note] = made.notes.as_slice() else {
        panic!("one note")
    };
    assert_eq!(note.hue, Hue::Mint);
    assert_eq!(
        note.kind,
        Kind::Spot {
            at: PagePoint::new(2, 100., HEIGHT - 660.)
        }
    );
    let card = note.card.as_ref().unwrap();
    assert_eq!((card.text.as_str(), card.size), ("Why not use Laplace?", [150., 60.]));
}

#[test]
fn a_text_icon_becomes_a_card_at_the_icon_and_a_desk_note_when_it_lies_off_the_page() {
    let bytes = three_pages();
    let on =
        "<< /Type /Annot /Subtype /Text /Rect [50 700 68 718] /Contents (Look here) /Name /Comment /C [1 0.8 0] >>";
    let off = "<< /Type /Annot /Subtype /Text /Rect [900 700 918 718] /Contents (Loose thought) /Name /Note >>";
    let marked = foreign_update(&bytes, 1, &[on.into(), off.into()]);
    let found = scan(&marked).unwrap();
    assert_eq!(found.marks.len(), 2);
    let made = brought(&marked, &found.marks);
    let kinds: Vec<_> = made.notes.iter().map(|note| note.kind.clone()).collect();
    assert_eq!(
        kinds[0],
        Kind::Spot {
            at: PagePoint::new(1, 50., HEIGHT - 718.)
        }
    );
    assert!(matches!(kinds[1], Kind::Desk { .. }));
    assert_eq!(made.notes[0].card.as_ref().unwrap().text, "Look here");
    assert_eq!(made.notes[1].card.as_ref().unwrap().text, "Loose thought");
}

#[test]
fn ink_from_another_app_becomes_ink_on_the_page() {
    let bytes = three_pages();
    let ink = "<< /Type /Annot /Subtype /Ink /Rect [90 90 210 130] /C [1 0 0.8] /BS << /W 3 >> \
               /InkList [[100 100 150 130 200 100] [100 90 200 90]] >>";
    let marked = foreign_update(&bytes, 3, &[ink.into()]);
    let found = scan(&marked).unwrap();
    let made = brought(&marked, &found.marks);
    let [note] = made.notes.as_slice() else {
        panic!("one note")
    };
    assert_eq!(note.hue, Hue::Orchid);
    assert!(note.card.is_none());
    let Kind::Ink { page, ink } = &note.kind else {
        panic!("page ink")
    };
    assert_eq!((*page, ink.width, ink.strokes.len()), (3, 3., 2));
    assert_eq!(ink.strokes[0][1], [150., HEIGHT - 130.]);
}

#[test]
fn marks_of_other_kinds_are_counted_and_not_imported() {
    let bytes = three_pages();
    let others = [
        "<< /Type /Annot /Subtype /Square /Rect [10 10 50 50] >>",
        "<< /Type /Annot /Subtype /Circle /Rect [10 10 50 50] >>",
        "<< /Type /Annot /Subtype /Line /Rect [10 10 50 50] /L [10 10 50 50] >>",
        "<< /Type /Annot /Subtype /Stamp /Rect [10 10 50 50] /Name /Approved >>",
        // Not marks at all: a link and a pop-up.
        "<< /Type /Annot /Subtype /Link /Rect [10 10 50 50] >>",
        "<< /Type /Annot /Subtype /Popup /Rect [10 10 50 50] >>",
        // Nothing to bring: an empty note.
        "<< /Type /Annot /Subtype /Text /Rect [10 10 28 28] >>",
    ]
    .map(String::from);
    let marked = foreign_update(&bytes, 1, &others);
    let found = scan(&marked).unwrap();
    assert!(found.marks.is_empty());
    assert_eq!(found.other, 5);
}

#[test]
fn colours_go_to_the_nearest_of_the_five_hues() {
    assert_eq!(Hue::nearest([1., 1., 0.]), Hue::Apricot, "yellow");
    assert_eq!(Hue::nearest([0.2, 1., 0.2]), Hue::Mint, "green");
    assert_eq!(Hue::nearest([0., 0.5, 1.]), Hue::Ice, "blue");
    assert_eq!(Hue::nearest([0.65, 0.7, 1.]), Hue::Iris, "violet");
    assert_eq!(Hue::nearest([1., 0.4, 0.8]), Hue::Orchid, "pink");
    for hue in Hue::ALL {
        assert_eq!(Hue::nearest(hue.pdf_colour()), hue, "a hue's own colour keeps it");
    }
}

#[test]
fn a_mark_without_a_name_gets_the_same_id_every_time_and_a_named_one_keeps_its_own() {
    let bytes = three_pages();
    let line = box_of(&bytes, 1, "the recipe");
    let other = box_of(&bytes, 1, "real number");
    let named = format!(
        "<< /Type /Annot /Subtype /Highlight /Rect {} /QuadPoints {} /NM (preview-7) /C [1 1 0] >>",
        rect_of(other),
        quad_of(other)
    );
    let marked = foreign_update(&bytes, 1, &[highlight(line, "[1 1 0]"), named]);
    let first = scan(&marked).unwrap();
    let again = scan(&marked).unwrap();
    assert_eq!(first, again, "reading the same PDF twice gives the same marks and ids");
    assert!(first.marks[0].name.starts_with("other-app-"));
    assert_eq!(first.marks[1].name, "preview-7");
    let mut moved = first.marks[0].clone();
    moved.name.clear();
    moved.rect[0] += 1.;
    assert_ne!(stable_id(&moved), first.marks[0].name, "another box is another mark");
    moved.rect = first.marks[0].rect;
    assert_eq!(stable_id(&moved), first.marks[0].name);
}

#[test]
fn a_copy_saved_here_and_highlighted_elsewhere_brings_in_only_the_highlight() {
    let bytes = three_pages();
    let (notes, lines) = notes_on(&bytes, 2);
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("paper.pdf");
    std::fs::write(&source, &bytes).unwrap();
    let copy = folder.path().join("paper (with notes).pdf");
    let annotations = to_annotations(&notes, &lines);
    save_copy(&bytes, &source, &copy, &annotations).expect("saved");
    let saved = std::fs::read(&copy).unwrap();

    // Only the reader's own marks: nothing to offer, and none of them is read as another app's.
    let own = scan(&saved).unwrap();
    assert_eq!(
        (own.marks.len(), own.other),
        (0, 0),
        "its own notes are not offered back"
    );

    // Preview highlights a sentence on page 1.
    let line = box_of(&saved, 1, "likelihood of the training set");
    let edited = foreign_update(&saved, 1, &[highlight(line, "[0.4 1 0.6]")]);
    let found = scan(&edited).unwrap();
    assert_eq!((found.marks.len(), found.other), (1, 0));
    let made = brought(&edited, &found.marks);
    let [note] = made.notes.as_slice() else {
        panic!("one note")
    };
    assert_eq!(note.hue, Hue::Mint);
    assert!(matches!(&note.kind, Kind::Passage(passage) if passage.text == "likelihood of the training set"));
    assert!(
        notes.iter().all(|own| own.id != note.id),
        "it does not take a note of this reader's id"
    );

    // The reader's notes read back unchanged, none of them twice: the foreign highlight is the only one left over.
    let all = read_annotations(&edited).unwrap();
    let (own, foreign): (Vec<_>, Vec<_>) = all
        .into_iter()
        .partition(|annotation| annotation.private.is_some() || annotation.in_reply_to.is_some());
    assert_eq!(foreign.len(), 1);
    let (mut back, skipped) = from_annotations(&own);
    assert_eq!(skipped, 0);
    back.sort_by_key(|note| notes.iter().position(|kept| kept.id == note.id));
    assert_eq!(back, notes);
    assert_eq!(std::fs::read(&source).unwrap(), bytes, "the original is as it was");
}

#[test]
fn the_glyphs_under_a_highlights_boxes_are_the_ones_whose_middle_lies_in_them() {
    let glyph = |text: &str, x: f32| PageGlyph {
        text: text.into(),
        rect: [x, 100., x + 10., 112.],
        em: 12.,
    };
    let glyphs = vec![
        glyph("a", 0.),
        glyph("b", 10.),
        glyph(" ", 20.),
        glyph("c", 30.),
        glyph("d", 40.),
    ];
    assert_eq!(glyphs_under(&glyphs, &[[9., 99., 36., 113.]]), Some((1, 3)));
    assert_eq!(
        glyphs_under(&glyphs, &[[0., 99., 6., 113.], [44., 99., 60., 113.]]),
        Some((0, 4))
    );
    assert_eq!(glyphs_under(&glyphs, &[[0., 200., 60., 212.]]), None);
}

#[test]
fn not_now_is_remembered_for_that_file_only() {
    let folder = tempfile::tempdir().unwrap();
    let (this, other) = (key_of(b"this pdf"), key_of(b"another pdf"));
    assert_eq!(recall_from(folder.path(), &this), Memory::default());
    let mut memory = Memory::default();
    memory.not_now = true;
    memory.imported.insert("other-app-1".into());
    remember_to(folder.path(), &this, &memory).unwrap();
    assert_eq!(recall_from(folder.path(), &this), memory);
    assert_eq!(recall_from(folder.path(), &other), Memory::default());
}

#[test]
fn the_offer_says_how_many() {
    assert_eq!(
        offer_words(1),
        "This PDF has 1 highlight or note from another app. Bring it in?"
    );
    assert_eq!(
        offer_words(14),
        "This PDF has 14 highlights and notes from other apps. Bring them in?"
    );
}
