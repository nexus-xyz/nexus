use super::{PageGlyph, compose};
use crate::pdf::tests::{pdf_pages, read_pages};
use crate::pdf_find::PageIndex;
use crate::reader;

fn glyph(text: &str, left: f32, right: f32) -> PageGlyph {
    PageGlyph {
        text: text.into(),
        rect: [left, 700.0, right, 710.0],
        em: 10.0,
    }
}

fn texts(mut glyphs: Vec<PageGlyph>) -> Vec<String> {
    compose(&mut glyphs);
    glyphs.into_iter().map(|g| g.text).collect()
}

#[test]
fn an_accent_drawn_before_its_letter_joins_it() {
    let line = vec![
        glyph("B", 100.0, 106.7),
        glyph("j", 106.7, 108.9),
        glyph("¨", 108.9, 112.2),
        glyph("o", 108.9, 114.5),
        glyph("r", 114.5, 117.8),
    ];
    assert_eq!(texts(line), ["B", "j", "ö", "r"]);
}

#[test]
fn an_accent_drawn_after_its_letter_joins_it() {
    let line = vec![
        glyph("e", 100.0, 105.6),
        glyph("´", 101.1, 104.4),
        glyph("c", 105.6, 110.6),
    ];
    assert_eq!(texts(line), ["é", "c"]);
}

#[test]
fn a_dotless_i_under_an_acute_becomes_i_acute() {
    assert_eq!(texts(vec![glyph("ı", 100.0, 102.8), glyph("´", 100.0, 103.3)]), ["í"]);
}

#[test]
fn an_accent_beside_letters_or_on_another_line_stays() {
    let mut accent = glyph("¨", 100.0, 103.3);
    let line = vec![glyph("a", 90.0, 95.0), accent.clone(), glyph("b", 110.0, 115.0)];
    assert_eq!(texts(line), ["a", "¨", "b"]);
    accent.rect = [100.0, 720.0, 103.3, 730.0];
    assert_eq!(texts(vec![accent, glyph("o", 100.0, 105.6)]), ["¨", "o"]);
    let spaces = vec![
        glyph(" ", 98.0, 101.0),
        glyph("`", 100.0, 103.3),
        glyph(" ", 101.0, 104.0),
    ];
    assert_eq!(texts(spaces), [" ", "`", " "]);
}

#[test]
fn a_tex_accent_in_a_pdf_copies_and_finds_as_one_letter() {
    let pages = read_pages(pdf_pages(&[r"BT /F2 10 Tf 100 700 Td [(Bj\250) 333 (orck)] TJ ET
        BT /F2 10 Tf 100 680 Td [(Lemar) (e) 445 (\264) -112 (chal)] TJ ET"]));
    let glyphs = &pages[0].0;
    assert!(glyphs.iter().all(|g| !matches!(g.text.as_str(), "¨" | "´")));
    assert_eq!(reader::text_between(glyphs, 0, glyphs.len() - 1), "Björck Lemaréchal");
    assert_eq!(PageIndex::of(glyphs).folded(), "bjorck lemarechal");
}
