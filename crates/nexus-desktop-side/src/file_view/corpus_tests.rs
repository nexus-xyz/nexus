//! The cross-corpus test runner of the PDF reader: every feature on every PDF of a folder of real documents, so no
//! feature is fitted to one book. Each feature runs the reader's own functions on a PDF and is judged against what
//! poppler (`pdftotext`) and qpdf say of the same file, made without the reader's code: a feature is `pass`, `fail` or
//! `skip` (it does not apply to this PDF, or a tool the check needs is not installed) with a one-line detail.
//!
//! ```text
//! PDF_CORPUS=<folder with manifest.json> cargo test --locked -p nexus-desktop-side -- \
//!     corpus_tests::every_feature --ignored --nocapture
//! ```
//!
//! The environment narrows and steers a run: `PDF_ONLY=<id>[,<id>]`, `PDF_KIND=book|article|paper`,
//! `PDF_FEATURES=<feature>[,<feature>]`, `PDF_RESULTS=<folder for one JSON per PDF>`, `PDF_FEATURE_SECS` (the most one
//! feature may take on one PDF, default 240) and `PDF_BUDGET_SECS` (the most one PDF may take whole, default 1500). A
//! check that panics, runs past its time or past the budget is a `fail` with the reason; one bad PDF never stops the
//! run. A committed smoke test runs the same code over a generated PDF so the runner cannot rot.

mod checks_doc;
mod checks_text;
mod truth;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{self as answers, TryRecvError};
use gpui_kit::RenderImage;
use hayro::hayro_syntax::Pdf;

use crate::pdf_engine::{Done, Engine, Key, Opened, PageText, TileKey};
use crate::pdf_find::PageIndex;

use truth::PageTruth;

/// The features, in the order the table and the JSON list them: the ids of the board's columns.
pub(super) const FEATURES: [(&str, fn(&Ctx) -> Outcome); 16] = [
    ("open", checks_text::open),
    ("text", checks_text::text),
    ("select", checks_text::select),
    ("copy", checks_text::copy),
    ("hyphen", checks_text::hyphen),
    ("labels", checks_doc::labels),
    ("outline", checks_doc::outline),
    ("find", checks_text::find),
    ("links", checks_doc::links),
    ("cite", checks_text::cite),
    ("anchors", checks_text::anchors),
    ("save", checks_doc::save),
    ("import", checks_doc::import),
    ("tiles", checks_doc::tiles),
    ("zoom", checks_doc::zoom),
    ("theme", checks_doc::theme),
];

/// How a check ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Pass,
    Fail,
    Skip,
}

impl Verdict {
    fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::Skip => "skip",
        }
    }
}

/// A check's verdict and its one line of detail.
#[derive(Clone, Debug)]
pub(super) struct Outcome {
    pub verdict: Verdict,
    pub detail: String,
}

pub(super) fn pass(detail: impl Into<String>) -> Outcome {
    Outcome {
        verdict: Verdict::Pass,
        detail: detail.into(),
    }
}

pub(super) fn fail(detail: impl Into<String>) -> Outcome {
    Outcome {
        verdict: Verdict::Fail,
        detail: detail.into(),
    }
}

pub(super) fn skip(detail: impl Into<String>) -> Outcome {
    Outcome {
        verdict: Verdict::Skip,
        detail: detail.into(),
    }
}

/// One PDF of the corpus, as its manifest lists it.
#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub id: String,
    pub path: PathBuf,
    pub kind: String,
    pub layout: String,
}

fn kind_of(word: &str) -> Option<&'static str> {
    let word = word.to_lowercase();
    ["book", "article", "paper"]
        .into_iter()
        .find(|kind| word.starts_with(kind))
}

/// The PDFs of `folder`/manifest.json. The manifest is a list (or an object holding one under `pdfs`, `files`, `items`,
/// `entries` or `documents`, or an object of entries by id) of entries with a `path` (relative to the folder), and
/// optionally `id`, `kind` (or `category`) and `layout`. A missing id is the file's name; a missing kind is read from
/// the id's prefix or the folder the file is in.
pub(super) fn read_manifest(folder: &Path) -> Result<Vec<Entry>, String> {
    let text =
        std::fs::read_to_string(folder.join("manifest.json")).map_err(|error| format!("manifest.json: {error}"))?;
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|error| format!("manifest.json: {error}"))?;
    let mut items: Vec<(Option<String>, serde_json::Value)> = Vec::new();
    match json {
        serde_json::Value::Array(list) => items.extend(list.into_iter().map(|item| (None, item))),
        serde_json::Value::Object(map) => {
            let list = ["pdfs", "files", "items", "entries", "documents"]
                .into_iter()
                .find_map(|key| map.get(key).and_then(|list| list.as_array()).cloned());
            match list {
                Some(list) => items.extend(list.into_iter().map(|item| (None, item))),
                None => items.extend(map.into_iter().map(|(id, item)| (Some(id), item))),
            }
        }
        _ => return Err("manifest.json is neither a list nor an object".into()),
    }
    let text_of = |item: &serde_json::Value, keys: &[&str]| {
        keys.iter()
            .find_map(|key| item.get(*key).and_then(|value| value.as_str()))
            .map(str::to_owned)
    };
    let mut entries = Vec::new();
    for (key, item) in items {
        let Some(path) = text_of(&item, &["path", "file", "pdf"]) else {
            continue;
        };
        let path = if Path::new(&path).is_absolute() {
            PathBuf::from(path)
        } else {
            folder.join(path)
        };
        let id = text_of(&item, &["id", "name", "slug"])
            .or(key)
            .or_else(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let kind = text_of(&item, &["kind", "category", "type"])
            .and_then(|word| kind_of(&word).map(str::to_owned))
            .or_else(|| kind_of(&id).map(str::to_owned))
            .or_else(|| {
                path.parent()
                    .and_then(|dir| dir.file_name())
                    .and_then(|name| kind_of(&name.to_string_lossy()))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| "other".into());
        let layout = text_of(&item, &["layout"]).unwrap_or_default();
        entries.push(Entry { id, path, kind, layout });
    }
    Ok(entries)
}

/// How far a wait on the render thread goes before the page counts as lost.
const WAIT: Duration = Duration::from_secs(120);

/// The render thread and what it has answered.
struct Live {
    engine: Engine,
    answered: answers::UnboundedReceiver<Done>,
}

/// One PDF open for the checks: its bytes, what the reader reads when it opens it, a render thread of its own (the
/// reader's engine), and caches of each page's text, find index and poppler's reading.
pub(super) struct Ctx {
    pub path: PathBuf,
    pub bytes: Arc<Vec<u8>>,
    pub opened: Opened,
    pub pdf: Pdf,
    live: Mutex<Live>,
    texts: Mutex<HashMap<usize, Arc<PageText>>>,
    indexes: Mutex<HashMap<usize, Arc<PageIndex>>>,
    truths: Mutex<HashMap<usize, Option<Arc<PageTruth>>>>,
    sample: OnceLock<Vec<usize>>,
    pub poppler: bool,
    pub qpdf: bool,
}

impl Ctx {
    /// Open the PDF the way the reader does: parse, sizes, labels, outline, and a render thread.
    pub fn open(entry: &Entry) -> Result<Ctx, String> {
        let bytes = Arc::new(std::fs::read(&entry.path).map_err(|error| format!("{}: {error}", entry.path.display()))?);
        Self::from_bytes(&entry.path, bytes)
    }

    pub fn from_bytes(path: &Path, bytes: Arc<Vec<u8>>) -> Result<Ctx, String> {
        let (engine, opened, answered) = Engine::open(bytes.clone())?;
        let pdf = Pdf::new(bytes.clone()).map_err(|_| "It is not a valid PDF.".to_string())?;
        Ok(Ctx {
            path: path.to_path_buf(),
            bytes,
            opened,
            pdf,
            live: Mutex::new(Live { engine, answered }),
            texts: Mutex::default(),
            indexes: Mutex::default(),
            truths: Mutex::default(),
            sample: OnceLock::new(),
            poppler: truth::installed("pdftotext"),
            qpdf: truth::installed("qpdf"),
        })
    }

    pub fn pages(&self) -> usize {
        self.opened.sizes.len()
    }

    /// Draw `pages` and `tiles` and wait for all of them. The error says which did not draw.
    #[allow(clippy::type_complexity)]
    pub fn draw(
        &self,
        pages: &[Key],
        tiles: &[TileKey],
        within: Duration,
    ) -> Result<(HashMap<Key, Arc<RenderImage>>, HashMap<TileKey, Arc<RenderImage>>), String> {
        let mut live = self.live.lock().map_err(|_| "the render thread is lost".to_string())?;
        let Live { engine, answered } = &mut *live;
        for key in pages {
            engine.settle(*key);
        }
        for key in tiles {
            engine.settle_tile(*key);
        }
        engine.want(pages);
        engine.want_tiles(tiles);
        let (mut drawn, mut cut) = (HashMap::new(), HashMap::new());
        let end = Instant::now() + within;
        while drawn.len() < pages.len() || cut.len() < tiles.len() {
            match answered.try_recv() {
                Ok(Done::Page(key, image)) => {
                    engine.settle(key);
                    drawn.insert(key, image);
                }
                Ok(Done::Tile(key, Some(image))) => {
                    engine.settle_tile(key);
                    cut.insert(key, image);
                }
                Ok(Done::Tile(key, None)) => {
                    return Err(format!(
                        "page {} tile {},{} did not draw",
                        key.page + 1,
                        key.col,
                        key.row
                    ));
                }
                Ok(Done::Skipped(key)) => return Err(format!("page {} did not draw", key.page + 1)),
                Ok(Done::Text(page, text)) => {
                    self.texts
                        .lock()
                        .map_err(|_| "poisoned".to_string())?
                        .insert(page, text);
                }
                Ok(Done::Indexed(..)) => {}
                Err(TryRecvError::Closed) => return Err("the render thread stopped".into()),
                Err(TryRecvError::Empty) => {
                    if Instant::now() > end {
                        return Err(format!("no answer in {} s", within.as_secs()));
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        Ok((drawn, cut))
    }

    /// Page `page` (from 0)'s text and glyph boxes, read by the reader's render thread. Panics when it does not come.
    pub fn text(&self, page: usize) -> Arc<PageText> {
        if let Some(found) = self.texts.lock().expect("texts").get(&page) {
            return found.clone();
        }
        let mut live = self.live.lock().expect("the render thread");
        let Live { engine, answered } = &mut *live;
        if let Some(found) = self.texts.lock().expect("texts").get(&page) {
            return found.clone();
        }
        engine.text(page);
        let end = Instant::now() + WAIT;
        loop {
            match answered.try_recv() {
                Ok(Done::Text(got, text)) => {
                    self.texts.lock().expect("texts").insert(got, text.clone());
                    if got == page {
                        return text;
                    }
                }
                Ok(_) => {}
                Err(TryRecvError::Closed) => panic!("the render thread stopped"),
                Err(TryRecvError::Empty) => {
                    assert!(
                        Instant::now() < end,
                        "no text for page {} in {} s",
                        page + 1,
                        WAIT.as_secs()
                    );
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }

    /// Page `page` (from 0)'s find index.
    pub fn index(&self, page: usize) -> Arc<PageIndex> {
        if let Some(found) = self.indexes.lock().expect("indexes").get(&page) {
            return found.clone();
        }
        let index = Arc::new(PageIndex::of(&self.text(page).glyphs));
        self.indexes.lock().expect("indexes").insert(page, index.clone());
        index
    }

    /// Poppler's reading of page `page` (from 1); None without pdftotext.
    pub fn truth(&self, page: usize) -> Option<Arc<PageTruth>> {
        if !self.poppler {
            return None;
        }
        if let Some(found) = self.truths.lock().expect("truths").get(&page) {
            return found.clone();
        }
        let read = truth::read_page(&self.path, page).map(Arc::new);
        self.truths.lock().expect("truths").insert(page, read.clone());
        read
    }

    /// Pages (from 1) with running text to measure on: spread over the document, each with at least 120 words by
    /// poppler's count (30 for a slide deck), `SAMPLE` of them. Without poppler, pages whose glyphs number 500 or more.
    pub fn sample(&self) -> &[usize] {
        self.sample.get_or_init(|| {
            let n = self.pages();
            let spread = |count: usize| -> Vec<usize> {
                let mut pages: Vec<usize> = (0..count).map(|i| 1 + i * n / count).collect();
                pages.dedup();
                pages
            };
            let enough = |page: usize, words: usize| match self.truth(page) {
                Some(truth) => truth.word_count() >= words,
                None => self.text(page - 1).glyphs.len() >= words * 5,
            };
            for words in [120, 30] {
                let mut found: Vec<usize> = Vec::new();
                for page in spread((SAMPLE * 4).min(n)) {
                    if enough(page, words) {
                        found.push(page);
                    }
                    if found.len() == SAMPLE {
                        break;
                    }
                }
                if found.len() >= SAMPLE.min(3) || words == 30 {
                    return found;
                }
            }
            Vec::new()
        })
    }

    /// Pages (from 1) to draw: the sampled pages, up to `most`, or, where none has text to sample (a scan, all picture),
    /// pages spread over the document.
    pub fn render_pages(&self, most: usize) -> Vec<usize> {
        let sampled = self.sample();
        if !sampled.is_empty() {
            return sampled.iter().copied().take(most).collect();
        }
        let n = self.pages();
        let count = most.min(3).min(n);
        let mut pages: Vec<usize> = (0..count).map(|i| 1 + i * n / count.max(1)).collect();
        pages.dedup();
        pages
    }
}

/// How many pages the sampled checks look at.
pub(super) const SAMPLE: usize = 12;

/// The pixels of a drawn page or tile: its width, height and BGRA bytes.
pub(super) fn pixels(image: &RenderImage) -> (usize, usize, &[u8]) {
    let size = image.size(0);
    (
        size.width.0 as usize,
        size.height.0 as usize,
        image.as_bytes(0).unwrap_or_default(),
    )
}

/// A panic's message.
fn panic_text(panic: Box<dyn std::any::Any + Send>) -> String {
    let text = panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
        .unwrap_or_else(|| "a panic".into());
    format!("panicked: {text}")
}

/// Run one check on a thread of its own, so a panic or a hang is that feature's `fail` and nothing more.
fn run_feature(ctx: &Arc<Ctx>, name: &str, check: fn(&Ctx) -> Outcome, within: Duration) -> (Outcome, u128) {
    let started = Instant::now();
    let (send, receive) = mpsc::channel();
    let context = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("corpus-{name}"))
        .stack_size(32 << 20)
        .spawn(move || {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&context)));
            let _ = send.send(outcome);
        });
    let outcome = match spawned {
        Err(error) => fail(format!("could not start: {error}")),
        Ok(_) => match receive.recv_timeout(within) {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(panic)) => fail(panic_text(panic)),
            Err(_) => fail(format!("took longer than {} s", within.as_secs())),
        },
    };
    (outcome, started.elapsed().as_millis())
}

/// One PDF's results, in `FEATURES` order.
pub(super) struct Report {
    pub entry: Entry,
    pub pages: usize,
    pub results: Vec<(&'static str, Outcome, u128)>,
}

fn seconds(name: &str, default: u64) -> Duration {
    Duration::from_secs(
        std::env::var(name)
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(default),
    )
}

/// Every feature (or the `only` ones) on one PDF.
pub(super) fn run_pdf(entry: &Entry, only: &[String]) -> Report {
    let (per_feature, budget) = (seconds("PDF_FEATURE_SECS", 240), seconds("PDF_BUDGET_SECS", 1500));
    let started = Instant::now();
    let wanted = |name: &str| only.is_empty() || only.iter().any(|only| only == name);
    let opened = Ctx::open(entry);
    let mut results = Vec::new();
    let ctx = match opened {
        Ok(ctx) => Arc::new(ctx),
        Err(why) => {
            for (name, _) in FEATURES.iter().filter(|(name, _)| wanted(name)) {
                let outcome = if *name == "open" {
                    fail(why.clone())
                } else {
                    skip("the PDF did not open")
                };
                results.push((*name, outcome, 0));
            }
            return Report {
                entry: entry.clone(),
                pages: 0,
                results,
            };
        }
    };
    for (name, check) in FEATURES.iter().filter(|(name, _)| wanted(name)) {
        let left = budget.saturating_sub(started.elapsed());
        let (outcome, ms) = if left.is_zero() {
            (
                fail(format!(
                    "not run: the {} s budget for this PDF was used up",
                    budget.as_secs()
                )),
                0,
            )
        } else {
            run_feature(&ctx, name, *check, per_feature.min(left))
        };
        println!("  {} {name}: {} ({ms} ms)", entry.id, outcome.verdict.word());
        results.push((*name, outcome, ms));
    }
    Report {
        entry: entry.clone(),
        pages: ctx.pages(),
        results,
    }
}

fn escape(text: &str) -> String {
    text.replace('\n', " ")
}

/// The JSON of one PDF: `{pdf, kind, layout, pages, results: {feature: {result, detail, ms}}}`.
pub(super) fn json_of(report: &Report) -> serde_json::Value {
    let results: serde_json::Map<String, serde_json::Value> = report
        .results
        .iter()
        .map(|(name, outcome, ms)| {
            (
                (*name).to_owned(),
                serde_json::json!({"result": outcome.verdict.word(), "detail": escape(&outcome.detail), "ms": ms}),
            )
        })
        .collect();
    serde_json::json!({
        "pdf": report.entry.id,
        "kind": report.entry.kind,
        "layout": report.entry.layout,
        "pages": report.pages,
        "results": results,
    })
}

/// The table, PDF by feature, then every failure's detail, then the counts by kind.
pub(super) fn table(reports: &[Report]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let width = reports.iter().map(|r| r.entry.id.len()).max().unwrap_or(3).max(3);
    let _ = write!(out, "{:width$} ", "pdf");
    for (name, _) in FEATURES {
        let _ = write!(out, "{name:>7} ");
    }
    out.push('\n');
    for report in reports {
        let _ = write!(out, "{:width$} ", report.entry.id);
        for (name, _) in FEATURES {
            let cell = report
                .results
                .iter()
                .find(|(done, ..)| *done == name)
                .map_or("-", |(_, outcome, _)| match outcome.verdict {
                    Verdict::Pass => "pass",
                    Verdict::Fail => "FAIL",
                    Verdict::Skip => "skip",
                });
            let _ = write!(out, "{cell:>7} ");
        }
        out.push('\n');
    }
    out.push('\n');
    for report in reports {
        for (name, outcome, ms) in &report.results {
            if outcome.verdict != Verdict::Pass {
                let _ = writeln!(
                    out,
                    "{} {} {name} ({ms} ms): {}",
                    report.entry.id,
                    outcome.verdict.word(),
                    escape(&outcome.detail)
                );
            }
        }
    }
    let mut kinds: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    for report in reports {
        for (_, outcome, _) in &report.results {
            let counts = kinds.entry(report.entry.kind.as_str()).or_default();
            counts[match outcome.verdict {
                Verdict::Pass => 0,
                Verdict::Fail => 1,
                Verdict::Skip => 2,
            }] += 1;
        }
    }
    out.push('\n');
    let mut all = [0; 3];
    for (kind, counts) in &kinds {
        let _ = writeln!(
            out,
            "{kind}: {} pass, {} fail, {} skip",
            counts[0], counts[1], counts[2]
        );
        for n in 0..3 {
            all[n] += counts[n];
        }
    }
    let _ = writeln!(out, "all: {} pass, {} fail, {} skip", all[0], all[1], all[2]);
    out
}

fn list(name: &str) -> Vec<String> {
    std::env::var(name)
        .map(|text| {
            text.split(',')
                .map(|part| part.trim().to_owned())
                .filter(|part| !part.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// The PDFs of a manifest the environment's filters keep: `PDF_ONLY` by id, `PDF_KIND` by kind.
pub(super) fn chosen(entries: Vec<Entry>) -> Vec<Entry> {
    let (only, kind) = (list("PDF_ONLY"), std::env::var("PDF_KIND").unwrap_or_default());
    entries
        .into_iter()
        .filter(|entry| only.is_empty() || only.contains(&entry.id))
        .filter(|entry| kind.is_empty() || entry.kind == kind)
        .collect()
}

/// Run the checks over `entries`, print the table and write one JSON per PDF to `results`.
pub(super) fn run_all(entries: &[Entry], results: &Path) -> Vec<Report> {
    let only = list("PDF_FEATURES");
    let _ = std::fs::create_dir_all(results);
    let mut reports = Vec::new();
    for entry in entries {
        let started = Instant::now();
        let report = run_pdf(entry, &only);
        let json = serde_json::to_string_pretty(&json_of(&report)).unwrap_or_default();
        if let Err(error) = std::fs::write(results.join(format!("{}.json", entry.id)), json) {
            println!("could not write the result of {}: {error}", entry.id);
        }
        println!("{} done in {:.0} s", entry.id, started.elapsed().as_secs_f64());
        reports.push(report);
    }
    println!("\n{}", table(&reports));
    reports
}

/// Every feature on every PDF of the manifest in `PDF_CORPUS` (see the module's docs). It prints the table and writes
/// the JSONs; it does not fail on a failing feature, which is a finding, not a broken runner.
#[test]
#[ignore]
fn every_feature_on_every_pdf_of_the_corpus() {
    let Ok(folder) = std::env::var("PDF_CORPUS") else {
        println!("PDF_CORPUS is not set: nothing to run");
        return;
    };
    let entries = chosen(read_manifest(Path::new(&folder)).expect("the manifest reads"));
    assert!(!entries.is_empty(), "no PDF of the manifest is chosen");
    let results = std::env::var("PDF_RESULTS")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("pdf-corpus-results"));
    run_all(&entries, &results);
    println!("results in {}", results.display());
}

mod smoke_tests;
