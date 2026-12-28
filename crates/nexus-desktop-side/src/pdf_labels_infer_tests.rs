use std::sync::Arc;

use super::Printed::{Arabic as A, Roman as R};
use super::*;
use crate::pdf::tests::pdf_pages;
use crate::pdf_labels::PageLabels;

fn samples(count: usize, numbers: impl Fn(usize) -> Vec<Printed>) -> Vec<Sample> {
    sample(count).into_iter().map(|p| (p, numbers(p))).collect()
}

#[test]
fn a_steady_offset_of_eight_labels_the_pages_from_where_one_is_printed() {
    let mut pages = samples(621, |p| if p > 8 { vec![A(p - 8)] } else { vec![] });
    pages.insert(pages.len() - 1, (620, vec![A(612), A(486), A(344)]));
    let labels = labels_from(621, &pages).unwrap();
    assert!(labels[..8].iter().all(String::is_empty));
    assert_eq!(labels[8], "1");
    assert_eq!(labels[25], "18");
    assert_eq!(labels[299], "292");
    assert_eq!(labels[620], "613");
}

#[test]
fn roman_front_matter_then_arabic() {
    let pages = samples(40, |p| match p {
        2..=6 => vec![R(p, true)],
        8.. => vec![A(p - 7)],
        _ => vec![],
    });
    let labels = labels_from(40, &pages).unwrap();
    assert_eq!(&labels[..8], ["", "ii", "iii", "iv", "v", "vi", "", "1"]);
    assert_eq!(labels[39], "33");
}

#[test]
fn offset_zero_shows_nothing() {
    assert!(labels_from(40, &samples(40, |p| vec![A(p)])).is_none());
}

#[test]
fn chapter_numbers_beside_page_numbers_do_not_win() {
    assert!(labels_from(60, &samples(60, |p| vec![A(p.div_ceil(6)), A(p)])).is_none());
}

#[test]
fn scattered_numbers_show_nothing() {
    assert!(labels_from(100, &samples(100, |p| vec![A(p * 7 % 97 + 1)])).is_none());
}

#[test]
fn a_contradiction_inside_the_range_shows_nothing() {
    let pages = samples(111, |p| match p {
        1..=8 => vec![],
        51 => vec![A(p - 20)],
        _ => vec![A(p - 8)],
    });
    assert!(labels_from(111, &pages).is_none());
}

#[test]
fn fewer_than_four_agreeing_pages_show_nothing() {
    let pages = samples(6, |p| if p <= 3 { vec![A(p + 695); 2] } else { vec![] });
    assert!(labels_from(6, &pages).is_none());
}

#[test]
fn contradictions_bound_a_reprint() {
    let pages = samples(6, |p| {
        if p == 1 || p == 6 {
            vec![A(99)]
        } else {
            vec![A(p + 695)]
        }
    });
    assert_eq!(labels_from(6, &pages).unwrap(), ["", "697", "698", "699", "700", ""]);
}

#[test]
fn a_competing_offset_with_half_the_votes_blocks_labels() {
    let pages = samples(8, |p| {
        if p <= 4 {
            vec![A(p + 1), A(p + 2)]
        } else {
            vec![A(p + 1)]
        }
    });
    assert!(labels_from(8, &pages).is_none());
}

fn at(text: &str, top: f32) -> Vec<PageGlyph> {
    text.chars()
        .enumerate()
        .filter(|(_, c)| *c != ' ')
        .map(|(i, c)| {
            let x = 72. + i as f32 * 6.;
            PageGlyph {
                text: c.to_string(),
                rect: [x, top, x + 6., top + 9.],
                em: 9.,
            }
        })
        .collect()
}

#[test]
fn the_first_or_last_word_of_an_edge_line_is_its_number() {
    for (text, top, expected) in [
        ("18 Chapter 1 | Introduction", 25., vec![A(18)]),
        ("Chapter 1 | Introduction to Biology 5", 25., vec![A(5)]),
        ("– 7 –", 760., vec![A(7)]),
        ("xiv", 760., vec![R(14, true)]),
        ("(IV) text [0696]", 25., vec![R(4, false), A(696)]),
        ("page 12 of the text 34", 400., vec![]),
        ("Index", 25., vec![]),
        ("IIII text 12345", 25., vec![]),
    ] {
        assert_eq!(printed(&at(text, top), 792.), expected, "{text}");
    }
}

#[test]
fn sample_covers_the_front_and_spans_the_document_without_repeats() {
    let pages = sample(621);
    assert_eq!(pages[..12], (1..=12).collect::<Vec<_>>());
    assert_eq!(pages.last(), Some(&621));
    assert!(pages.len() <= 24);
    assert!(pages.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(sample(5), [1, 2, 3, 4, 5]);
}

#[test]
fn a_pdf_without_page_labels_gets_the_numbers_it_prints() {
    let streams: Vec<_> = (1..=14).map(|p| {
        let footer = match p {
            1 => String::new(),
            2..=4 => roman(p).to_ascii_lowercase(),
            _ => (p - 4).to_string(),
        };
        format!("BT /F1 10 Tf 72 700 Td (Body text of page {p} with enough words.) Tj ET\nBT /F1 9 Tf 300 40 Td ({footer}) Tj ET")
    }).collect();
    let pdf = Pdf::new(Arc::new(pdf_pages(
        &streams.iter().map(String::as_str).collect::<Vec<_>>(),
    )))
    .unwrap();
    let labels = PageLabels::read(&pdf);
    assert_eq!(labels.printed(1), None);
    assert_eq!(labels.printed(2), Some("ii"));
    assert_eq!(labels.printed(4), Some("iv"));
    assert_eq!(labels.printed(5), Some("1"));
    assert_eq!(labels.printed(14), Some("10"));
    assert_eq!(labels.resolve("3"), Some(7));
}
