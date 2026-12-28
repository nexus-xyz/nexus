use super::*;
use crate::pdf::tests::{pdf_built, pdf_with_objects};
use std::sync::Arc;

/// The outline of a ten-page PDF whose extra objects are `objects`, the first numbered 23, with `catalog` added.
fn outline(catalog: &str, objects: &[&str]) -> Outline {
    let objects: Vec<String> = objects.iter().map(|object| object.to_string()).collect();
    let pdf = Pdf::new(Arc::new(pdf_with_objects(&[""; 10], catalog, &objects))).unwrap();
    Outline::read(&pdf)
}

fn titles(outline: &Outline) -> Vec<&str> {
    outline.entries().iter().map(|entry| entry.title.as_str()).collect()
}

fn entry(title: &str, depth: usize, to: Option<Spot>, open: bool, end: usize) -> Entry {
    Entry {
        title: title.into(),
        depth,
        to,
        open,
        end,
    }
}

#[test]
fn a_nested_outline_reads_in_order_with_explicit_named_and_go_to_destinations() {
    // Page n (from 1) is object 1 + 2n.
    let read = outline(
        "/Outlines 23 0 R /Names << /Dests << /Names [(chapter.2) [11 0 R /Fit] (sec.loss) [9 0 R /FitH 600]] >> >>",
        &[
            "<< /Type /Outlines /First 24 0 R /Count 4 >>",
            "<< /Title (1 Introduction) /Next 27 0 R /First 25 0 R /Count 2 /Dest [3 0 R /XYZ 0 792 null] >>",
            "<< /Title (1.1   Supervised\nlearning) /Next 26 0 R /Dest [5 0 R /XYZ 0 400 null] >>",
            "<< /Title (1.2 Loss functions) /A << /S /GoTo /D (sec.loss) >> >>",
            "<< /Title (2 Shallow networks) /First 28 0 R /Count -1 /Dest (chapter.2) >>",
            // "2.1 Neural" in UTF-16.
            "<< /Title <FEFF0032002E00310020004E0065007500720061006C> /Dest [13 0 R /XYZ 0 792 null] >>",
        ],
    );
    assert_eq!(
        read.entries(),
        [
            entry("1 Introduction", 0, Some(Spot::top(1)), true, 3),
            entry(
                "1.1 Supervised learning",
                1,
                Some(Spot {
                    page: 2,
                    down: 392. / 792.
                }),
                false,
                2
            ),
            entry(
                "1.2 Loss functions",
                1,
                Some(Spot {
                    page: 4,
                    down: 192. / 792.
                }),
                false,
                3
            ),
            entry("2 Shallow networks", 0, Some(Spot::top(5)), false, 5),
            entry("2.1 Neural", 1, Some(Spot::top(6)), false, 5),
        ]
    );
}

#[test]
fn a_cycle_in_the_outline_stops_where_it_comes_back() {
    let read = outline(
        "/Outlines 23 0 R",
        &[
            "<< /First 24 0 R >>",
            // A's first child is A itself; B's next is A again.
            "<< /Title (A) /Next 25 0 R /First 24 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title (B) /Next 24 0 R /Dest [5 0 R /Fit] >>",
        ],
    );
    assert_eq!(titles(&read), ["A", "B"]);
    assert!(read.entries().iter().all(|entry| entry.depth == 0));
}

#[test]
fn a_damaged_entry_is_left_out_and_the_rest_stays() {
    let read = outline(
        "/Outlines 23 0 R",
        &[
            "<< /First 24 0 R >>",
            // No title: left out, its sibling after it read.
            "<< /Next 25 0 R /Dest [3 0 R /Fit] >>",
            // A destination that leads nowhere: kept, without a page.
            "<< /Title (Kept) /Next 26 0 R /Dest (nowhere) >>",
            "<< /Title 7 /Next 27 0 R >>",
            // Its next is missing: the outline ends there.
            "<< /Title (Also kept) /Next 99 0 R /Dest [5 0 R /Fit] >>",
        ],
    );
    assert_eq!(titles(&read), ["Kept", "Also kept"]);
    assert_eq!(read.entries()[0].to, None);
    assert_eq!(read.entries()[1].to, Some(Spot::top(2)));
}

#[test]
fn a_pdf_without_an_outline_or_with_one_that_does_not_read_has_none() {
    let none = Pdf::new(Arc::new(pdf_built(3, "", "", ""))).unwrap();
    assert!(Outline::read(&none).is_empty());
    assert!(outline("/Outlines 5", &[]).is_empty());
    // A page where the outline should be: it has no items.
    assert!(outline("/Outlines 3 0 R", &[]).is_empty());
}

#[test]
fn a_huge_or_deep_outline_is_cut_off_at_its_limits() {
    let deep: Vec<String> = std::iter::once("<< /First 24 0 R >>".to_string())
        .chain((0..40).map(|n| format!("<< /Title (Level {n}) /First {} 0 R /Count 1 >>", 25 + n)))
        .collect();
    let read = outline("/Outlines 23 0 R", &deep.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(read.len(), DEEPEST);
    assert_eq!(read.entries()[DEEPEST - 1].depth, DEEPEST - 1);
    let wide: Vec<String> = std::iter::once("<< /First 24 0 R >>".to_string())
        .chain((0..MOST + 50).map(|n| format!("<< /Title (Entry {n}) /Next {} 0 R >>", 25 + n)))
        .collect();
    let read = outline("/Outlines 23 0 R", &wide.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(read.len(), MOST);
}

/// Chapter 1 and its first section on page 1's top, a section halfway down page 3, chapter 2 on page 5, and an entry
/// that goes nowhere.
fn book() -> Outline {
    Outline(vec![
        entry("1 Introduction", 0, Some(Spot::top(1)), true, 3),
        entry("1.1 Supervised learning", 1, Some(Spot::top(1)), false, 2),
        entry("1.2 Loss functions", 1, Some(Spot { page: 3, down: 0.5 }), false, 3),
        entry("2 Shallow networks", 0, Some(Spot::top(5)), false, 6),
        entry("2.1 Neural network examples", 1, Some(Spot::top(6)), false, 5),
        entry("2.2 Least squares loss", 1, Some(Spot::top(7)), false, 6),
        entry("Index", 0, None, false, 7),
    ])
}

#[test]
fn the_current_section_is_the_deepest_last_entry_at_or_above_the_reading_line() {
    let book = book();
    assert_eq!(book.current(Spot::top(1)), Some(1), "the section on the chapter's line");
    assert_eq!(book.current(Spot { page: 3, down: 0.4 }), Some(1));
    assert_eq!(book.current(Spot { page: 3, down: 0.5 }), Some(2));
    assert_eq!(
        book.current(Spot { page: 3, down: 0.4995 }),
        Some(2),
        "a jump lands on the line within a rounding"
    );
    assert_eq!(book.current(Spot { page: 5, down: 0.9 }), Some(3));
    assert_eq!(book.current(Spot { page: 40, down: 0.9 }), Some(5));
    let late = Outline(vec![entry("Chapter", 0, Some(Spot::top(2)), false, 1)]);
    assert_eq!(
        late.current(Spot { page: 1, down: 0.5 }),
        None,
        "before the first entry"
    );
    assert_eq!(Outline::default().current(Spot::top(1)), None);
}

#[test]
fn folded_entries_hide_their_children_and_the_current_one_stands_for_them() {
    let book = book();
    let open: Vec<bool> = book.entries().iter().map(|entry| entry.open).collect();
    let rows = book.rows(&open, "");
    let shown: Vec<(usize, Option<bool>)> = rows.iter().map(|row| (row.entry, row.open)).collect();
    assert_eq!(
        shown,
        [(0, Some(true)), (1, None), (2, None), (3, Some(false)), (6, None)]
    );
    // Reading in 2.1, folded under chapter 2: chapter 2's row stands for it.
    assert_eq!(book.row_of(&rows, 4), Some(3));
    assert_eq!(book.row_of(&rows, 2), Some(2));
    let mut unfolded = open.clone();
    unfolded[3] = true;
    unfolded[0] = false;
    let rows = book.rows(&unfolded, "");
    let entries: Vec<usize> = rows.iter().map(|row| row.entry).collect();
    assert_eq!(entries, [0, 3, 4, 5, 6]);
    assert_eq!(book.row_of(&rows, 4), Some(2));
}

#[test]
fn a_filter_keeps_the_matches_and_their_parents_open_and_marks_the_match() {
    let book = book();
    let folded = vec![false; book.len()];
    let rows = book.rows(&folded, "  LOSS ");
    assert_eq!(
        rows,
        [
            Row {
                entry: 0,
                open: Some(true),
                hit: None
            },
            Row {
                entry: 2,
                open: None,
                hit: Some(4..8)
            },
            Row {
                entry: 3,
                open: Some(true),
                hit: None
            },
            Row {
                entry: 5,
                open: None,
                hit: Some(18..22)
            },
        ]
    );
    // A matching parent shows without its children that do not match.
    let rows = book.rows(&folded, "shallow");
    assert_eq!(
        rows,
        [Row {
            entry: 3,
            open: Some(false),
            hit: Some(2..9)
        }]
    );
    assert!(book.rows(&folded, "attention").is_empty());
}

#[test]
fn a_match_ignores_case_beyond_ascii_and_marks_the_original_bytes() {
    assert_eq!(find("Über Lösungen", "ÜBER"), Some(0..5));
    assert_eq!(find("Über Lösungen", "lös"), Some(6..10));
    assert_eq!(find("Loss", "losses"), None);
}
