//! Compare the reader's inferred labels with numbers sampled from page headers and footers.

use std::collections::HashMap;

use super::{Outcome, fail, pass, skip};
use crate::pdf_labels::PageLabels;

pub(super) fn compare(found: &[(usize, usize)], pages: usize, labels: &PageLabels) -> Outcome {
    let mut offsets = HashMap::new();
    for &(page, number) in found {
        *offsets.entry(page as i64 - number as i64).or_insert(0usize) += 1;
    }
    let mut shown = (1..=pages).filter_map(|page| labels.printed(page).map(|label| (page, label)));
    let no_pattern = |reason: &str| {
        let mut shown = shown.clone();
        let Some((page, label)) = shown.next() else {
            return skip(reason);
        };
        fail(format!(
            "the PDF has no /PageLabels and its pages print no steady numbers, but the reader shows {} labels (p.{page} shows {label:?})",
            1 + shown.count()
        ))
    };
    let Some((&offset, &agree)) = offsets.iter().max_by_key(|(_, count)| **count) else {
        return no_pattern("the PDF has no /PageLabels and prints no page numbers that poppler finds");
    };
    if found.len() < 4 || agree * 10 < found.len() * 6 {
        return no_pattern(&format!(
            "the PDF has no /PageLabels; {} sampled pages print a number but not at one steady offset",
            found.len()
        ));
    }
    if offset == 0 {
        if let Some((page, label)) = shown.find(|(page, label)| *label != page.to_string()) {
            return fail(format!(
                "printed numbers equal page numbers, but the reader shows p.{page} as {label:?}"
            ));
        }
        return skip("no /PageLabels; printed numbers equal page numbers; nothing to show");
    }

    // A missing label matters only on the steady sequence. Every displayed label must match its sample.
    let wrong: Vec<String> = found
        .iter()
        .filter_map(|&(page, number)| match labels.printed(page) {
            Some(label) if label != number.to_string() => {
                Some(format!("p.{page} prints {number}, the reader shows {label:?}"))
            }
            None if page as i64 - number as i64 == offset => {
                Some(format!("p.{page} prints {number}, the reader shows None"))
            }
            _ => None,
        })
        .take(3)
        .collect();
    let detail = format!(
        "no /PageLabels; {agree} of {} sampled pages print their number at an offset of {offset} (p.{} prints {})",
        found.len(),
        found[0].0,
        found[0].1
    );
    if wrong.is_empty() {
        pass(format!("{detail}; the reader shows them"))
    } else {
        fail(format!(
            "{detail}, but the reader does not show them: {}",
            wrong.join(" | ")
        ))
    }
}

mod tests {
    use super::*;
    use crate::file_view::corpus_tests::Verdict;
    use crate::pdf::tests::pdf_built;
    use hayro::hayro_syntax::Pdf;
    use std::sync::Arc;

    // Use generated label ranges to stand in for the reader's inferred labels.
    fn verdict(found: &[(usize, usize)], ranges: &str) -> Verdict {
        let catalog = format!("/PageLabels << /Nums [{ranges}] >>");
        let pdf = Pdf::new(Arc::new(pdf_built(6, "", &catalog, ""))).unwrap();
        compare(found, 6, &PageLabels::read(&pdf)).verdict
    }

    #[test]
    fn physical_numbers_allow_missing_or_matching_labels() {
        let found = &[(1, 1), (2, 2), (3, 3), (4, 4)];
        assert_eq!(verdict(found, ""), Verdict::Skip);
        assert_eq!(verdict(found, "0 << /S /D >>"), Verdict::Skip);
        assert_eq!(verdict(found, "0 << /S /D >> 5 << /S /r >>"), Verdict::Fail);
    }

    #[test]
    fn unsteady_numbers_require_no_labels() {
        for found in [&[][..], &[(1, 1), (2, 2), (3, 7), (4, 8)]] {
            assert_eq!(verdict(found, ""), Verdict::Skip);
            assert_eq!(verdict(found, "0 << /S /D >>"), Verdict::Fail);
        }
    }

    #[test]
    fn shifted_numbers_require_labels_and_check_outliers() {
        let found = &[(2, 1), (3, 2), (4, 3), (5, 4), (6, 9)];
        assert_eq!(verdict(found, ""), Verdict::Fail);
        assert_eq!(verdict(found, "0 << >> 1 << /S /D >> 5 << >>"), Verdict::Pass);
        assert_eq!(verdict(found, "0 << >> 1 << /S /D >>"), Verdict::Fail);
        assert_eq!(
            verdict(found, "0 << >> 1 << /S /D >> 5 << /S /D /St 9 >>"),
            Verdict::Pass
        );
    }
}
