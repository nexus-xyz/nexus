use super::*;
use crate::pdf::tests::{pdf_pages, read_pages};
use crate::pdf_find::{MOST, PageIndex, fold, query};

const WORD_BREAK: &str = "BT /F1 11 Tf 72 700 Td (than naked self) Tj ET \
    BT /F1 11 Tf 146.6 700 Td (-) Tj ET \
    BT /F1 11 Tf 72 687 Td (interest, than callous) Tj ET";
const MID_LINE: &str = "BT /F1 11 Tf 72 660 Td (the East) Tj ET \
    BT /F1 11 Tf 112.36 660 Td (-) Tj ET \
    BT /F1 11 Tf 116.02 660 Td (Indian markets) Tj ET";

fn glyphs(stream: &str) -> Vec<PageGlyph> {
    read_pages(pdf_pages(&[stream])).remove(0).0
}

fn check_break(g: &[PageGlyph], expected: &str, old_rule_split: bool) {
    let h = g.iter().position(|glyph| glyph.text == "-").unwrap();
    let (f, hyphen, i) = (&g[h - 1], &g[h], &g[h + 1]);
    assert!(short(hyphen));
    // The old rule split off a lone hyphen when the preceding run lacked a descender.
    let split = hyphen.rect[1] > f.rect[1] + height(f) * 0.5 || hyphen.rect[3] < f.rect[1];
    assert_eq!(split, old_rule_split);
    assert!(!new_line(f, hyphen));
    assert!(new_line(hyphen, i));
    let index = PageIndex::of(g);
    assert_eq!(index.folded(), fold(expected));
    assert_eq!(index.find(0, &query("selfinterest").unwrap(), MOST).len(), 1);
}

#[test]
fn a_hyphen_drawn_on_its_own_at_a_lines_end_joins_the_word_for_find() {
    check_break(&glyphs(WORD_BREAK), "than naked selfinterest, than callous", true);
}

#[test]
fn a_hyphen_after_a_run_with_a_descender_still_joins() {
    // Helvetica advances for "than the pig self" in thousandths of an em.
    let x = 72. + 7060. * 0.011;
    let stream = format!(
        "BT /F1 11 Tf 72 700 Td (than the pig self) Tj ET \
         BT /F1 11 Tf {x} 700 Td (-) Tj ET \
         BT /F1 11 Tf 72 687 Td (interest, than callous) Tj ET"
    );
    check_break(&glyphs(&stream), "than the pig selfinterest, than callous", false);
}

#[test]
fn a_compound_drawn_in_three_objects_mid_line_reads_whole() {
    let g = glyphs(MID_LINE);
    assert_eq!(text_between(&g, 0, g.len() - 1), "the East-Indian markets");
    let index = PageIndex::of(&g);
    assert_eq!(index.find(0, &query("east-indian").unwrap(), MOST).len(), 1);
    assert_eq!(lines(&g).len(), 1);
    assert_eq!(line_boxes(&g, 0, g.len() - 1).len(), 1);
}

fn glyph(text: &str, rect: [f32; 4], em: f32) -> PageGlyph {
    PageGlyph {
        text: text.into(),
        rect,
        em,
    }
}

#[test]
fn short_marks_on_one_line_stay_on_it_and_two_lines_stay_two() {
    let f = glyph("f", [100., 92.5, 103., 100.1], 11.);
    let hyphen = glyph("-", [103.2, 96.8, 106.8, 97.5], 11.);
    let period = glyph(".", [107., 98.9, 108.5, 100.1], 11.);
    let i = glyph("i", [72., 105., 75., 112.8], 11.);
    let next_hyphen = glyph("-", [90., 109.6, 93.6, 110.3], 11.);
    assert!(!new_line(&f, &hyphen));
    assert!(!new_line(&hyphen, &period));
    assert!(new_line(&hyphen, &i));
    assert!(new_line(&period, &i));
    assert!(new_line(&hyphen, &next_hyphen));
    assert!(new_line(&f, &i));
    assert!(!new_line(&f, &glyph("a", [104., 92.5, 110., 100.1], 11.)));
}

#[test]
fn a_superscript_number_is_not_a_short_mark() {
    let f = glyph("f", [100., 92.5, 103., 100.1], 11.);
    let one = glyph("1", [110., 90., 113.5, 94.9], 7.);
    assert!(!short(&one));
    let split = one.rect[1] > f.rect[1] + height(&f) * 0.5 || one.rect[3] < f.rect[1];
    assert_eq!(new_line(&f, &one), split);
}
