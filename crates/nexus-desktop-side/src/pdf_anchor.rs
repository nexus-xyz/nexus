//! Where a note's passage is in a PDF's text, kept so the note finds its passage again: in the same file after any zoom,
//! layout or reopening, and in a slightly different copy of the same text (a corrected version, the same paper typeset
//! again, the text exported from a word processor).
//!
//! An anchor holds two selectors, as web annotations do (W3C Web Annotation Data Model, §4.2.4 and §4.2.5): the quote
//! (`TextQuote`: the passage's words and up to `CONTEXT` bytes of the words before and after it) and its position
//! (`TextPosition`: the page, and where the passage starts in that page's text). Both read the text as the reader's find
//! index folds it (`pdf_find::PageIndex`): lowercase, without accents or ligatures, a hyphenated word whole, one space
//! between words. A copy that encodes "ﬁ" or a curly quote differently still matches exactly. The document's text is
//! its pages' folded texts joined by one space (`DocText`).
//!
//! Finding the passage again (`locate`) goes as Hypothesis does it, in three steps, each tried only when the one before
//! fails:
//! 1. the position: the quote is still where it was;
//! 2. the quote, anywhere in the document: of several places, the one whose words around match the context best,
//!    then the nearest to where it was;
//! 3. a near match: places with at most a quarter of the quote's bytes changed. Seeds find the candidates (the quote cut
//!    into pieces; a place with few changes keeps at least one piece whole; with no seed, the text within about two
//!    pages of where it was), an edit distance over each candidate's window measures it, and a score weighs the quote,
//!    its context and its distance from where it was.
//!
//! A passage longer than `LONG` is found by its head and its tail. Nothing found leaves the note without its passage
//! (an orphan): it keeps its words, and the person can place it again.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// Bytes of context kept on each side of a passage, as Hypothesis keeps 32 characters.
pub const CONTEXT: usize = 32;
/// Past this many bytes a passage is found by its head and tail, each `LONG / 2` long.
pub const LONG: usize = 256;
/// A quote shorter than this is only found exactly: a near match of a few letters is usually another word.
pub const SHORTEST_NEAR: usize = 12;
/// The shortest piece a near match seeds from, and how many places one piece may seed before it counts as too common.
const PIECE: usize = 6;
const SEEDS: usize = 64;
/// The most candidate windows a near match measures.
const WINDOWS: usize = 400;
/// Bytes on each side of where a passage was that a near match searches whole when no piece of it seeds one: about two
/// pages of text.
const AROUND: usize = 6_000;
/// The most places of a long passage's head tried, each with its tail.
const HEADS: usize = 8;

/// The passage's words and the words around them, folded (`pdf_find::fold`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextQuote {
    pub exact: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,
}

/// Where the passage started when it was marked: its file page (from 1) and the byte where it starts in that page's
/// folded text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextPosition {
    pub page: usize,
    pub start: usize,
}

/// A passage, by its quote and its position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextAnchor {
    pub quote: TextQuote,
    pub position: TextPosition,
}

/// How a passage was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Where it was.
    Position,
    /// Its exact words, elsewhere.
    Quote,
    /// A near match, with this many bytes changed.
    Near { errors: usize },
}

/// A passage found: from its first byte to just past its last, each as a file page (from 1) and a byte in that page's
/// folded text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Located {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub found: Found,
}

/// A document's text, as passages anchor to it: each page's folded text, joined by one space. A page whose text has
/// not been read yet (or a scan's) reads as empty.
#[derive(Clone, Debug, Default)]
pub struct DocText {
    text: String,
    /// Where each page (from 0) starts in `text`.
    starts: Vec<usize>,
    /// Where each page ends in `text`, before whatever parts it from the next.
    ends: Vec<usize>,
    /// How long each page's own folded text is, whatever joining a broken word made of its end.
    lens: Vec<usize>,
}

/// What a page says of a word the page before broke with a hyphen (`reader::Resume`, folded).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lead<'a> {
    /// Not known: the page is not read yet.
    #[default]
    Unknown,
    /// The word goes on here: the first word of the page's first body line, and whether it opens the page's text.
    Word(&'a str, bool),
    /// The body opens with a new sentence: the hyphen stays.
    New,
    /// The page has no body text: the word goes on at the next page that has some.
    Nothing,
}

/// One page of a document's text, folded, and what it says of a word the page before broke (`PageIndex::lead`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Leaf<'a> {
    pub text: Option<&'a str>,
    pub lead: Lead<'a>,
}

impl DocText {
    /// The document whose pages' folded texts are `pages`, in order.
    pub fn new<'a>(pages: impl IntoIterator<Item = Option<&'a str>>) -> Self {
        Self::joined(pages.into_iter().map(|text| Leaf {
            text,
            lead: Lead::Unknown,
        }))
    }

    /// As `new`, and a word broken by a hyphen at a page's end reads whole. When the next page opens with its end, the
    /// hyphen goes and the two pages join with no space ("gener" "alize"). When something else opens it (a header, a
    /// figure's caption), or the pages between have only figures, the word is the earlier page's own: the hyphen gives
    /// way to the rest of the word ("generalize") and the pages part with a space as before; the rest of the word stays
    /// where the later page has it too.
    pub fn joined<'a>(pages: impl IntoIterator<Item = Leaf<'a>>) -> Self {
        let mut doc = Self::default();
        // The page (from 0) whose text ends on a broken word that no page has gone on with yet.
        let mut open: Option<usize> = None;
        for (n, page) in pages.into_iter().enumerate() {
            if n > 0 {
                let broken = open
                    .take()
                    .or_else(|| crate::reader::broken(&doc.text).then_some(n - 1));
                match (broken, page.lead) {
                    (Some(from), Lead::Word(word, first)) if word.starts_with(char::is_lowercase) => {
                        let at =
                            doc.ends[from] - doc.text[..doc.ends[from]].chars().next_back().map_or(0, char::len_utf8);
                        if first && from + 1 == n {
                            doc.text.truncate(at);
                            doc.ends[from] = at;
                        } else {
                            let gone = doc.ends[from] - at;
                            doc.text.replace_range(at..doc.ends[from], word);
                            doc.ends[from] = at + word.len();
                            for later in from + 1..n {
                                doc.starts[later] = doc.starts[later] + word.len() - gone;
                                doc.ends[later] = doc.ends[later] + word.len() - gone;
                            }
                            doc.text.push(' ');
                        }
                    }
                    (Some(from), Lead::Nothing) => {
                        open = Some(from);
                        doc.text.push(' ');
                    }
                    _ => doc.text.push(' '),
                }
            }
            doc.starts.push(doc.text.len());
            doc.text.push_str(page.text.unwrap_or_default());
            doc.ends.push(doc.text.len());
            doc.lens.push(page.text.map_or(0, str::len));
        }
        doc
    }

    /// The whole text, as passages anchor to it.
    #[cfg(test)]
    pub(crate) fn whole(&self) -> &str {
        &self.text
    }

    pub fn pages(&self) -> usize {
        self.starts.len()
    }

    /// Whether any page has text: a scan has none, and its notes anchor to spots only.
    pub fn has_text(&self) -> bool {
        !self.text.trim().is_empty()
    }

    /// The folded text of page `page` (from 1).
    pub fn page(&self, page: usize) -> &str {
        let Some(&start) = page.checked_sub(1).and_then(|n| self.starts.get(n)) else {
            return "";
        };
        &self.text[start..self.ends[page - 1]]
    }

    /// The byte in the document's text of byte `at` of page `page` (from 1).
    fn at(&self, page: usize, at: usize) -> Option<usize> {
        let start = *self.starts.get(page.checked_sub(1)?)?;
        (start + at <= start + self.page(page).len()).then_some(start + at)
    }

    /// The page (from 1) and the byte in its text of byte `at` of the document's text, a page's first byte on that page.
    fn place(&self, at: usize) -> (usize, usize) {
        let page = self.starts.partition_point(|start| *start <= at).max(1);
        (page, at - self.starts[page - 1])
    }

    /// As `place`, for a passage's end (just past its last byte): a passage that ends a page ends on that page.
    fn place_end(&self, at: usize) -> (usize, usize) {
        let (page, before) = self.place(at.saturating_sub(1));
        (page, before + usize::from(at > 0))
    }

    /// The anchor of the passage from byte `start` of its first page to just before byte `end` of its last, each as a
    /// file page (from 1) and a byte in that page's folded text. None for an empty passage or a place past the text.
    pub fn anchor(&self, start: (usize, usize), end: (usize, usize)) -> Option<TextAnchor> {
        let from = self.at(start.0, start.1)?;
        // A passage to the end of a page whose broken last word was joined ends where the page's text now ends: before
        // the next page's part of the word when the hyphen went, after the whole word when the word was made whole.
        let end_at = match self.lens.get(end.0.wrapping_sub(1)) {
            Some(&len) if end.1 == len => self.page(end.0).len(),
            _ => end.1,
        };
        let to = self.at(end.0, end_at)?;
        let (from, to) = (floor(&self.text, from), ceil(&self.text, to));
        if from >= to {
            return None;
        }
        let before = floor(&self.text, from.saturating_sub(CONTEXT));
        let after = ceil(&self.text, (to + CONTEXT).min(self.text.len()));
        let (page, at) = self.place(from);
        Some(TextAnchor {
            quote: TextQuote {
                exact: self.text[from..to].to_owned(),
                prefix: self.text[before..from].to_owned(),
                suffix: self.text[to..after].to_owned(),
            },
            position: TextPosition { page, start: at },
        })
    }

    /// The share of each page a passage found covers: its page (from 1) and the bytes of that page's folded text, in
    /// page order. Each page's range turns into glyphs with `PageIndex::glyphs_in`.
    pub fn pages_of(&self, located: &Located) -> Vec<(usize, Range<usize>)> {
        (located.start.0..=located.end.0)
            .map(|page| {
                // Ranges are in the page's own folded text, which a joined word may make shorter or longer here.
                let len = self.lens[page - 1];
                let from = if page == located.start.0 {
                    located.start.1.min(len)
                } else {
                    0
                };
                let to = if page == located.end.0 && located.end.1 < self.page(page).len() {
                    located.end.1.min(len)
                } else {
                    // The page's own text to its end, the hyphen of a broken word included.
                    len
                };
                (page, from..to)
            })
            .filter(|(_, range)| !range.is_empty())
            .collect()
    }
}

/// `at`, or the char boundary before it.
fn floor(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// `at`, or the char boundary after it.
fn ceil(text: &str, mut at: usize) -> usize {
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// The most bytes a near match of a quote `len` bytes long may change.
pub fn most_errors(len: usize) -> usize {
    if len < SHORTEST_NEAR { 0 } else { len / 4 }
}

/// Find `anchor`'s passage in `doc`. None when it is nowhere near: the note is an orphan.
pub fn locate(anchor: &TextAnchor, doc: &DocText) -> Option<Located> {
    // A passage saved before a word broken at a page's end read whole ("gener- alize") is looked for as it reads now
    // ("generalize"), where it was and then anywhere, before any near match.
    if let Some(unbroken) = unbroken(anchor) {
        if let Some(found) = find(anchor, doc, false).or_else(|| find(&unbroken, doc, false)) {
            return Some(found);
        }
    }
    find(anchor, doc, true)
}

/// `anchor` with each word broken by a hyphen before a space made whole, and a hyphen ending it dropped. None when it
/// has no such word.
fn unbroken(anchor: &TextAnchor) -> Option<TextAnchor> {
    let is_hyphen = |c: char| matches!(c, '-' | '\u{2010}' | '\u{ad}');
    let exact = &anchor.quote.exact;
    let mut whole = String::with_capacity(exact.len());
    let mut chars = exact.chars().peekable();
    while let Some(c) = chars.next() {
        if is_hyphen(c) && chars.peek() == Some(&' ') && whole.ends_with(char::is_alphabetic) {
            chars.next();
        } else {
            whole.push(c);
        }
    }
    if whole.ends_with(is_hyphen) && whole.trim_end_matches(is_hyphen).ends_with(char::is_alphabetic) {
        whole = whole.trim_end_matches(is_hyphen).to_string();
    }
    (whole != *exact && !whole.is_empty()).then(|| TextAnchor {
        quote: TextQuote {
            exact: whole,
            ..anchor.quote.clone()
        },
        position: anchor.position,
    })
}

/// `locate`'s steps: where it was, its exact words elsewhere, then (when `near`) a near match.
fn find(anchor: &TextAnchor, doc: &DocText, near_too: bool) -> Option<Located> {
    let exact = anchor.quote.exact.as_bytes();
    if exact.is_empty() || !doc.has_text() {
        return None;
    }
    let text = doc.text.as_bytes();
    let expected = doc.at(anchor.position.page, anchor.position.start).unwrap_or_else(|| {
        doc.starts
            .get(anchor.position.page.saturating_sub(1))
            .copied()
            .unwrap_or(0)
    });
    let found = |from: usize, to: usize, found: Found| Located {
        start: doc.place(from),
        end: doc.place_end(to),
        found,
    };
    // 1. Where it was.
    if text.get(expected..expected + exact.len()) == Some(exact) {
        return Some(found(expected, expected + exact.len(), Found::Position));
    }
    // 2. Its exact words elsewhere: the best context, then the nearest.
    let quote = &anchor.quote;
    let best = doc
        .text
        .match_indices(quote.exact.as_str())
        .map(|(at, _)| at)
        .max_by(|a, b| {
            let score = |at: usize| {
                let context = same_before(&text[..at], quote.prefix.as_bytes())
                    + same_after(&text[at + exact.len()..], quote.suffix.as_bytes());
                (context, std::cmp::Reverse(at.abs_diff(expected)))
            };
            score(*a).cmp(&score(*b))
        });
    if let Some(at) = best {
        return Some(found(at, at + exact.len(), Found::Quote));
    }
    if !near_too {
        return None;
    }
    // 3. A near match.
    let (from, to, errors) = if exact.len() > LONG {
        near_long(&doc.text, quote, expected)?
    } else {
        let (_, found) = near(
            &doc.text,
            exact,
            quote.prefix.as_bytes(),
            quote.suffix.as_bytes(),
            expected,
        )
        .into_iter()
        .next()?;
        found
    };
    Some(found(from, to, Found::Near { errors }))
}

/// A long passage's near match: its head's best places, each with its tail where the passage's length puts it.
fn near_long(text: &str, quote: &TextQuote, expected: usize) -> Option<(usize, usize, usize)> {
    let exact = quote.exact.as_bytes();
    let half = LONG / 2;
    let (head, tail) = (&exact[..half], &exact[exact.len() - half..]);
    let slack = most_errors(exact.len());
    let bytes = text.as_bytes();
    let suffix = quote.suffix.as_bytes();
    let mut best: Option<(f64, (usize, usize, usize))> = None;
    for (score, (start, _, head_errors)) in near(text, head, quote.prefix.as_bytes(), b"", expected)
        .into_iter()
        .take(HEADS)
    {
        let end = start + exact.len();
        let window = end.saturating_sub(half + slack).min(bytes.len())..(end + slack).min(bytes.len());
        let Some((_, tail_end, tail_errors)) = semi_global(tail, &bytes[window.clone()], most_errors(half)) else {
            continue;
        };
        let tail_end = window.start + tail_end;
        let after = &bytes[tail_end..(tail_end + suffix.len()).min(bytes.len())];
        let suffix_score = if suffix.is_empty() {
            1.
        } else {
            similarity(suffix, after)
        };
        let total = score + 50. * (1. - tail_errors as f64 / half as f64) + 20. * suffix_score;
        if best.as_ref().is_none_or(|(kept, _)| total > *kept) {
            best = Some((total, (start, tail_end, head_errors + tail_errors)));
        }
    }
    best.map(|(_, found)| found)
}

/// How many bytes `text` ends with that `prefix` ends with too.
fn same_before(text: &[u8], prefix: &[u8]) -> usize {
    text.iter()
        .rev()
        .zip(prefix.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

/// How many bytes `text` starts with that `suffix` starts with too.
fn same_after(text: &[u8], suffix: &[u8]) -> usize {
    text.iter().zip(suffix).take_while(|(a, b)| a == b).count()
}

/// The near matches of `pattern` in `text`, best first, each with its score: its start, end and the bytes changed, at
/// most `most_errors`. `prefix` and `suffix` are the context expected around it, `expected` where it was.
fn near(
    text: &str,
    pattern: &[u8],
    prefix: &[u8],
    suffix: &[u8],
    expected: usize,
) -> Vec<(f64, (usize, usize, usize))> {
    let most = most_errors(pattern.len());
    if most == 0 {
        return Vec::new();
    }
    let bytes = text.as_bytes();
    let mut windows = candidates(text, pattern, most, expected);
    let mut found: Vec<(f64, (usize, usize, usize))> = Vec::new();
    // With no seed found (changes spread all over the quote), the text around where it was, whole.
    let around = expected.saturating_sub(AROUND).min(bytes.len())..(expected + AROUND).min(bytes.len());
    let mut fallen_back = false;
    while let Some(window) = windows.pop().or_else(|| {
        let fall_back = found.is_empty() && !fallen_back;
        fallen_back = true;
        fall_back.then(|| around.clone())
    }) {
        let Some((start, end, errors)) = semi_global(pattern, &bytes[window.clone()], most) else {
            continue;
        };
        let (start, end) = (window.start + start, window.start + end);
        let quote = 1. - errors as f64 / pattern.len() as f64;
        let before = &bytes[start.saturating_sub(prefix.len())..start];
        let after = &bytes[end..(end + suffix.len()).min(bytes.len())];
        let prefix_score = if prefix.is_empty() {
            1.
        } else {
            similarity(prefix, before)
        };
        let suffix_score = if suffix.is_empty() {
            1.
        } else {
            similarity(suffix, after)
        };
        let position = 1. - start.abs_diff(expected) as f64 / bytes.len().max(1) as f64;
        // Hypothesis's weights: the quote counts most, then its context, then where it was.
        let score = 50. * quote + 20. * prefix_score + 20. * suffix_score + 2. * position;
        found.push((score, (start, end, errors)));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found
}

/// The windows of `text` a near match of `pattern` with at most `most` changes could lie in: around each place one of
/// its pieces occurs whole, the nearest to `expected` last. A piece found in more than `SEEDS` places says too little to
/// seed from.
fn candidates(text: &str, pattern: &[u8], most: usize, expected: usize) -> Vec<Range<usize>> {
    let len = pattern.len();
    let count = (most + 1).min(len / PIECE).max(1);
    let mut starts: Vec<usize> = Vec::new();
    for n in 0..count {
        let (from, to) = (n * len / count, (n + 1) * len / count);
        // Pieces on char boundaries of the pattern, so they search as text.
        let Ok(piece) = std::str::from_utf8(&pattern[from..to]) else {
            continue;
        };
        if piece.trim().len() < 3 {
            continue;
        }
        let places: Vec<usize> = text.match_indices(piece).map(|(at, _)| at).take(SEEDS + 1).collect();
        if places.len() > SEEDS {
            continue;
        }
        starts.extend(places.into_iter().map(|at| at.saturating_sub(from)));
    }
    // Seeds of one place start within `most` of each other: one window each. Windows are never merged further, so a
    // perfect match nearby never hides a near one (each window gives only its best).
    starts.sort_unstable();
    let mut places: Vec<(usize, usize)> = Vec::new();
    for at in starts {
        match places.last_mut() {
            Some((first, last)) if at - *first <= most => *last = at,
            _ => places.push((at, at)),
        }
    }
    places.sort_by_key(|(first, _)| first.abs_diff(expected));
    places.truncate(WINDOWS);
    places
        .into_iter()
        .map(|(first, last)| first.saturating_sub(most)..(last + len + most).min(text.len()))
        .collect()
}

/// The best match of all of `pattern` against part of `text` (Sellers' edit distance: the match may start and end
/// anywhere in `text`): its start, end and edit distance, if at most `most`. Ties go to the earliest end.
fn semi_global(pattern: &[u8], text: &[u8], most: usize) -> Option<(usize, usize, usize)> {
    // Per text position: the cost of matching the pattern so far ending there, and where that match starts.
    let mut row: Vec<(usize, usize)> = (0..=text.len()).map(|j| (0, j)).collect();
    let mut next = row.clone();
    for (i, &p) in pattern.iter().enumerate() {
        next[0] = (i + 1, 0);
        for j in 1..=text.len() {
            let diagonal = (row[j - 1].0 + usize::from(text[j - 1] != p), row[j - 1].1);
            let up = (row[j].0 + 1, row[j].1);
            let left = (next[j - 1].0 + 1, next[j - 1].1);
            next[j] = [diagonal, up, left]
                .into_iter()
                .min_by_key(|(cost, _)| *cost)
                .unwrap_or(diagonal);
        }
        std::mem::swap(&mut row, &mut next);
    }
    let (end, (errors, start)) = row.iter().enumerate().skip(1).min_by_key(|(_, (cost, _))| *cost)?;
    (*errors <= most).then_some((*start, end, *errors))
}

/// How alike two short strings are: 1 less their edit distance over the longer's length.
fn similarity(a: &[u8], b: &[u8]) -> f64 {
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 1.;
    }
    1. - levenshtein(a, b) as f64 / longest as f64
}

pub(crate) fn levenshtein(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, &x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(x != y)).min(above + 1).min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

#[cfg(test)]
#[path = "pdf_anchor_tests.rs"]
mod tests;
