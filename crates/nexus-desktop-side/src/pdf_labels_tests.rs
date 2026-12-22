use super::*;
use crate::pdf::tests::pdf_built;
use std::sync::Arc;

fn labels(catalog: &str) -> PageLabels {
    let pdf = Pdf::new(Arc::new(pdf_built(8, "", catalog, ""))).unwrap();
    PageLabels::read(&pdf)
}

#[test]
fn nested_ranges_restart_numbering_and_keep_physical_addresses_available() {
    let labels = labels(
        "/PageLabels << /Kids [
        << /Limits [0 2] /Nums [0 << /S /r >> 2 << /S /r >>] >>
        << /Limits [4 4] /Nums [4 << /S /D >>] >>
    ] >>",
    );
    assert_eq!(labels.printed(4), Some("ii"));
    assert_eq!(labels.resolve(" II "), Some(2));
    assert_eq!(labels.resolve("2"), Some(6));
    assert_eq!(labels.resolve("#2"), Some(2));
    assert_eq!(labels.resolve("8"), Some(8));
    assert_eq!(labels.resolve(""), None);
    assert_eq!(labels.resolve("not a label"), None);
}

#[test]
fn prefixes_and_custom_starts_apply_to_only_their_own_range() {
    let labels = labels(
        "/PageLabels << /Nums [
        0 << /P (Cover) >> 1 << /S /R /St 9 >> 2 << /S /A /St 26 /P (Vol-) >>
        5 << /S /a /St 27 >> 6 << /S /D /St 56 /P <FEFF00A70020> >>
    ] >>",
    );
    let printed: Vec<_> = (1..=8).map(|n| labels.printed(n).unwrap()).collect();
    assert_eq!(
        printed,
        ["Cover", "IX", "Vol-Z", "Vol-AA", "Vol-BB", "aa", "§ 56", "§ 57"]
    );
    assert_eq!(labels.resolve("Vol-BB"), Some(5));
    assert_eq!(labels.resolve("§ 57"), Some(8));
}

#[test]
fn a_hash_in_a_prefix_can_be_part_of_the_label() {
    let labels = labels("/PageLabels << /Nums [0 << /S /D /P (#A-) >>] >>");
    assert_eq!(labels.resolve("#A-2"), Some(2));
}

#[test]
fn exact_case_takes_precedence_when_two_sections_differ_only_in_case() {
    let labels = labels("/PageLabels << /Nums [0 << /S /r >> 4 << /S /R >>] >>");
    assert_eq!(labels.resolve("iv"), Some(4));
    assert_eq!(labels.resolve("IV"), Some(8));
}

#[test]
fn missing_malformed_or_cyclic_metadata_keeps_numeric_navigation() {
    for catalog in [
        "",
        "/PageLabels << /Nums [0 << /S /D /St 0 >>] >>",
        "/PageLabels << /Nums [0 << /S /R /St 2147483647 >>] >>",
        "/PageLabels << /Nums [0 << /S /A /St 2147483647 >>] >>",
        "/PageLabels << /Nums [2 << /S /D >>] >>",
        "/PageLabels << /Nums [0 << /S /r >> 9 << /S /D >>] >>",
        "/PageLabels << /Nums [0 << /S /r >> 0 << /S /D >>] >>",
        "/PageLabels << /Kids [1 0 R] >> /Kids [1 0 R]",
        "/PageLabels << /Nums [0 << /S /r >> 2] >>",
    ] {
        let labels = labels(catalog);
        assert_eq!(labels.printed(2), None, "{catalog}");
        assert_eq!(labels.resolve("2"), Some(2), "{catalog}");
    }
}
