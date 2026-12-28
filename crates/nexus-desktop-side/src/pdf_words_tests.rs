use super::*;
use crate::pdf::tests::{pdf_pages, read_pages};
use crate::reader::text_between;

fn glyphs(stream: &str) -> Vec<PageGlyph> {
    read_pages(pdf_pages(&[stream])).remove(0).0
}

fn text(glyphs: &[PageGlyph]) -> String {
    text_between(glyphs, 0, glyphs.len() - 1)
}

#[test]
fn the_advance_box_of_a_glyph_ends_where_the_next_glyph_starts() {
    let g = glyphs("BT /F1 20 Tf 72 700 Td (AB) Tj ET");
    assert!((g[0].rect[0] - 72.).abs() < 0.01);
    assert!((g[0].rect[2] - g[1].rect[0]).abs() < 0.01);
}

#[test]
fn a_tight_tex_word_gap_after_an_overhanging_f_stays_a_space() {
    let g = glyphs("BT /F1 20 Tf 1 0 0.3 1 72 700 Tm [(of) -150 (the) -150 (fixed)] TJ ET");
    assert_eq!(text(&g), "of the fixed");
    assert!(g[1].rect[2] < g[2].rect[0]);
}

#[test]
fn a_hard_justified_gap_of_a_tenth_of_an_em_is_a_space() {
    let g = glyphs("BT /F1 20 Tf 72 700 Td [(the) -105 (Virgo) -110 (detector)] TJ ET");
    assert_eq!(text(&g), "the Virgo detector");
}

#[test]
fn kerns_and_loose_letters_inside_a_word_do_not_split_it() {
    let g = glyphs("BT /F1 20 Tf 72 700 Td [(con) 30 (str) -60 (uction) ] TJ 0 -30 Td (2016) Tj ET");
    assert_eq!(text(&g), "construction 2016");
}

#[test]
fn a_superscript_after_a_word_joins_it() {
    let g = glyphs("BT /F1 20 Tf 72 700 Td (word) Tj /F1 12 Tf 8 Ts (2) Tj ET");
    assert_eq!(text(&g), "word2");
}

#[test]
fn a_space_glyph_still_parts_words() {
    let g = glyphs("BT /F1 20 Tf 72 700 Td (of the) Tj ET");
    assert_eq!(text(&g), "of the");
}

#[test]
fn box_right_keeps_the_ink_of_a_drawn_sign_and_trims_a_small_overhang() {
    assert_eq!(box_right(105., Some(100.), 10.), 105.);
    assert_eq!(box_right(102., Some(100.), 10.), 100.);
    assert_eq!(box_right(95., Some(100.), 10.), 100.);
    assert_eq!(box_right(95., None, 10.), 95.);
}

#[test]
fn advance_end_needs_a_level_left_to_right_advance() {
    let level = Affine::new([0.02, 0., 0., -0.02, 10., 50.]);
    let slanted = Affine::new([0.02, 0., 0.006, -0.02, 10., 50.]);
    let rotated = Affine::new([0., 0.02, -0.02, 0., 10., 50.]);
    assert_eq!(advance_end(level, Some(500.)), Some(20.));
    assert_eq!(advance_end(slanted, Some(500.)), Some(20.));
    assert_eq!(advance_end(rotated, Some(500.)), None);
    assert_eq!(advance_end(Affine::FLIP_X, Some(500.)), None);
    for width in [Some(0.), Some(-3.), Some(5000.), Some(f32::NAN), None] {
        assert_eq!(advance_end(level, width), None);
    }
}

#[test]
fn spaced_splits_over_a_tenth_of_an_em() {
    let glyph = |x| PageGlyph {
        text: "a".into(),
        rect: [x, 0., x + 5., 10.],
        em: 10.,
    };
    assert!(spaced(&glyph(0.), &glyph(6.05)));
    assert!(!spaced(&glyph(0.), &glyph(6.)));
    assert!(!spaced(&glyph(0.), &glyph(5.95)));
    assert!(!spaced(&glyph(0.), &glyph(4.7)));
}

mod overprinted_spaces {
    use super::{PageGlyph, swallowed};

    #[test]
    fn a_space_under_the_tail_of_the_glyph_before_is_swallowed() {
        let ligature = PageGlyph {
            text: "ﬁ".into(),
            rect: [100., 700., 106., 710.],
            em: 10.,
        };
        assert!(swallowed(&ligature, [103., 700., 106., 710.]));
        assert!(swallowed(&ligature, [103., 700., 106.4, 710.]));
    }

    #[test]
    fn a_word_space_after_a_glyph_is_not_swallowed() {
        let letter = PageGlyph {
            text: "i".into(),
            rect: [100., 700., 102.2, 710.],
            em: 10.,
        };
        assert!(!swallowed(&letter, [102.2, 700., 104.7, 710.]));
        assert!(!swallowed(&letter, [102., 720., 104., 730.]));
        assert!(!swallowed(&letter, [100., 720., 102., 730.]));
        assert!(!swallowed(&letter, [98., 700., 101., 710.]));
        let space = PageGlyph {
            text: " ".into(),
            ..letter
        };
        assert!(!swallowed(&space, [100., 700., 102., 710.]));
    }
}
