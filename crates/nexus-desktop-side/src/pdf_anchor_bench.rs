//! Prototype measurement, not for merging: how often a passage note finds its passage again.
//!
//! - Zoom and layout: every passage found, its first and last glyph's centres placed on the canvas by `Layout` at
//!   several zooms in a column and a book, located back, and the glyph under them compared with the one at 100%.
//! - Reopening: the same file read again by a fresh engine.
//! - Another copy: anchors made on one PDF found in another (a new version, a Word export, a reflowed export), each
//!   checked against an oracle: the exact quote's one place, or the best near match over the whole text.
//! - A negative control: anchors from one paper looked for in an unrelated one (each found is a false match).
//!
//! `NOTES_BENCH='same:book.pdf;pair:a.pdf>b.pdf;...' NOTES_SAMPLES=300 cargo test -p nexus-desktop-side --
//! pdf_anchor::bench --ignored --nocapture`

use std::sync::Arc;
use std::time::Instant;

use super::*;
use crate::pdf_engine::{Done, Engine, PageText};
use crate::pdf_find::PageIndex;
use crate::pdf_layout::Layout;

struct Read {
    indexes: Vec<Arc<PageIndex>>,
    texts: Vec<Arc<PageText>>,
    sizes: Vec<(f32, f32)>,
    ms: f64,
}

fn read(path: &str, with_text: bool) -> Read {
    let started = Instant::now();
    let bytes = std::fs::read(path).expect("the PDF reads");
    let (mut engine, opened, mut answered) = Engine::open(Arc::new(bytes)).expect("opens");
    let pages = opened.sizes.len();
    engine.index(0);
    if with_text {
        for page in 0..pages {
            engine.text(page);
        }
    }
    let mut indexes: Vec<Option<Arc<PageIndex>>> = vec![None; pages];
    let mut texts: Vec<Option<Arc<PageText>>> = vec![None; pages];
    let wanted = if with_text { 2 * pages } else { pages };
    let mut got = 0;
    while got < wanted {
        match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
            Done::Indexed(page, index) => {
                indexes[page] = Some(index);
                got += 1;
            }
            Done::Text(page, text) => {
                texts[page] = Some(text);
                got += 1;
            }
            _ => {}
        }
    }
    Read {
        indexes: indexes.into_iter().map(Option::unwrap_or_default).collect(),
        texts: texts.into_iter().map(Option::unwrap_or_default).collect(),
        sizes: opened.sizes,
        ms: started.elapsed().as_secs_f64() * 1000.,
    }
}

fn doc_of(read: &Read) -> DocText {
    DocText::new(read.indexes.iter().map(|index| Some(index.folded())))
}

/// xorshift64*: the same samples on every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// `count` passages of 3 to 30 words, each starting at a word on a random page with text, as global byte ranges.
fn sample(doc: &DocText, count: usize, seed: u64) -> Vec<Range<usize>> {
    let mut random = Random(seed);
    let text = doc.text.as_bytes();
    let pages: Vec<usize> = (1..=doc.pages()).filter(|page| doc.page(*page).len() > 200).collect();
    let mut out = Vec::new();
    while out.len() < count && !pages.is_empty() {
        let page = pages[random.below(pages.len())];
        let start = doc.starts[page - 1] + random.below(doc.page(page).len());
        // To the next word's start.
        let Some(space) = text[start..].iter().position(|b| *b == b' ') else {
            continue;
        };
        let start = start + space + 1;
        let words = 3 + random.below(28);
        let mut end = start;
        let mut seen = 0;
        while end < text.len() && seen < words {
            end += 1;
            if text.get(end) == Some(&b' ') {
                seen += 1;
            }
        }
        if end > start + 8 && doc.text.is_char_boundary(start) && doc.text.is_char_boundary(end) {
            out.push(start..end);
        }
    }
    out
}

fn anchor_at(doc: &DocText, range: &Range<usize>) -> TextAnchor {
    doc.anchor(doc.place(range.start), doc.place_end(range.end))
        .expect("an anchor")
}

fn global(doc: &DocText, located: &Located) -> Range<usize> {
    let start = doc.at(located.start.0, located.start.1).unwrap();
    let end = doc.at(located.end.0, located.end.1).unwrap();
    start..end
}

#[derive(Default, Debug)]
struct Tally {
    samples: usize,
    position: usize,
    quote: usize,
    near: usize,
    orphan: usize,
    /// Against the oracle.
    right: usize,
    wrong: usize,
    missed: usize,
    false_match: usize,
    no_oracle: usize,
    ms: f64,
}

impl Tally {
    fn row(&self, name: &str) -> String {
        let pct = |n: usize, of: usize| 100. * n as f64 / of.max(1) as f64;
        let found = self.position + self.quote + self.near;
        let checked = self.samples - self.no_oracle;
        format!(
            "| {name} | {} | {:.1}% | {} / {} / {} | {} | {:.1}% of {checked} ({} wrong, {} false, {} missed) | {:.2} ms |",
            self.samples,
            pct(found, self.samples),
            self.position,
            self.quote,
            self.near,
            self.orphan,
            pct(self.right, checked),
            self.wrong,
            self.false_match,
            self.missed,
            self.ms / self.samples.max(1) as f64,
        )
    }
}

/// Anchors made on `from` found in `to`, each checked against the oracle.
fn across(from: &DocText, to: &DocText, samples: &[Range<usize>], oracle_most: usize, show: usize) -> Tally {
    let mut tally = Tally {
        samples: samples.len(),
        ..Tally::default()
    };
    let mut oracles = 0;
    let mut shown = 0;
    for range in samples {
        let anchor = anchor_at(from, range);
        let started = Instant::now();
        let located = locate(&anchor, to);
        tally.ms += started.elapsed().as_secs_f64() * 1000.;
        match located.map(|located| located.found) {
            Some(Found::Position) => tally.position += 1,
            Some(Found::Quote) => tally.quote += 1,
            Some(Found::Near { .. }) => tally.near += 1,
            None => tally.orphan += 1,
        }
        let exact = anchor.quote.exact.as_str();
        let places: Vec<usize> = to.text.match_indices(exact).map(|(at, _)| at).take(50).collect();
        let found = located.as_ref().map(|located| global(to, located));
        // Right, wrong (found elsewhere, or found where the oracle says nothing is), missed (the oracle finds it, we
        // don't), or not checked (no exact copy, past the oracle's budget or too long for it).
        #[derive(PartialEq)]
        enum Verdict {
            Right,
            Wrong,
            False,
            Missed,
            Unchecked,
        }
        let verdict = if !places.is_empty() {
            match &found {
                Some(found) if places.contains(&found.start) && found.len() == exact.len() => Verdict::Right,
                Some(_) => Verdict::Wrong,
                None => Verdict::Missed,
            }
        } else if exact.len() <= LONG && oracles < oracle_most {
            oracles += 1;
            let most = most_errors(exact.len());
            let oracle = (most > 0)
                .then(|| semi_global(exact.as_bytes(), to.text.as_bytes(), most))
                .flatten();
            match (&found, oracle) {
                (Some(found), Some((start, _, _))) if found.start.abs_diff(start) <= most.max(2) => Verdict::Right,
                (Some(_), Some(_)) => Verdict::Wrong,
                (Some(_), None) => Verdict::False,
                (None, Some(_)) => Verdict::Missed,
                (None, None) => Verdict::Right,
            }
        } else {
            Verdict::Unchecked
        };
        match verdict {
            Verdict::Right => tally.right += 1,
            Verdict::Wrong => tally.wrong += 1,
            Verdict::False => tally.false_match += 1,
            Verdict::Missed => tally.missed += 1,
            Verdict::Unchecked => tally.no_oracle += 1,
        }
        if matches!(verdict, Verdict::Wrong | Verdict::False) && shown < show {
            shown += 1;
            let got = found.map(|found| to.text[found].to_owned()).unwrap_or_default();
            println!("    wrong: {exact:?}\n      got: {got:?}");
        }
    }
    tally
}

/// The share of passages whose end glyphs land on the same glyph at every zoom and layout as at 100% in a column.
fn layouts(read: &Read, doc: &DocText, samples: &[Range<usize>]) -> (usize, usize) {
    let configs: [(bool, f32, f32); 7] = [
        (false, 1., 800.),
        (false, 0.5, 600.),
        (false, 1.75, 1400.),
        (false, 4., 3000.),
        (false, 8., 6000.),
        (true, 0.75, 1200.),
        (true, 1.5, 2400.),
    ];
    let layouts: Vec<Layout> = configs
        .iter()
        .map(|(book, scale, width)| Layout::new(&read.sizes, *scale, *book, *width).below(36.))
        .collect();
    let (mut same, mut checks) = (0, 0);
    for range in samples {
        let anchor = anchor_at(doc, range);
        let Some(located) = locate(&anchor, doc) else {
            continue;
        };
        for (page, bytes) in doc.pages_of(&located) {
            let n = page - 1;
            let Some((first, last)) = read.indexes[n].glyphs_in(bytes) else {
                continue;
            };
            let glyphs = &read.texts[n].glyphs;
            for glyph in [first, last] {
                let Some(found) = glyphs.get(glyph) else {
                    continue;
                };
                let [l, t, r, b] = found.rect;
                let (cx, cy) = ((l + r) / 2., (t + b) / 2.);
                let under: Vec<Option<(usize, Option<usize>)>> = layouts
                    .iter()
                    .map(|layout| {
                        let (x, y) = layout.place(n, cx, cy);
                        let (back, px, py) = layout.locate(x, y);
                        Some((back, crate::reader::glyph_at(glyphs, px, py)))
                    })
                    .collect();
                checks += 1;
                if under.iter().all(|one| one == &under[0]) && under[0] == Some((n, under[0].unwrap().1)) {
                    same += 1;
                }
            }
        }
    }
    (same, checks)
}

#[test]
#[ignore]
fn bench() {
    let Ok(plan) = std::env::var("NOTES_BENCH") else {
        return;
    };
    let count: usize = std::env::var("NOTES_SAMPLES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(300);
    let name = |path: &str| {
        path.rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".pdf")
            .to_owned()
    };
    println!("| Case | Passages | Found | Position / quote / near | Orphans | Right (oracle) | Time each |");
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for case in plan.split(';').filter(|case| !case.is_empty()) {
        let (kind, files) = case.split_once(':').expect("kind:files");
        let started = Instant::now();
        match kind {
            "same" => {
                let first = read(files, true);
                let doc = doc_of(&first);
                let samples = sample(&doc, count, 7);
                println!(
                    "  {} read in {:.0} ms, {} pages, {} bytes of text",
                    name(files),
                    first.ms,
                    doc.pages(),
                    doc.text.len()
                );
                let (same, checks) = layouts(&first, &doc, &samples);
                println!(
                    "| {} zoom and layout (7 layouts, 0.5x to 8x, column and book) | {} glyphs | {:.1}% same glyph | | | | |",
                    name(files),
                    checks,
                    100. * same as f64 / checks.max(1) as f64
                );
                let again = read(files, false);
                let tally = across(&doc, &doc_of(&again), &samples, count, 3);
                println!("{}", tally.row(&format!("{} reopened", name(files))));
            }
            "pair" => {
                let (a, b) = files.split_once('>').expect("a>b");
                let (from, to) = (doc_of(&read(a, false)), doc_of(&read(b, false)));
                if !to.has_text() {
                    println!(
                        "| {} to {} | {count} | 0% (no text: a scan) | | {count} | | |",
                        name(a),
                        name(b)
                    );
                    println!("    ({:.0} s)", started.elapsed().as_secs_f64());
                    continue;
                }
                let samples = sample(&from, count, 11);
                let tally = across(&from, &to, &samples, 60, 4);
                println!("{}", tally.row(&format!("{} to {}", name(a), name(b))));
                println!("    {tally:?}");
            }
            other => panic!("unknown case {other}"),
        }
        println!("    ({:.0} s)", started.elapsed().as_secs_f64());
    }
}
