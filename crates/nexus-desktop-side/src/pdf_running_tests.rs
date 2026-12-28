use crate::pdf::PageGlyph;
use crate::reader::{Mark, Page, lines, running_lines, text_across, text_between};

fn at(text: &str, left: f32, top: f32) -> Vec<PageGlyph> {
    text.chars()
        .enumerate()
        .filter(|(_, c)| *c != ' ')
        .map(|(n, c)| {
            let x = left + n as f32 * 10.;
            PageGlyph {
                text: c.to_string(),
                rect: [x, top, x + 10., top + 12.],
                em: 12.,
            }
        })
        .collect()
}

fn leaf<'a>(book: &'a [Vec<PageGlyph>]) -> impl Fn(usize) -> Page<'a> {
    move |n| Page {
        glyphs: book.get(n).map_or(&[], Vec::as_slice),
        height: 800.,
        ..Page::default()
    }
}

fn journal(body: [&str; 4], extra_footer: bool) -> Vec<Vec<PageGlyph>> {
    body.into_iter()
        .enumerate()
        .map(|(n, text)| {
            let mut page = Vec::new();
            if n == 0 {
                page.extend(at("Selected for a Viewpoint in Physics", 250., 8.));
            }
            page.extend(at("PRL 116, 061102 (2016)", 20., 30.));
            page.extend(at("PHYSICAL REVIEW LETTERS", 300., if n == 0 { 28. } else { 26. }));
            page.extend(at("week ending", 620., 22.));
            page.extend(at("12 FEBRUARY 2016", 610., 34.));
            page.extend(at(text, 20., 300.));
            if n == 0 && extra_footer {
                page.extend(at("0031-9007=16=116(6)=061102(16)", 20., 740.));
            }
            page.extend(at(
                &format!("061102-{}", n + 1),
                380.,
                if n == 0 { 740. } else { 741.5 },
            ));
            if n == 0 && extra_footer {
                page.extend(at("Published by the American Physical Society", 520., 740.));
            }
            page
        })
        .collect()
}

fn copy_from_body(book: &[Vec<PageGlyph>]) -> String {
    let glyph = book[0]
        .iter()
        .position(|g| g.rect[1] == 300.)
        .expect("first body glyph");
    text_across(
        Mark { page: 0, glyph },
        Mark {
            page: 1,
            glyph: book[1].len() - 1,
        },
        leaf(book),
    )
}

#[test]
fn a_journal_head_of_pieces_drops_on_the_first_page_too() {
    let book = journal(["body text of page 0", "body text of page 1", "two", "three"], true);
    assert_eq!(lines(&book[0]).len(), 5);
    assert_eq!(
        copy_from_body(&book),
        "body text of page 0 0031-9007=16=116(6)=061102(16) Published by the American Physical Society body text of page 1"
    );
    for n in 0..2 {
        let texts: Vec<_> = running_lines(n, leaf(&book))
            .into_iter()
            .map(|(a, b)| text_between(&book[n], a, b))
            .collect();
        assert_eq!(
            texts,
            [
                "PRL 116, 061102 (2016) PHYSICAL REVIEW LETTERS week ending 12 FEBRUARY 2016".to_string(),
                format!("061102-{}", n + 1)
            ]
        );
    }
}

#[test]
fn pieces_merge_back_into_one_span_so_a_hyphen_still_rejoins() {
    let mut book = journal(["deep ones gener-", "alize better", "two", "three"], false);
    // Draw the same pieces in another order so only the pieces match.
    let first = lines(&book[1])[0];
    let end = first.1 + 1 - at("week ending", 620., 22.).len();
    book[1][..end].rotate_left(at("PRL 116, 061102 (2016)", 20., 30.).len());
    assert_eq!(lines(&book[1])[0], first);
    assert!(
        running_lines(1, leaf(&book))
            .iter()
            .any(|&(a, b)| a == 0 && b >= first.1)
    );
    assert_eq!(copy_from_body(&book), "deep ones generalize better");
}

#[test]
fn a_short_piece_elsewhere_across_is_not_running() {
    let mut page = at("the energy is conserved", 20., 690.);
    page.extend(at("(3)", 700., 690.));
    let book = [page, vec![], at("(5)", 60., 690.)];
    assert!(running_lines(0, leaf(&book)).is_empty());
}

#[test]
fn a_body_line_near_the_edge_on_one_page_alone_stays() {
    let mut page = at("Notes", 20., 60.);
    page.extend(at("and more", 106., 60.));
    page.extend(at("Figure 3.1 A shallow network.", 20., 715.));
    let book = [page, at("Notes", 20., 60.), at("Shallow networks", 20., 60.)];
    assert_eq!(running_lines(0, leaf(&book)), [(0, 4)]);
    assert!(running_lines(2, leaf(&book)).is_empty());
}

#[test]
fn book_heads_still_match_as_whole_lines() {
    let book = [at("Chapter 1", 20., 60.), at("Chapter 2", 500., 60.)];
    assert_eq!(running_lines(0, leaf(&book)), [(0, book[0].len() - 1)]);
}

mod doi_stamps {
    use super::*;

    const ARTICLE: &str = "DOI: 10.1371/journal.pmed.0020124";
    const TABLE: &str = "DOI: 10.1371/journal.pmed.0020124.t004";
    const FIGURE: &str = "DOI: 10.1371/journal.pmed.0020124.g001";

    fn plos(stamps: &[Option<(&str, f32, f32)>]) -> Vec<Vec<PageGlyph>> {
        stamps
            .iter()
            .enumerate()
            .map(|(n, stamp)| {
                let mut page = at("PLoS Medicine | www.plosmedicine.org", 60., 760.);
                page.extend(at(&format!("Body text of page {n} goes on here."), 40., 300.));
                if let Some(&(text, left, top)) = stamp.as_ref() {
                    page.extend(at(text, left, top));
                }
                page
            })
            .collect()
    }

    fn dropped(book: &[Vec<PageGlyph>], n: usize) -> Vec<String> {
        running_lines(n, leaf(book))
            .into_iter()
            .map(|(a, b)| text_between(&book[n], a, b))
            .collect()
    }

    #[test]
    fn a_float_stamp_at_a_different_height_on_each_page_is_running() {
        let book = plos(&[
            None,
            Some(("DOI: 10.1371/journal.pmed.0020124.t002", 220., 724.)),
            Some(("DOI: 10.1371/journal.pmed.0020124.t003", 40., 729.)),
            None,
            Some((TABLE, 40., 690.)),
            None,
        ]);
        assert!(dropped(&book, 4).iter().any(|text| text == TABLE));
        let copy = text_across(
            Mark { page: 3, glyph: 0 },
            Mark {
                page: 4,
                glyph: book[4].len() - 1,
            },
            leaf(&book),
        );
        assert_eq!(
            copy,
            "Body text of page 3 goes on here. Body text of page 4 goes on here."
        );
    }

    #[test]
    fn a_figure_stamp_matches_a_table_stamp_by_its_stem() {
        let book = plos(&[None, None, Some((FIGURE, 40., 726.)), Some((TABLE, 40., 690.))]);
        assert!(dropped(&book, 2).iter().any(|text| text == FIGURE));
        assert!(dropped(&book, 3).iter().any(|text| text == TABLE));
    }

    #[test]
    fn the_article_doi_without_a_twin_stays() {
        let book = plos(&[
            Some((ARTICLE, 390., 722.)),
            Some((TABLE, 40., 690.)),
            Some(("DOI: 10.1371/journal.pmed.0020124.t003", 40., 729.)),
        ]);
        assert_eq!(dropped(&book, 0), ["PLoS Medicine | www.plosmedicine.org"]);
    }

    #[test]
    fn a_short_equation_number_a_few_points_off_stays() {
        let book = plos(&[Some(("(3.1)", 500., 700.)), Some(("(3.2)", 500., 716.))]);
        for n in 0..2 {
            assert_eq!(dropped(&book, n), ["PLoS Medicine | www.plosmedicine.org"]);
        }
    }

    #[test]
    fn a_stamp_drawn_in_the_middle_of_a_page_stays() {
        let book = plos(&[
            Some(("DOI: 10.1371/journal.pmed.0020124.g002", 45., 410.)),
            Some((FIGURE, 40., 726.)),
        ]);
        assert_eq!(dropped(&book, 0), ["PLoS Medicine | www.plosmedicine.org"]);
    }

    #[test]
    fn stamps_at_opposite_edges_stay() {
        let book = plos(&[Some((TABLE, 40., 60.)), Some((FIGURE, 40., 726.))]);
        assert_eq!(dropped(&book, 0), ["PLoS Medicine | www.plosmedicine.org"]);
    }

    #[test]
    fn a_stamp_sharing_a_line_only_matches_an_overlapping_piece() {
        let mut page = at(TABLE, 40., 690.);
        page.extend(at("Unique note", 460., 690.));
        let mut book = [page, at(FIGURE, 40., 726.)];
        assert_eq!(dropped(&book, 0), [TABLE]);
        book[1] = at(FIGURE, 500., 726.);
        assert!(dropped(&book, 0).is_empty());
    }
}
