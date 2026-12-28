use super::*;
use crate::pdf::tests::{pdf_pages, read_pages};
use crate::pdf_blocks::tests::at;

const PARA: [&str; 4] = [
    "Alpha one begins the paragraph and is sim-",
    "ilar to the next line of the column",
    "alpha three goes on with more of the words",
    "alpha four ends the paragraph.",
];
const NOTE: [&str; 2] = ["Notebook 5.1", "model"];
const NEXT: [&str; 2] = ["Beta one starts a second paragraph", "beta two ends it."];
const LEFT: [&str; 5] = [
    "Left one opens the first column here.",
    "Left two goes on in the first column.",
    "Left three is the middle of column one.",
    "Left four goes on in column one.",
    "Left five ends column gener-",
];
const RIGHT: [&str; 5] = [
    "alize right one opens the second column.",
    "Right two goes on in column two.",
    "Right three is the middle of it.",
    "Right four goes on in column two.",
    "Right five ends column two.",
];
const C1: [&str; 5] = [
    "Left one opens the first column here.",
    "Left two goes on in the first column.",
    "Left three is the middle of column one.",
    "Left four goes on in column one.",
    "Left five ends column one.",
];
const C2: [&str; 5] = [
    "Right one opens the second column.",
    "Right two goes on in column two.",
    "Right three is the middle of it.",
    "Right four goes on in column two.",
    "Right five ends column two.",
];
const C3: [&str; 5] = [
    "Box one is a sidebar note",
    "box two sits at the right",
    "box three of the sidebar",
    "box four of the sidebar",
    "box five ends the box.",
];

fn page(stream: &str) -> Vec<PageGlyph> {
    read_pages(pdf_pages(&[stream])).remove(0).0
}

fn lines(x: usize, y: usize, size: usize, words: &[&str]) -> String {
    let text = words.join(&format!(") Tj 0 -{} Td (", size + 2));
    format!("BT /F1 {size} Tf {x} {y} Td ({text}) Tj ET ")
}

fn folded_of(lines: &[&str]) -> String {
    fold(&lines.join(" "))
}

fn margin(end: &str, note: &[&str]) -> Vec<PageGlyph> {
    page(
        &[
            lines(150, 700, 10, &PARA[..1]),
            lines(40, 698, 8, note),
            lines(150, 688, 10, &[PARA[1], PARA[2], end]),
            lines(150, 640, 10, &NEXT),
        ]
        .concat(),
    )
}

pub(crate) fn paragraph() -> Vec<PageGlyph> {
    margin(PARA[3], &NOTE)
}

pub(crate) fn columns() -> Vec<PageGlyph> {
    page(&(lines(322, 700, 10, &RIGHT) + &lines(72, 700, 10, &LEFT)))
}

#[test]
fn a_margin_note_drawn_inside_a_hyphenated_paragraph_reads_after_it() {
    let g = paragraph();
    let (first, note, second) = (at(&g, "sim-"), at(&g, "Notebook"), at(&g, "ilar"));
    assert!(first < note && note < second);
    let index = PageIndex::of(&g);
    assert_eq!(
        index.folded(),
        folded_of(&[
            "Alpha one begins the paragraph and is similar to the next line of the column",
            PARA[2],
            PARA[3],
            NOTE[0],
            NOTE[1],
            NEXT[0],
            NEXT[1]
        ])
    );
    let hits = index.find(0, "similar", MOST);
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    assert_eq!((hit.first, hit.last), (first, second + 3));
    let start = index.folded().find("similar").unwrap();
    assert_eq!(
        index.glyphs_in(start..start + "similar".len()),
        Some((hit.first, hit.last))
    );
    assert!(index.folded_start(note) > index.folded_start(at(&g, "alpha four")));
    let boxes = span_boxes(&g, Some(&Blocks::of(&g)), hit.first, hit.last);
    assert_eq!(boxes.len(), 2);
    assert!(boxes.iter().all(|b| b[0] >= 149.));
    assert!(reader::line_boxes(&g, hit.first, hit.last).iter().any(|b| b[0] < 100.));
}

#[test]
fn two_columns_drawn_right_first_read_left_then_right_and_join_a_word_broken_between_them() {
    let g = columns();
    let index = PageIndex::of(&g);
    let joined = "Left five ends column generalize right one opens the second column.";
    assert_eq!(
        index.folded(),
        folded_of(&[
            LEFT[0], LEFT[1], LEFT[2], LEFT[3], joined, RIGHT[1], RIGHT[2], RIGHT[3], RIGHT[4]
        ])
    );
    assert_eq!(index.find(0, "column one. left four", MOST).len(), 1);
    let hits = index.find(0, "generalize", MOST);
    assert_eq!(hits.len(), 1);
    let hit = &hits[0];
    assert_eq!((hit.first, hit.last), (at(&g, "gener-"), at(&g, "alize") + 4));
    assert!(hit.first > hit.last);
    let (a, b) = (at(&g, "Left three"), at(&g, "Right two") + 2);
    let range = index.folded_range(a, b);
    assert_eq!(range, index.folded_range(b, a));
    assert_eq!(&index.folded()[range], folded_of(&[LEFT[2], LEFT[3], joined, "Rig"]));
}

#[test]
fn a_third_column_drawn_line_by_line_with_two_others_reads_after_them() {
    let mut stream = String::new();
    for i in 0..5 {
        let y = 700 - 12 * i;
        stream += &lines(40, y, 10, &[C1[i]]);
        stream += &lines(450, y, 8, &[C3[i]]);
        stream += &lines(260, y, 10, &[C2[i]]);
    }
    assert_eq!(
        PageIndex::of(&page(&stream)).folded(),
        folded_of(&[C1, C2, C3].concat())
    );
}

#[test]
fn a_hyphen_at_a_paragraphs_end_does_not_join_the_margin_note_after_it() {
    let g = margin("alpha four ends with well-", &["known facts", "go here"]);
    let index = PageIndex::of(&g);
    assert!(index.folded().contains("with well- known facts"), "{}", index.folded());
    assert!(!index.folded().contains("wellknown"));
}

#[test]
fn the_order_does_not_depend_on_the_drawing_unit() {
    let mut g = paragraph();
    let original = PageIndex::of(&g);
    for glyph in &mut g {
        glyph.rect = glyph.rect.map(|v| v * 1.5);
        glyph.em *= 1.5;
    }
    let scaled = PageIndex::of(&g);
    assert_eq!(original.folded(), scaled.folded());
    assert_eq!(original.find(0, "similar", MOST), scaled.find(0, "similar", MOST));
}

#[test]
fn a_page_that_reads_in_draw_order_keeps_no_order() {
    let stream: String = [700, 640, 580].into_iter().map(|y| lines(150, y, 10, &PARA)).collect();
    let index = PageIndex::of(&page(&stream));
    assert_eq!(index.order.bytes(), 0);
    assert_eq!(
        index.bytes(),
        index.text.capacity() + index.folded.capacity() + index.starts.capacity() * size_of::<(u32, u32)>()
    );
}
