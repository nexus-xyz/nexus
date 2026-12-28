//! The corpus runner on a PDF made here, so it keeps working while no corpus is at hand.

use super::*;
use crate::pdf::tests::pdf_described;

const SUBJECTS: [&str; 8] = [
    "The careful reader",
    "A slow summer river",
    "Every quiet engine",
    "The tall green bridge",
    "Some patient gardeners",
    "The old paper lantern",
    "A distant bright harbor",
    "The humble copper kettle",
];

const PREDICATES: [&str; 6] = [
    "follows the narrow road toward the old stone house.",
    "remembers the long winter better than anyone else.",
    "measures each small step against the garden wall.",
    "carries a heavy basket of apples across the field.",
    "listens to the steady rain falling on the roof.",
    "paints the morning sky long before the breakfast bell.",
];

/// Four pages of prose in two paragraphs each (every line its own sentence), a running header and a page number,
/// labelled i, ii, 1, 2.
fn fixture() -> Vec<u8> {
    let streams: Vec<String> = (0..4)
        .map(|page| {
            let mut stream = String::from("BT /F1 9 Tf 72 750 Td (A running header of the generated fixture) Tj ET\n");
            stream.push_str(&format!("BT /F1 9 Tf 300 40 Td ({}) Tj ET\n", page + 1));
            for paragraph in 0..2 {
                let top = 690 - paragraph * 170;
                stream.push_str(&format!("BT /F1 11 Tf 72 {top} Td 16 TL\n"));
                for line in 0..6 {
                    let at = page * 12 + paragraph * 6 + line;
                    stream.push_str(&format!("({} {}) '\n", SUBJECTS[at % 8], PREDICATES[(at / 8) % 6]));
                }
                stream.push_str("ET\n");
            }
            stream
        })
        .collect();
    let streams: Vec<&str> = streams.iter().map(String::as_str).collect();
    pdf_described(&streams, "/PageLabels << /Nums [0 << /S /r >> 2 << /S /D >>] >>", "")
}

#[test]
fn the_runner_gives_every_feature_a_verdict_on_a_generated_pdf_and_writes_its_json() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("fixture.pdf");
    std::fs::write(&path, fixture()).expect("written");
    let entry = Entry {
        id: "fixture".into(),
        path,
        kind: "book".into(),
        layout: "single_column".into(),
    };
    let results = folder.path().join("results");
    let reports = run_all(std::slice::from_ref(&entry), &results);
    let [report] = reports.as_slice() else {
        panic!("one report")
    };
    let names: Vec<&str> = report.results.iter().map(|(name, ..)| *name).collect();
    let expected: Vec<&str> = FEATURES.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, expected, "every feature is run, in order");
    let failed: Vec<String> = report
        .results
        .iter()
        .filter(|(_, outcome, _)| outcome.verdict == Verdict::Fail)
        .map(|(name, outcome, _)| format!("{name}: {}", outcome.detail))
        .collect();
    assert!(failed.is_empty(), "the generated PDF fails: {failed:?}");
    let open = &report.results[0].1;
    assert_eq!(open.verdict, Verdict::Pass, "{}", open.detail);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(results.join("fixture.json")).expect("the JSON")).expect("valid JSON");
    assert_eq!(json["pdf"], "fixture");
    assert_eq!(json["results"].as_object().map(|map| map.len()), Some(16));
    assert!(json["results"]["open"]["ms"].is_number());
    assert!(table(&reports).contains("fixture"));
}

#[test]
fn a_check_that_panics_or_overruns_is_a_failure_of_that_feature_alone() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("fixture.pdf");
    std::fs::write(&path, fixture()).expect("written");
    let ctx = Arc::new(Ctx::from_bytes(&path, Arc::new(std::fs::read(&path).expect("read"))).expect("opens"));
    let (outcome, _) = run_feature(&ctx, "panics", |_| panic!("a bad PDF"), Duration::from_secs(30));
    assert_eq!(outcome.verdict, Verdict::Fail);
    assert!(outcome.detail.contains("a bad PDF"), "{}", outcome.detail);
    let (outcome, _) = run_feature(
        &ctx,
        "hangs",
        |_| {
            std::thread::sleep(Duration::from_secs(3));
            pass("late")
        },
        Duration::from_millis(100),
    );
    assert_eq!(outcome.verdict, Verdict::Fail);
    assert!(outcome.detail.contains("longer than"), "{}", outcome.detail);
}

#[test]
fn the_manifest_is_read_as_a_list_or_an_object_and_filtered_by_id_and_kind() {
    let folder = tempfile::tempdir().expect("a folder");
    std::fs::write(
        folder.path().join("manifest.json"),
        r#"{"pdfs": [
            {"id": "book-one", "path": "books/one.pdf", "category": "books", "layout": "two_column"},
            {"path": "papers/two.pdf"},
            {"id": "article-three", "path": "articles/three.pdf"}
        ]}"#,
    )
    .expect("written");
    let entries = read_manifest(folder.path()).expect("read");
    let kinds: Vec<(&str, &str)> = entries.iter().map(|e| (e.id.as_str(), e.kind.as_str())).collect();
    assert_eq!(
        kinds,
        [("book-one", "book"), ("two", "paper"), ("article-three", "article")],
        "the kind comes from the entry, the folder or the id"
    );
    assert_eq!(entries[0].layout, "two_column");
    assert!(entries[0].path.starts_with(folder.path()));
}
