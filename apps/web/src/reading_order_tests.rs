//! Right-to-left text wraps in its column, first words first (vendor/gpui, `reading_order.rs`). These tests shape text
//! with the browser's shaper and the app's own fonts: GPUI's test window shapes none.

use std::sync::Arc;

use gpui_kit::{
    Pixels, SharedString, TextRun, TextSystem, WindowTextSystem, WrapBoundary, WrappedLine, font, point, px,
};
use gpui_renderer_wgpu::CosmicTextSystem;

use crate::fonts::{FALLBACKS, pick};

const UI_FONT: &str = "DM Sans";
const LINE: Pixels = px(20.);
/// A space may hang past the end of its row.
const SPACE: Pixels = px(6.);

const HEBREW: &str = "אנחנו בונים את החבילה, בודקים אותה בדפדפנים ואז מפרסמים אותה לכל המשתמשים שלנו";
const ARABIC: &str = "نبني الحزمة، نختبرها على المتصفحات، ثم ننشرها لجميع المستخدمين في نهاية الأسبوع";

/// `text` wrapped at `width`, in at most `rows` rows.
fn wrap(text: &str, width: Pixels, rows: Option<usize>) -> WrappedLine {
    let shaper = CosmicTextSystem::new_without_system_fonts(UI_FONT);
    let system = Arc::new(TextSystem::new(Arc::new(shaper)));
    let mut fonts = vec![crate::FONTS[0].into()];
    for letter in ["ש", "ب"] {
        let file = pick(&FALLBACKS, letter).expect("a font for the script").file;
        let path = format!("{}/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
        fonts.push(std::fs::read(path).expect("the font is there").into());
    }
    system.add_fonts(fonts).expect("the fonts load");
    let run = TextRun {
        len: text.len(),
        font: font(UI_FONT),
        ..Default::default()
    };
    let text = SharedString::from(text.to_string());
    let lines = WindowTextSystem::new(system)
        .shape_text(text, px(14.), &[run], Some(width), rows)
        .expect("the text shapes");
    lines.into_iter().next().expect("one line")
}

/// Each row's width, and the first and last byte it draws.
fn rows(line: &WrappedLine) -> Vec<(Pixels, usize, usize)> {
    let mut starts = vec![px(0.)];
    let mut ends = vec![(usize::MAX, 0)];
    for (run_ix, run) in line.runs().iter().enumerate() {
        for (glyph_ix, glyph) in run.glyphs.iter().enumerate() {
            if line.wrap_boundaries().contains(&WrapBoundary { run_ix, glyph_ix }) {
                starts.push(glyph.position.x);
                ends.push((usize::MAX, 0));
            }
            let (first, last) = ends.last_mut().expect("a row");
            *first = (*first).min(glyph.index);
            *last = (*last).max(glyph.index);
        }
    }
    starts.push(line.unwrapped_layout.width);
    starts
        .windows(2)
        .zip(ends)
        .map(|(x, (first, last))| (x[1] - x[0], first, last))
        .collect()
}

#[test]
fn right_to_left_text_wraps_in_its_column_first_words_first() {
    let mixed = format!("Nexus {HEBREW} in the browser {HEBREW}");
    for text in [HEBREW, ARABIC, &mixed] {
        let rows = rows(&wrap(text, px(180.), None));
        assert!(rows.len() > 2, "{rows:?}");
        assert!(
            rows.iter().all(|row| row.0 > px(0.) && row.0 <= px(180.) + SPACE),
            "{rows:?}"
        );
        assert!(rows.windows(2).all(|pair| pair[0].2 < pair[1].1), "{rows:?}");
    }
}

#[test]
fn a_word_wider_than_its_column_breaks() {
    let word = "ש".repeat(60);
    let rows = rows(&wrap(&word, px(100.), None));
    assert!(rows.len() > 2 && rows.iter().all(|row| row.0 <= px(100.)), "{rows:?}");
}

#[test]
fn the_last_row_allowed_takes_the_rest() {
    let rows = rows(&wrap(HEBREW, px(180.), Some(2)));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].2, HEBREW.char_indices().last().expect("a letter").0);
}

#[test]
fn a_press_finds_the_letter_under_it() {
    let line = wrap(HEBREW, px(180.), None);
    let rows = rows(&line);
    // The first letter is at the right end of the first row, the second row's at the right end of the second.
    for (row, (width, first, _)) in rows.iter().take(2).enumerate() {
        let press = point(*width - px(2.), LINE * row as f32 + px(5.));
        assert_eq!(line.index_for_position(press, LINE), Ok(*first));
        let place = line.position_for_index(*first, LINE).expect("the letter has a place");
        assert_eq!(place.y, LINE * row as f32);
    }
}

#[test]
fn text_that_fits_and_left_to_right_text_stay_as_they_were() {
    assert_eq!(rows(&wrap("שלום", px(180.), None)).len(), 1);
    let rows = rows(&wrap(
        "We build the bundle, test it in browsers, then publish it.",
        px(180.),
        None,
    ));
    assert!(
        rows.len() > 1 && rows.windows(2).all(|pair| pair[0].2 < pair[1].1),
        "{rows:?}"
    );
}
