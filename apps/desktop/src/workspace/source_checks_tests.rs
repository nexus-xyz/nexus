//! The app's own source, under the checks `nexus-desktop-ui` runs on the desktop crates. They live here because
//! `crates.yml` does not run on a change to the app alone.

use std::path::Path;

use nexus_desktop_ui::source_checks;

const SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

#[test]
fn every_text_the_app_passes_to_tr_is_translated() {
    let (seen, missing) = source_checks::untranslated(Path::new(SRC));
    assert!(seen > 0, "found no literal passed to tr: the scan reads nothing");
    assert!(missing.is_empty(), "not in locales/app.yml:\n{}", missing.join("\n"));
}

#[test]
fn the_app_draws_no_text_in_the_page_fill() {
    let (read, found) = source_checks::text_in_page_fill(Path::new(SRC));
    assert!(read > 0, "the scan reads nothing");
    assert!(found.is_empty(), "text in the page fill: {found:#?}");
}
