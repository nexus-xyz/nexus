//! Notes come back where they were: kept through the store (`pdf_notes.rs`), they reload in the same place after any
//! zoom, layout or page theme, after reopening, and after the file is renamed or moved; a passage is found again
//! (`pdf_anchor.rs`) on a changed copy of the same text at least as often as the design measured on real PDFs
//! (`apps/desktop/docs/sticky-notes.md`); and a notes file that is damaged, cut short, from another version or missing
//! never stops the PDF from opening. Every PDF here is generated.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window, WindowAppearance, div};
use serde_json::{Value, json};

use super::{Body, FileView, FileViewState, ReadMode, State};
use crate::palette::Palette;
use crate::paths::IsolatedAppSettings;
use crate::pdf_anchor::{DocText, Found, Located, TextAnchor, locate, most_errors};
use crate::pdf_engine::{Done, Engine, PageText};
use crate::pdf_find::{PageIndex, fold};
use crate::pdf_layout::{Layout, Zoom};
use crate::pdf_notes::{
    self, Card, DeskSpot, Hue, Ink, Kind, MOST_NOTES, MOST_POINTS, MOST_TEXT, Note, NoteId, Notes, PagePoint, Passage,
    id_of, key_of,
};
use crate::pdf_theme::Theme;

// Generated text.

/// xorshift64*: the same text and the same passages on every run.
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

/// The common words of the text, the commonest more than once.
const WORDS: &str = "\
     the the the of of a a and to in is we that for with by as on this each its from at be are an which it not can \
     model network loss function gradient descent layer layers input output weights bias training data examples \
     error mean variance normal distribution likelihood parameters hidden units activation linear regression \
     classification probability estimate update step learning rate batch stochastic convolution kernel filter image \
     pixels sequence attention token encoder decoder residual connection normalization dropout overfitting test set \
     validation generalization capacity depth width approximation theorem proof follows shows figure equation \
     section chapter result results small large deep shallow simple complex first second final many few every some \
     more less better worse fit fits predicts minimizes computes describes assume consider define measure choose \
     train observe notice recall variable vector matrix scalar space dimension noise signal sample samples prior \
     posterior inference objective optimum minimum surface landscape curvature momentum schedule epoch iteration \
     convergence regularization";

/// Hyphenated words: one broken at a line's end at its hyphen reads back without it ("state-ofthe-art"), as in a real
/// reflow.
const COMPOUNDS: &[&str] = &[
    "state-of-the-art",
    "least-squares",
    "well-known",
    "real-valued",
    "zero-mean",
    "second-order",
    "high-dimensional",
    "piecewise-linear",
    "cross-entropy",
    "mini-batch",
    "closed-form",
    "fine-tuned",
];

/// Syllables of the made-up words.
const SYLLABLES: [&str; 20] = [
    "ka", "lo", "ri", "ten", "mu", "sa", "vor", "pe", "di", "nal", "qua", "bi", "tro", "fen", "ul", "ze", "mon", "gar",
    "ix", "po",
];

/// A word of a text: half the time one of `WORDS`, which a text repeats as real text repeats its common words; now and
/// then a compound; else one of 3,000 made-up words of three syllables, each rare, as most of a real text's words are.
fn word(random: &mut Random) -> String {
    match random.below(20) {
        0 => COMPOUNDS[random.below(COMPOUNDS.len())].to_owned(),
        1..=10 => {
            let common: Vec<&str> = WORDS.split_whitespace().collect();
            common[random.below(common.len())].to_owned()
        }
        _ => {
            let n = random.below(3_000);
            [n % 20, n / 20 % 20, n / 400].map(|s| SYLLABLES[s]).concat()
        }
    }
}

/// `paragraphs` paragraphs of a technical text, each 3 to 6 sentences of 8 to 22 words.
fn text(paragraphs: usize, seed: u64) -> Vec<Vec<String>> {
    let mut random = Random(seed);
    (0..paragraphs)
        .map(|_| {
            let mut words = Vec::new();
            for _ in 0..3 + random.below(4) {
                let count = 8 + random.below(15);
                for n in 0..count {
                    let mut word = word(&mut random);
                    if n == 0 {
                        word = word[..1].to_uppercase() + &word[1..];
                    }
                    if n + 1 == count {
                        word.push('.');
                    } else if random.below(12) == 0 {
                        word.push(',');
                    }
                    words.push(word);
                }
            }
            words
        })
        .collect()
}

/// How a text is typeset: its font size, how many lines down the page it starts, a running head over each page, and
/// the trailer's file identifier.
struct Setting {
    size: f32,
    down: usize,
    head: bool,
    id: Option<String>,
}

const ELEVEN: Setting = Setting {
    size: 11.,
    down: 0,
    head: false,
    id: None,
};

/// A PDF of a text, and its words in reading order.
struct Fixture {
    bytes: Vec<u8>,
    words: Vec<String>,
}

/// `paragraphs` typeset as `setting` says, in Helvetica on Letter pages: each paragraph from a new line, broken to fit
/// the width; a long word that does not fit is hyphenated (a compound at one of its hyphens), never on a page's last
/// line, as typesetters keep a word whole over a page break.
fn typeset(paragraphs: &[Vec<String>], setting: &Setting) -> Fixture {
    let leading = 1.2 * setting.size;
    let width = (468. / (0.55 * setting.size)) as usize;
    let per_page = ((720. - 72.) / leading) as usize - setting.down;
    let mut pages: Vec<Vec<String>> = Vec::new();
    let mut page: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut end_line = |line: &mut String, page: &mut Vec<String>| {
        page.push(std::mem::take(line));
        if page.len() == per_page {
            pages.push(std::mem::take(page));
        }
    };
    for paragraph in paragraphs {
        for word in paragraph {
            let room = width.saturating_sub(line.len() + usize::from(!line.is_empty()));
            if word.len() <= room {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
                continue;
            }
            let last_line = page.len() + 1 == per_page;
            let cut = match word[..room.min(word.len())].rfind('-') {
                Some(hyphen) => Some((hyphen + 1, "")),
                None if !word.contains('-') && word.len() >= 8 && room >= 5 => {
                    Some(((room - 1).min(word.len() - 3), "-"))
                }
                None => None,
            };
            if let Some((cut, hyphen)) = cut.filter(|(cut, _)| *cut >= 3 && !last_line && !line.is_empty()) {
                line.push(' ');
                line.push_str(&word[..cut]);
                line.push_str(hyphen);
                end_line(&mut line, &mut page);
                line.push_str(&word[cut..]);
                continue;
            }
            if !line.is_empty() {
                end_line(&mut line, &mut page);
            }
            line.push_str(word);
        }
        end_line(&mut line, &mut page);
    }
    if !page.is_empty() {
        pages.push(page);
    }
    let escaped = |line: &str| line.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
    let streams: Vec<String> = pages
        .iter()
        .enumerate()
        .map(|(n, lines)| {
            let head = match setting.head {
                true => format!("BT /F1 9 Tf 72 750 Td (Preprint, revised copy, p {}) Tj ET ", n + 1),
                false => String::new(),
            };
            let top = 720. - setting.down as f32 * leading;
            let body: Vec<String> = lines.iter().map(|line| format!("({}) Tj", escaped(line))).collect();
            format!(
                "{head}BT /F1 {} Tf {leading} TL 72 {top} Td {} ET",
                setting.size,
                body.join(" T* ")
            )
        })
        .collect();
    let streams: Vec<&str> = streams.iter().map(String::as_str).collect();
    let trailer = setting.id.as_ref().map(|id| format!("/ID [{id}]")).unwrap_or_default();
    Fixture {
        bytes: crate::pdf::tests::pdf_described(&streams, "", &trailer),
        words: paragraphs.concat(),
    }
}

// Reading a PDF as the reader does.

/// A PDF as the reader reads it: each page's find index (the text passages anchor to), and with `with_text` each
/// page's glyphs and their boxes in points.
struct Read {
    indexes: Vec<Arc<PageIndex>>,
    texts: Vec<Arc<PageText>>,
    sizes: Vec<(f32, f32)>,
}

impl Read {
    fn of(bytes: &[u8], with_text: bool) -> Self {
        let (mut engine, opened, mut answered) = Engine::open(Arc::new(bytes.to_vec())).expect("the PDF opens");
        let pages = opened.sizes.len();
        engine.index(0);
        if with_text {
            for page in 0..pages {
                engine.text(page);
            }
        }
        let mut indexes = vec![None; pages];
        let mut texts = vec![None; pages];
        while indexes.iter().any(Option::is_none) || (with_text && texts.iter().any(Option::is_none)) {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Indexed(page, index) => indexes[page] = Some(index),
                Done::Text(page, text) => texts[page] = Some(text),
                Done::Page(..) | Done::Tile(..) | Done::Skipped(..) => {}
            }
        }
        Self {
            indexes: indexes.into_iter().map(Option::unwrap_or_default).collect(),
            texts: texts.into_iter().map(Option::unwrap_or_default).collect(),
            sizes: opened.sizes,
        }
    }

    fn doc(&self) -> DocText {
        DocText::new(self.indexes.iter().map(|index| Some(index.folded())))
    }

    /// The document's text as `DocText` joins it, and where each page (from 1) starts in it.
    fn joined(&self) -> (String, Vec<usize>) {
        let mut text = String::new();
        let mut starts = Vec::new();
        for (n, index) in self.indexes.iter().enumerate() {
            if n > 0 {
                text.push(' ');
            }
            starts.push(text.len());
            text.push_str(index.folded());
        }
        (text, starts)
    }

    /// The lines a passage found covers, each with its page (from 1), in points from the page's top left.
    fn lines(&self, doc: &DocText, located: &Located) -> Vec<(usize, [f32; 4])> {
        doc.pages_of(located)
            .into_iter()
            .flat_map(|(page, bytes)| {
                let (first, last) = self.indexes[page - 1].glyphs_in(bytes).expect("glyphs");
                crate::reader::line_boxes(&self.texts[page - 1].glyphs, first, last)
                    .into_iter()
                    .map(move |line| (page, line))
            })
            .collect()
    }
}

/// Where each of `words` is in `text`, the document's folded text: each word in turn, a running head between them left
/// out. A compound broken at one of its hyphens reads back without it.
fn word_places(text: &str, words: &[String]) -> Vec<Range<usize>> {
    let bare = |word: &str| word.replace('-', "");
    let mut places = Vec::with_capacity(words.len());
    let mut at = 0;
    for token in text.split(' ') {
        if let Some(word) = words.get(places.len())
            && (token == fold(word) || bare(token) == bare(&fold(word)))
        {
            places.push(at..at + token.len());
        }
        at += token.len() + 1;
    }
    assert_eq!(places.len(), words.len(), "every word reads back in order");
    places
}

/// The page (from 1) and byte on it of byte `at` of the document's text; `end` for a passage's end, on its last page.
fn place(starts: &[usize], at: usize, end: bool) -> (usize, usize) {
    let before = at - usize::from(end);
    let page = starts.partition_point(|start| *start <= before).max(1);
    (page, at - starts[page - 1])
}

fn global(starts: &[usize], located: &Located) -> Range<usize> {
    starts[located.start.0 - 1] + located.start.1..starts[located.end.0 - 1] + located.end.1
}

// Passages found again on another copy.

/// How the passages marked on one copy were found on another.
#[derive(Debug, Default)]
struct Tally {
    samples: usize,
    position: usize,
    quote: usize,
    near: usize,
    orphans: usize,
    /// Against where their words are in the copy: found there (within the bytes a near match may change), found
    /// elsewhere, and not checked (the copy split the passage's words apart).
    right: usize,
    wrong: usize,
    unchecked: usize,
}

impl Tally {
    fn found(&self) -> f64 {
        (self.position + self.quote + self.near) as f64 / self.samples as f64
    }

    /// Of the passages found and checked, the share found in the right place. The design's lowest on real PDFs: 99.2%.
    fn right(&self) -> f64 {
        self.right as f64 / (self.right + self.wrong).max(1) as f64
    }

    fn row(&self, case: &str) -> String {
        format!(
            "| {case} | {:.1}% | {} / {} / {} | {} | {} right, {} wrong, {} unchecked |",
            100. * self.found(),
            self.position,
            self.quote,
            self.near,
            self.orphans,
            self.right,
            self.wrong,
            self.unchecked
        )
    }
}

/// Mark `samples` passages of 3 to 30 words on `from` (at `from_path`), keep them through the store, open `to` at
/// `to_path` and find each one there. `moved` maps a word of `from` to the same word in `to` (None: changed or cut).
/// The notes `to` opened with come back too. Passages found in the wrong place are printed.
fn recover(
    from: &Fixture,
    from_path: &str,
    to: &Fixture,
    to_path: &str,
    moved: impl Fn(usize) -> Option<usize>,
    samples: usize,
    seed: u64,
) -> (Tally, Notes) {
    let (source, target) = (Read::of(&from.bytes, false), Read::of(&to.bytes, false));
    let (source_text, source_starts) = source.joined();
    let source_words = word_places(&source_text, &from.words);
    let (target_text, target_starts) = target.joined();
    let target_words = word_places(&target_text, &to.words);
    let (source_doc, target_doc) = (source.doc(), target.doc());

    let mut marked = Notes::new(key_of(&from.bytes));
    marked.id = id_of(&from.bytes);
    let mut expected = std::collections::HashMap::new();
    let mut random = Random(seed);
    let last = from.words.len();
    for _ in 0..samples {
        let first = random.below(last - 3);
        let end = (first + 3 + random.below(28)).min(last);
        let bytes = source_words[first].start..source_words[end - 1].end;
        let (start, stop) = (
            place(&source_starts, bytes.start, false),
            place(&source_starts, bytes.end, true),
        );
        let anchor = source_doc.anchor(start, stop).expect("an anchor");
        let note = Note::new(
            Kind::Passage(Passage {
                anchor,
                at: PagePoint::new(start.0, 72., 72.),
                text: source_text[bytes].to_owned(),
            }),
            Hue::Mint,
            None,
        );
        let there = match (moved(first), moved(end - 1)) {
            (Some(a), Some(b)) if b - a == end - 1 - first => Some(target_words[a].start..target_words[b].end),
            _ => None,
        };
        expected.insert(note.id.clone(), there);
        marked.add(note).expect("within the bounds");
    }
    pdf_notes::save(&marked, from_path);

    let opened = pdf_notes::load_with_id(&key_of(&to.bytes), id_of(&to.bytes).as_deref(), to_path);
    let mut tally = Tally::default();
    for note in opened.all() {
        let Kind::Passage(passage) = &note.kind else {
            panic!("a passage")
        };
        tally.samples += 1;
        let located = locate(&passage.anchor, &target_doc);
        match located.map(|located| located.found) {
            Some(Found::Position) => tally.position += 1,
            Some(Found::Quote) => tally.quote += 1,
            Some(Found::Near { .. }) => tally.near += 1,
            None => tally.orphans += 1,
        }
        let Some(there) = expected[&note.id].clone() else {
            tally.unchecked += 1;
            continue;
        };
        // Right: over the passage's words in the copy, but for the bytes a near match may change (a running head
        // between them may stand in for a word at one end).
        let slack = most_errors(passage.anchor.quote.exact.len()).max(2);
        let over = |found: &Range<usize>| found.end.min(there.end).saturating_sub(found.start.max(there.start));
        match located.map(|located| global(&target_starts, &located)) {
            Some(found)
                if found.start + slack >= there.start
                    && found.end <= there.end + slack
                    && over(&found) + slack >= passage.anchor.quote.exact.len() =>
            {
                tally.right += 1
            }
            Some(found) => {
                tally.wrong += 1;
                println!(
                    "  wrong: {:?}\n    found: {:?}\n    there: {:?}",
                    passage.anchor.quote.exact, &target_text[found], &target_text[there]
                );
            }
            None => {}
        }
    }
    (tally, opened)
}

/// Paragraphs of the text the copies below are copies of: about 7 pages at 11 pt.
const PARAGRAPHS: usize = 60;
/// The same for the cases where most passages are near matches or found nowhere: each is searched for by edit distance
/// over many places, slow in a debug build, so a shorter text (about 2 pages) and fewer passages.
const SHORT: usize = 20;

/// The text every copy below is a changed copy of, `paragraphs` long, as typeset at 11 pt, with an identifier of its
/// own for `case`: each case keeps its notes under a key of its own, even in a shared settings folder.
fn original(paragraphs: usize, case: &str) -> (Vec<Vec<String>>, Fixture) {
    let hash = case.bytes().fold(0xCBF2_9CE4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01B3)
    });
    let setting = Setting {
        id: Some(id(&format!("{hash:016X}{:016X}", !hash), "00")),
        ..ELEVEN
    };
    let paragraphs = text(paragraphs, 7);
    let original = typeset(&paragraphs, &setting);
    (paragraphs, original)
}

/// `samples` passages of `original` found on `copy` (opened at the same path, so carried there), as a row of the
/// table.
fn found_on(
    original: &Fixture,
    copy: &Fixture,
    moved: impl Fn(usize) -> Option<usize>,
    samples: usize,
    case: &str,
) -> Tally {
    let path = format!("/papers/{case}.pdf");
    let (tally, notes) = recover(original, &path, copy, &path, moved, samples, 1);
    assert!(notes.carried, "carried by the path");
    println!("{}", tally.row(case));
    tally
}

#[test]
fn passages_on_a_reopened_pdf_are_all_found_where_they_were() {
    let _settings = IsolatedAppSettings::new();
    let (_, original) = original(PARAGRAPHS, "reopened");
    let path = "/papers/reopened.pdf";
    let (tally, notes) = recover(&original, path, &original, path, Some, 300, 1);
    println!("{}", tally.row("reopened"));
    assert!(!notes.carried);
    assert_eq!((tally.position, tally.right), (300, 300), "{tally:?}");
}

#[test]
fn passages_are_found_again_when_the_same_text_is_set_at_another_size() {
    // Every line and page moved, compounds broken at other hyphens. Measured on a word-processor export at 11 and 14
    // pt: 99.7%.
    let _settings = IsolatedAppSettings::new();
    let (paragraphs, original) = original(PARAGRAPHS, "larger");
    let larger = typeset(&paragraphs, &Setting { size: 14., ..ELEVEN });
    let tally = found_on(&original, &larger, Some, 300, "11 pt to 14 pt");
    assert!(tally.found() >= 0.997 && tally.right() >= 0.992, "{tally:?}");
}

#[test]
fn passages_are_found_again_when_every_line_moves_down_the_page_under_a_running_head() {
    // The head now sits inside passages over a page break. Measured on a paper retypeset for a conference: 94.3%.
    let _settings = IsolatedAppSettings::new();
    let (paragraphs, original) = original(PARAGRAPHS, "shifted");
    let setting = Setting {
        down: 3,
        head: true,
        ..ELEVEN
    };
    let tally = found_on(
        &original,
        &typeset(&paragraphs, &setting),
        Some,
        300,
        "lines moved down, a running head",
    );
    assert!(tally.found() >= 0.943 && tally.right() >= 0.992, "{tally:?}");
}

#[test]
fn passages_are_found_again_after_a_paragraph_is_inserted() {
    // Every passage after it moved on. Measured on a paper's later version: 94.3%.
    let _settings = IsolatedAppSettings::new();
    let (paragraphs, original) = original(PARAGRAPHS, "inserted");
    let (copy, inserted_at, inserted) = with_paragraph_inserted(&paragraphs);
    let moved = |word: usize| Some(if word < inserted_at { word } else { word + inserted });
    let tally = found_on(&original, &typeset(&copy, &ELEVEN), moved, 300, "a paragraph inserted");
    assert!(tally.found() >= 0.943 && tally.right() >= 0.992, "{tally:?}");
}

#[test]
fn passages_are_found_again_after_a_word_changes_in_every_other_sentence() {
    // Half the passages are near matches now. Measured on a paper's revised version: 82.3%.
    let _settings = IsolatedAppSettings::new();
    let (paragraphs, original) = original(SHORT, "revised");
    let revised = typeset(&revise(&paragraphs, 5), &ELEVEN);
    let tally = found_on(&original, &revised, Some, 150, "a word changed in every other sentence");
    assert!(tally.found() >= 0.823 && tally.right() >= 0.992, "{tally:?}");
}

#[test]
fn passages_are_not_found_in_an_unrelated_text() {
    // Anything found is wrong. Measured on two unrelated papers: 0.7%.
    let _settings = IsolatedAppSettings::new();
    let (_, original) = original(SHORT, "unrelated");
    let unrelated = typeset(&text(SHORT, 99), &ELEVEN);
    let (tally, _) = recover(
        &original,
        "/papers/unrelated.pdf",
        &unrelated,
        "/papers/unrelated.pdf",
        |_| None,
        100,
        6,
    );
    println!("{}", tally.row("an unrelated text"));
    assert!(tally.found() <= 0.007, "{tally:?}");
}

/// `paragraphs` with a new paragraph halfway: the copy, the first word after it, and its length in words.
fn with_paragraph_inserted(paragraphs: &[Vec<String>]) -> (Vec<Vec<String>>, usize, usize) {
    let half = paragraphs.len() / 2;
    let new = text(1, 42).remove(0);
    let at = paragraphs[..half].iter().map(Vec::len).sum();
    let count = new.len();
    let mut copy = paragraphs.to_vec();
    copy.insert(half, new);
    (copy, at, count)
}

/// `paragraphs` with one word in every other sentence changed to another.
fn revise(paragraphs: &[Vec<String>], seed: u64) -> Vec<Vec<String>> {
    let mut random = Random(seed);
    let mut sentence = 0;
    paragraphs
        .iter()
        .map(|paragraph| {
            let mut words = paragraph.clone();
            let mut start = 0;
            for end in (0..words.len())
                .filter(|n| words[*n].ends_with('.'))
                .collect::<Vec<_>>()
            {
                sentence += 1;
                if sentence % 2 == 0 && end > start + 1 {
                    // A word inside the sentence, not its first or last.
                    let at = start + 1 + random.below(end - start - 1);
                    let comma = if words[at].ends_with(',') { "," } else { "" };
                    words[at] = format!("{}{comma}", word(&mut random));
                }
                start = end + 1;
            }
            words
        })
        .collect()
}

#[test]
fn a_passages_glyphs_are_the_same_glyphs_at_every_zoom_layout_and_page_theme() {
    let fixture = typeset(&text(12, 11), &ELEVEN);
    let read = Read::of(&fixture.bytes, true);
    let doc = read.doc();
    let (text, starts) = read.joined();
    let words = word_places(&text, &fixture.words);
    // Continuous at 50% to 800%, and book spreads, as the canvas lays pages out.
    let layouts: Vec<Layout> = [
        (false, 0.5, 600.),
        (false, 1., 800.),
        (false, 1.75, 1400.),
        (false, 4., 3000.),
        (false, 8., 6000.),
        (true, 0.75, 1200.),
        (true, 1.5, 2400.),
    ]
    .into_iter()
    .map(|(book, scale, width)| Layout::new(&read.sizes, scale, book, width).below(36.))
    .collect();
    let mut random = Random(17);
    let (mut same, mut checked) = (0, 0);
    for _ in 0..100 {
        let first = random.below(words.len() - 3);
        let end = (first + 3 + random.below(28)).min(words.len());
        let anchor = doc
            .anchor(
                place(&starts, words[first].start, false),
                place(&starts, words[end - 1].end, true),
            )
            .expect("an anchor");
        let located = locate(&anchor, &doc).expect("found");
        for (page, bytes) in doc.pages_of(&located) {
            let n = page - 1;
            let (a, b) = read.indexes[n].glyphs_in(bytes).expect("glyphs");
            let glyphs = &read.texts[n].glyphs;
            for glyph in [a, b] {
                let [left, top, right, bottom] = glyphs[glyph].rect;
                let centre = ((left + right) / 2., (top + bottom) / 2.);
                for layout in &layouts {
                    let (x, y) = layout.place(n, centre.0, centre.1);
                    let (back, x, y) = layout.locate(x, y);
                    checked += 1;
                    same += usize::from(back == n && crate::reader::glyph_at(glyphs, x, y) == Some(glyph));
                }
            }
        }
    }
    assert_eq!(same, checked, "the same glyph in every layout");
    assert!(checked > 1000);

    // One page at a time: each page drawn at its own scale, the same in every theme.
    let bytes = Arc::new(fixture.bytes.clone());
    for page in [1, 2] {
        let drawn: Vec<(usize, f32, f32)> = Theme::ALL
            .into_iter()
            .map(|theme| {
                let drawn = crate::pdf::draw_pages(bytes.clone(), page, 1, 500., 2., theme).expect("drawn");
                let sheet = &drawn.sheets[0];
                (sheet.page, sheet.left, sheet.scale)
            })
            .collect();
        assert!(drawn.iter().all(|one| *one == drawn[0]), "{drawn:?}");
        let (sheet_page, left, scale) = drawn[0];
        assert_eq!(sheet_page, page);
        let glyphs = &read.texts[page - 1].glyphs;
        for (n, glyph) in glyphs.iter().enumerate().step_by(7) {
            let [l, t, r, b] = glyph.rect;
            let (x, y) = (left + (l + r) / 2. * scale, (t + b) / 2. * scale);
            assert_eq!(crate::reader::glyph_at(glyphs, (x - left) / scale, y / scale), Some(n));
        }
    }
}

// Through the view.

struct Host;

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        cx.set_global(crate::pages::Theme(Palette::for_choice(
            crate::palette::ThemeChoice::Light,
            WindowAppearance::Light,
        )))
    });
}

fn pdf_of(view: &mut FileView) -> &mut super::PdfPages {
    match &mut view.state {
        State::Ready {
            body: Body::Pdf(pdf), ..
        } => pdf,
        _ => panic!("expected a PDF"),
    }
}

/// Open `path` in `dir` and draw it in a 640 px pane until its pages are laid out and its notes loaded.
fn open(
    host: &gpui_kit::Entity<Host>,
    dir: &Path,
    path: &str,
    cx: &mut gpui_kit::VisualTestContext,
) -> gpui_kit::Entity<FileView> {
    let place = crate::Place::Here(Ok(crate::code::SessionFolder {
        path: dir.into(),
        base: None,
    }
    .into()));
    let saved = FileViewState {
        path: path.into(),
        ..Default::default()
    };
    let view = host.update_in(cx, |_, window, cx| {
        cx.new(|cx| FileView::restore(place, saved, Arc::new(|| true), window, cx))
    });
    settle(&view, cx, |pdf| pdf.notes.notes.is_some());
    view
}

/// Draw until `done`, laid out (the canvas's layouts) or drawn (one page at a time).
fn settle(
    view: &gpui_kit::Entity<FileView>,
    cx: &mut gpui_kit::VisualTestContext,
    done: impl Fn(&super::PdfPages) -> bool,
) {
    for _ in 0..400 {
        cx.run_until_parked();
        view.update_in(cx, |view, window, cx| {
            view.width = 640.;
            view.draw_pdf(window, cx);
        });
        cx.run_until_parked();
        let ready = view.update(cx, |view, _| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &view.state
            else {
                return false;
            };
            let shown = match pdf.mode {
                ReadMode::OnePage => pdf.drawn.as_ref().is_some_and(|(sheets, _)| !sheets.is_empty()),
                _ => pdf.canvas.as_ref().is_some_and(|canvas| canvas.layout.is_some()),
            };
            shown && done(pdf)
        });
        if ready {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the PDF never settled");
}

/// Where page point `point` shows in the view as the PDF is laid out now, and the page point back from there.
fn there_and_back(pdf: &super::PdfPages, point: PagePoint) -> PagePoint {
    if pdf.mode == ReadMode::OnePage {
        let (sheets, _) = pdf.drawn.as_ref().expect("drawn");
        let sheet = sheets
            .iter()
            .find(|sheet| sheet.page == point.page)
            .expect("its page drawn");
        let (x, y) = (sheet.left + point.x * sheet.scale, point.y * sheet.scale);
        return PagePoint::new(sheet.page, (x - sheet.left) / sheet.scale, y / sheet.scale);
    }
    let layout = pdf
        .canvas
        .as_ref()
        .and_then(|canvas| canvas.layout.as_ref())
        .expect("laid out");
    let (x, y) = layout.place(point.page - 1, point.x, point.y);
    let (page, x, y) = layout.locate(x, y);
    PagePoint::new(page + 1, x, y)
}

/// A spot card with ink on page 3, a passage note with a card on page 2, ink on page 1, a desk note and a lifted card.
fn every_kind(anchor: TextAnchor, first_line: [f32; 4]) -> Vec<Note> {
    let ink = Ink {
        width: 2.,
        strokes: vec![vec![[4., 30.], [20.25, 31.5], [60., 29.]]],
    };
    let card = |text: &str, ink: Ink| Card {
        text: text.into(),
        ink,
        ..Card::default()
    };
    let mut passage_card = card("Why the mean, not the median?", Ink::default());
    passage_card.offset = [300.5, -12.25];
    let mut lifted = Note::new(
        Kind::Spot {
            at: PagePoint::new(1, 40., 500.),
        },
        Hue::Orchid,
        Some(card("check the sign", Ink::default())),
    );
    lifted.lifted = Some(DeskSpot { x: 24., y: 300.5 });
    vec![
        Note::new(
            Kind::Spot {
                at: PagePoint::new(3, 300.3, 120.7),
            },
            Hue::Apricot,
            Some(card("assumption: fixed noise", ink.clone())),
        ),
        Note::new(
            Kind::Passage(Passage {
                anchor,
                at: PagePoint::new(2, first_line[0], first_line[1]),
                text: "the marked words".into(),
            }),
            Hue::Iris,
            Some(passage_card),
        ),
        Note::new(Kind::Ink { page: 1, ink }, Hue::Mint, None),
        Note::new(
            Kind::Desk {
                at: DeskSpot { x: 900., y: 64. },
            },
            Hue::Ice,
            Some(card("read the appendix", Ink::default())),
        ),
        lifted,
    ]
}

#[gpui_kit::test]
fn notes_come_back_in_the_same_place_after_every_layout_zoom_and_theme_and_after_reopening_a_moved_copy(
    cx: &mut TestAppContext,
) {
    let _settings = IsolatedAppSettings::new();
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let fixture = typeset(&text(30, 3), &ELEVEN);
    std::fs::write(dir.path().join("notes-recovery.pdf"), &fixture.bytes).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let view = open(&host, dir.path(), "notes-recovery.pdf", cx);

    // A passage over two lines of page 2, anchored to the reader's own text, and the lines it covers.
    let read = Read::of(&fixture.bytes, true);
    let doc = read.doc();
    let (text, starts) = read.joined();
    let words = word_places(&text, &fixture.words);
    let first = words.iter().position(|word| word.start > starts[1] + 200).unwrap();
    let anchor = doc
        .anchor(
            place(&starts, words[first].start, false),
            place(&starts, words[first + 18].end, true),
        )
        .unwrap();
    let lines = read.lines(&doc, &locate(&anchor, &doc).unwrap());
    assert!(
        lines.len() >= 2 && lines.iter().all(|(page, _)| *page == 2),
        "{lines:?}"
    );

    let kept = view.update(cx, |view, cx| {
        let notes = pdf_of(view).notes.notes.as_mut().expect("loaded with the PDF");
        for note in every_kind(anchor.clone(), lines[0].1) {
            notes.add(note).unwrap();
        }
        let kept = notes.all().to_vec();
        view.notes_changed(cx);
        kept
    });
    let points: Vec<PagePoint> = kept.iter().filter_map(Note::point).collect();

    // Every layout, zoom and page theme: the notes are untouched, and each one's place on screen leads back to it.
    let layouts = [
        (ReadMode::Continuous, Zoom::FitWidth),
        (ReadMode::Continuous, Zoom::Scale(1.75)),
        (ReadMode::Book, Zoom::Scale(0.75)),
        (ReadMode::Book, Zoom::FitPage),
        (ReadMode::OnePage, Zoom::FitWidth),
    ];
    for (mode, zoom) in layouts {
        for theme in Theme::ALL {
            view.update(cx, |view, cx| {
                view.set_mode(mode, cx);
                if mode != ReadMode::OnePage {
                    view.zoom_canvas(zoom, None, cx);
                }
                view.set_page_theme(theme, cx);
            });
            let pages: Vec<usize> = match mode {
                ReadMode::OnePage => vec![1, 2, 3],
                _ => vec![0],
            };
            for page in pages {
                if page > 0 {
                    view.update(cx, |view, cx| view.go_to(page, cx));
                }
                settle(&view, cx, |pdf| {
                    page == 0
                        || pdf
                            .drawn
                            .as_ref()
                            .is_some_and(|(sheets, _)| sheets.iter().any(|sheet| sheet.page == page))
                });
                view.update(cx, |view, _| {
                    let pdf = pdf_of(view);
                    assert_eq!(pdf.notes.notes.as_ref().unwrap().all(), kept.as_slice());
                    for point in points.iter().filter(|point| page == 0 || point.page == page) {
                        assert_eq!(there_and_back(pdf, *point), *point, "{mode:?} {zoom:?} {theme:?}");
                    }
                });
            }
        }
    }

    // Closed, moved to another folder under another name, and opened again: the same notes, the passage on the same
    // lines.
    view.update(cx, |view, cx| view.retire(cx));
    cx.run_until_parked();
    std::fs::create_dir(dir.path().join("moved")).unwrap();
    std::fs::rename(
        dir.path().join("notes-recovery.pdf"),
        dir.path().join("moved/attention.pdf"),
    )
    .unwrap();
    let again = open(&host, dir.path(), "moved/attention.pdf", cx);
    again.update(cx, |view, _| {
        let notes = pdf_of(view).notes.notes.as_ref().unwrap();
        assert!(!notes.carried, "the same bytes");
        assert_eq!(notes.all(), kept.as_slice());
    });
    let reopened = Read::of(&std::fs::read(dir.path().join("moved/attention.pdf")).unwrap(), true);
    let doc = reopened.doc();
    let located = locate(&anchor, &doc).unwrap();
    assert_eq!(located.found, Found::Position);
    assert_eq!(reopened.lines(&doc, &located), lines);
}

/// The files kept aside for `name` (a key, or `paths`) in the notes folder, with what each holds.
fn kept_aside(name: &str) -> Vec<(PathBuf, Vec<u8>)> {
    let folder = pdf_notes::folder().unwrap();
    let mut aside: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(&folder)
        .unwrap()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.file_name()
                .is_some_and(|file| file.to_string_lossy().starts_with(&format!("{name}.aside-")))
        })
        .map(|path| {
            let held = std::fs::read(&path).unwrap();
            (path, held)
        })
        .collect();
    aside.sort();
    aside
}

#[gpui_kit::test]
fn a_pdf_opens_whatever_its_notes_file_holds_and_one_it_cannot_read_is_kept_aside_not_written_over(
    cx: &mut TestAppContext,
) {
    let _settings = IsolatedAppSettings::new();
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let folder = pdf_notes::folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let (host, cx) = cx.add_window_view(|_, _| Host);
    let cases: [(&str, Option<&[u8]>); 5] = [
        (
            "damaged",
            Some(b"{\"version\": 1, \"key\": \"k\", \"notes\": [{\"id\": \"a\", \"hue\": ".as_slice()),
        ),
        ("cut short", Some(b"".as_slice())),
        (
            "another version",
            Some(b"{\"version\": 2, \"key\": \"k\", \"notes\": []}".as_slice()),
        ),
        ("not text", Some([0xFF, 0xFE, 0x00, 0x9C].as_slice())),
        ("missing", None),
    ];
    for (n, (case, held)) in cases.into_iter().enumerate() {
        let fixture = typeset(&text(2, 100 + n as u64), &ELEVEN);
        let name = format!("{n}-{}.pdf", &key_of(&fixture.bytes).0[..8]);
        std::fs::write(dir.path().join(&name), &fixture.bytes).unwrap();
        let key = key_of(&fixture.bytes);
        let file = folder.join(format!("{}.json", key.0));
        if let Some(held) = held {
            std::fs::write(&file, held).unwrap();
        }
        // It opens, its pages laid out, with no notes.
        let view = open(&host, dir.path(), &name, cx);
        view.update(cx, |view, cx| {
            let pdf = pdf_of(view);
            assert_eq!(pdf.error, None, "{case}");
            let notes = pdf.notes.notes.as_mut().unwrap();
            assert!(notes.is_empty(), "{case}");
            notes
                .add(Note::new(
                    Kind::Spot {
                        at: PagePoint::new(1, 10., 10.),
                    },
                    Hue::Mint,
                    None,
                ))
                .unwrap();
            view.notes_changed(cx);
        });
        assert!(!file.exists() || held.is_none(), "{case}: moved aside");
        // Its next notes are saved; what could not be read is still there, as it was.
        view.update(cx, |view, cx| view.retire(cx));
        cx.run_until_parked();
        assert_eq!(pdf_notes::load(&key, "anywhere").all().len(), 1, "{case}");
        let aside: Vec<Vec<u8>> = kept_aside(&key.0).into_iter().map(|(_, held)| held).collect();
        assert_eq!(
            aside,
            held.map(<[u8]>::to_vec).into_iter().collect::<Vec<_>>(),
            "{case}"
        );
    }
}

#[test]
fn a_damaged_note_goes_aside_with_its_file_the_rest_are_written_back_and_unreadable_paths_go_aside_too() {
    let _settings = IsolatedAppSettings::new();
    let folder = pdf_notes::folder().unwrap();
    let key = key_of(b"%PDF-1.4 a paper");
    let mut notes = Notes::new(key.clone());
    for n in 0..3 {
        notes
            .add(Note::new(
                Kind::Spot {
                    at: PagePoint::new(1 + n, 10., 10.),
                },
                Hue::Ice,
                None,
            ))
            .unwrap();
    }
    pdf_notes::save(&notes, "/papers/a.pdf");
    let file = folder.join(format!("{}.json", key.0));
    let mut all: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    all["notes"][1]["kind"] = json!({ "kind": "sideways" });
    std::fs::write(&file, all.to_string()).unwrap();

    let back = pdf_notes::load(&key, "/papers/a.pdf");
    assert_eq!(back.all(), &[notes.all()[0].clone(), notes.all()[2].clone()][..]);
    let aside = kept_aside(&key.0);
    assert_eq!(aside.len(), 1);
    assert_eq!(aside[0].1, all.to_string().into_bytes(), "the damaged note kept");
    // The rest were written back: reading again keeps nothing more aside.
    assert_eq!(pdf_notes::load(&key, "/papers/a.pdf").all(), back.all());
    assert_eq!(kept_aside(&key.0).len(), 1);

    std::fs::write(folder.join("paths.json"), "{\"/papers/a.pdf\": {\"key\"").unwrap();
    pdf_notes::save(&back, "/papers/b.pdf");
    assert_eq!(kept_aside("paths")[0].1, b"{\"/papers/a.pdf\": {\"key\"");
    let paths: Value = serde_json::from_str(&std::fs::read_to_string(folder.join("paths.json")).unwrap()).unwrap();
    assert!(paths.get("/papers/b.pdf").is_some());
}

#[test]
fn a_notes_file_past_the_bounds_loads_within_them_and_saves_within_them() {
    let _settings = IsolatedAppSettings::new();
    let folder = pdf_notes::folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let key = key_of(b"%PDF-1.4 a heavily annotated book");
    // Written by hand, past every bound: a card of twice the words, ink past the points, more notes than kept.
    let raw = |n: usize, kind: Kind, card: Option<Card>| Note {
        id: NoteId(format!("note-{n}")),
        hue: Hue::Apricot,
        kind,
        card,
        created: n as u64,
        edited: n as u64,
        lifted: None,
    };
    let wordy = Card {
        text: "σ".repeat(MOST_TEXT),
        ..Card::default()
    };
    let heavy = |n: usize| {
        raw(
            n,
            Kind::Ink {
                page: 1,
                ink: Ink {
                    width: 1.,
                    strokes: vec![vec![[1., 1.]; MOST_POINTS / 2]],
                },
            },
            None,
        )
    };
    let mut written = vec![
        raw(
            0,
            Kind::Desk {
                at: DeskSpot { x: 0., y: 0. },
            },
            Some(wordy),
        ),
        heavy(1),
        heavy(2),
    ];
    written.extend((3..MOST_NOTES + 40).map(|n| {
        raw(
            n,
            Kind::Spot {
                at: PagePoint::new(1 + n % 300, 10., 10.),
            },
            None,
        )
    }));
    let file = folder.join(format!("{}.json", key.0));
    std::fs::write(&file, json!({ "version": 1, "key": key, "notes": written }).to_string()).unwrap();

    let within = |notes: &Notes| {
        let all = notes.all();
        assert_eq!(all.len(), MOST_NOTES, "the first notes only");
        assert_eq!(all[MOST_NOTES - 1].id, NoteId(format!("note-{}", MOST_NOTES - 1)));
        assert!(
            all.iter()
                .all(|note| note.card.as_ref().is_none_or(|card| card.text.len() <= MOST_TEXT))
        );
        assert_eq!(all.iter().map(Note::points).sum::<usize>(), MOST_POINTS);
    };
    let loaded = pdf_notes::load(&key, "/books/book.pdf");
    within(&loaded);
    pdf_notes::save(&loaded, "/books/book.pdf");
    within(&pdf_notes::load(&key, "/books/book.pdf"));
}

/// A trailer's identifier: its first part and its second.
fn id(first: &str, second: &str) -> String {
    format!("<{first}> <{second}>")
}

#[test]
fn a_pdfs_identifier_is_the_first_part_of_its_trailers_id_which_an_update_keeps() {
    let streams = ["BT /F1 12 Tf 72 720 Td (A paper) Tj ET"];
    let with = |trailer: &str| crate::pdf::tests::pdf_described(&streams, "", trailer);
    let first = "0A1B2C3D4E5F60718293A4B5C6D7E8F9";
    let written = with(&format!("/ID [<{first}> <00112233445566778899AABBCCDDEEFF>]"));
    assert_eq!(id_of(&written).as_deref(), Some("0a1b2c3d4e5f60718293a4b5c6d7e8f9"));
    // Saved again by an incremental update: a new trailer, the same first part.
    let mut updated = written.clone();
    updated.extend_from_slice(
        format!(
            "trailer\n<< /Size 6 /Prev 9 /ID [ <{}> <FFEEDDCCBBAA99887766554433221100> ] >>\n%%EOF\n",
            "0A1B 2C3D 4E5F 6071 8293 A4B5 C6D7 E8F9"
        )
        .as_bytes(),
    );
    assert_eq!(id_of(&updated), id_of(&written));
    // None, or none worth keeping by.
    assert_eq!(id_of(&with("")), None);
    assert_eq!(id_of(&with("/ID [<00000000000000000000000000000000> <00>]")), None);
    assert_eq!(id_of(&with("/ID [<0A1B2C> <0A1B2C>]")), None);
    assert_eq!(id_of(&with("/ID [(written as text) (x)]")), None);
}

#[test]
fn a_copy_both_edited_and_moved_finds_its_notes_by_the_pdfs_identifier_and_another_pdf_does_not() {
    let _settings = IsolatedAppSettings::new();
    let paragraphs = text(PARAGRAPHS, 23);
    let first = "6B1F0E9A2C4D4F7A8E3B5C6D7E8F9A0B";
    let original = typeset(
        &paragraphs,
        &Setting {
            id: Some(id(first, "6B1F0E9A2C4D4F7A8E3B5C6D7E8F9A0B")),
            ..ELEVEN
        },
    );
    let (copy, inserted_at, inserted) = with_paragraph_inserted(&paragraphs);
    let edited = |id: Option<String>| typeset(&copy, &Setting { id, ..ELEVEN });
    let moved = |word: usize| Some(if word < inserted_at { word } else { word + inserted });

    // Edited (a paragraph inserted, saved again with the same first part) and moved under another name.
    let (tally, notes) = recover(
        &original,
        "/Users/me/Downloads/paper.pdf",
        &edited(Some(id(first, "11111111111111111111111111111111"))),
        "/Users/me/Papers/paper, revised.pdf",
        moved,
        300,
        8,
    );
    println!("{}", tally.row("edited and moved, by the identifier"));
    assert!(notes.carried, "carried by the identifier");
    assert_eq!(notes.id.as_deref(), Some(first.to_lowercase().as_str()));
    assert!(tally.found() >= 0.943 && tally.right() >= 0.992, "{tally:?}");

    // Another identifier, or none: a different PDF, without them.
    for other in [Some(id("9F8E7D6C5B4A39281706F5E4D3C2B1A0", "00")), None] {
        let other = edited(other);
        let notes = pdf_notes::load_with_id(
            &key_of(&other.bytes),
            id_of(&other.bytes).as_deref(),
            "/elsewhere/x.pdf",
        );
        assert!(notes.is_empty() && !notes.carried);
    }
}
