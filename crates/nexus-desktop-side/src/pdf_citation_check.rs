//! Checks an answer's page citations against the book. The agent is asked to cite as `[p.N: "exact words"]`, N the
//! printed page; each citation comes out as one of three states:
//!
//! - `Verified`: the words are on page N, exactly or (prose of four or more words only) with at least `NEAR` of them
//!   alike, once both are normalised (`normalise`).
//! - `CheckOnPage`: the words can't be settled by text (an equation or figure label, a short quote, a page without
//!   text) or are only on a page next to N (or span two pages): the reader looks at the page.
//! - `NotFound`: nowhere on page N or beside it, or the page doesn't exist.
//!
//! A quote found only on a neighbouring page is never moved to that page and shown as verified: a citation that is
//! wrong by one page stays unchecked. `Verified` can only be built by this module's matcher (its fields and its
//! constructor are private), so a link to a quote can't be made from anything else.
//!
//! The pages' text is the find index's (`DocText`, folded as find folds it); the printed page N maps to a file page
//! through the page labels (`PageLabels`). A PDF without labels reads N as the file page.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use super::pdf_anchor::{DocText, Found, TextAnchor, TextPosition, TextQuote, levenshtein, locate};
use super::pdf_find::fold;
use super::pdf_labels::PageLabels;

/// The share of a prose quote's text that must be alike on the page for a near match to verify it.
pub const NEAR: f64 = 0.80;
/// A quote with fewer words of three letters or more is not prose: it only verifies as an exact match.
pub const PROSE_WORDS: usize = 4;
/// A quote not in prose is only checked by text when its normalised text is at least this many bytes: a few letters
/// are on every page.
pub const SHORTEST_EXACT: usize = 12;
/// The most pages a range such as `pp. 12-14` counts.
const MOST_RANGE: usize = 10;
/// The longest quote read, in bytes; a longer one is not a citation but a run-on.
const MOST_QUOTE: usize = 2_000;

/// Why a citation is not verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Equations, figure labels and short quotes: the text layer can't settle them.
    NotCheckable,
    /// The cited page has no text (a scan, or not read yet).
    NoText,
    /// The words are on this other file page, next to the cited one (or the page of that number in the file).
    OtherPage(usize),
    /// The words run over a page break, so no page holds all of them.
    SpansPages,
    /// The page label is in no page of the book.
    UnknownPage,
    /// The quote has no words.
    EmptyQuote,
    /// The words are not on the page or beside it.
    Absent,
}

/// A citation whose words were found on its page. Only the matcher builds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    file_page: usize,
    at: Option<Range<usize>>,
}

impl Verified {
    fn new(file_page: usize, at: Option<Range<usize>>) -> Self {
        Self { file_page, at }
    }

    /// The file page (from 1) the words are on.
    pub fn file_page(&self) -> usize {
        self.file_page
    }

    /// Where the words are in that page's folded text, when they read the same there (the page's text with the
    /// normalising undone differs, then None: the page is opened without selecting).
    pub fn at(&self) -> Option<Range<usize>> {
        self.at.clone()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Verified(Verified),
    CheckOnPage(Reason),
    NotFound(Reason),
}

impl State {
    pub fn verified(&self) -> Option<&Verified> {
        match self {
            State::Verified(verified) => Some(verified),
            _ => None,
        }
    }
}

/// One `[p.N: "words"]` of an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Citation {
    /// The bytes of the answer the whole marker covers.
    pub at: Range<usize>,
    /// The page as the answer printed it ("25", "iv", "12-13").
    pub printed: String,
    /// The first file page (from 1) it names, if the label is in the book.
    pub file_page: Option<usize>,
    pub quote: String,
    pub state: State,
}

/// Every `[p.N: "words"]` (or `[pp.N-M: "words"]`) in `answer`, in order, each checked against `doc`.
pub(crate) fn check(answer: &str, doc: &DocText, labels: &PageLabels) -> Vec<Citation> {
    let book = Book::new(doc, labels);
    parse(answer)
        .into_iter()
        .map(|raw| {
            let pages = book.pages_named(&raw.label);
            let state = judge(&book, pages.as_deref(), &raw.label, &raw.quote);
            Citation {
                at: raw.at,
                file_page: pages.as_ref().and_then(|pages| pages.first().copied()),
                printed: raw.label,
                quote: raw.quote,
                state,
            }
        })
        .collect()
}

struct Raw {
    at: Range<usize>,
    label: String,
    quote: String,
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\u{201c}' | '\u{201d}' | '\'' | '\u{2018}' | '\u{2019}')
}

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2013}' | '\u{2014}')
}

fn parse(answer: &str) -> Vec<Raw> {
    let mut found = Vec::new();
    let mut from = 0;
    for (open, _) in answer.match_indices('[') {
        if open < from {
            continue;
        }
        if let Some(raw) = parse_at(answer, open) {
            from = raw.at.end;
            found.push(raw);
        }
    }
    found
}

/// The citation starting at the `[` at byte `open`, if there is one.
fn parse_at(answer: &str, open: usize) -> Option<Raw> {
    let rest = answer[open + 1..].strip_prefix(['p', 'P'])?;
    let rest = rest.strip_prefix(['p', 'P']).unwrap_or(rest).strip_prefix('.')?;
    let rest = rest.trim_start();
    let label_len = rest.find(|c: char| !(c.is_alphanumeric() || is_dash(c)))?;
    let label = &rest[..label_len];
    if label.is_empty() {
        return None;
    }
    let rest = rest[label_len..].trim_start().strip_prefix([':', ','])?.trim_start();
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if !is_quote(first) {
        return None;
    }
    let body_start = answer.len() - rest.len() + first.len_utf8();
    for (n, c) in chars {
        if n > MOST_QUOTE {
            return None;
        }
        let at = answer.len() - rest.len() + n;
        if is_quote(c) {
            let after = &answer[at + c.len_utf8()..];
            let trimmed = after.trim_start();
            if trimmed.starts_with(']') {
                let end = answer.len() - trimmed.len() + 1;
                return Some(Raw {
                    at: open..end,
                    label: label.to_string(),
                    quote: answer[body_start..at].to_string(),
                });
            }
        }
    }
    None
}

/// The book's page text as the checker reads it.
struct Book<'a> {
    doc: &'a DocText,
    /// Each page's printed label and its file page, in page order.
    labels: Vec<(String, usize)>,
    normalised: RefCell<HashMap<usize, Rc<str>>>,
}

impl<'a> Book<'a> {
    fn new(doc: &'a DocText, labels: &PageLabels) -> Self {
        let labels = (1..=doc.pages())
            .filter_map(|page| labels.printed(page).map(|label| (label.to_string(), page)))
            .collect();
        Self {
            doc,
            labels,
            normalised: RefCell::default(),
        }
    }

    /// The file page of printed `label`: exact spelling first, then any case. With no labels in the book the number is
    /// the file page; with labels, a label that is not among them is no page (a printed page is never read as a file
    /// page).
    fn page_of(&self, label: &str) -> Option<usize> {
        if self.labels.is_empty() {
            return label.parse().ok().filter(|page| (1..=self.doc.pages()).contains(page));
        }
        self.labels
            .iter()
            .find(|(printed, _)| printed == label)
            .or_else(|| {
                self.labels
                    .iter()
                    .find(|(printed, _)| printed.eq_ignore_ascii_case(label))
            })
            .map(|(_, page)| *page)
    }

    /// The file pages a citation's label names: one page, or a range's pages (at most `MOST_RANGE`).
    fn pages_named(&self, label: &str) -> Option<Vec<usize>> {
        if let Some(page) = self.page_of(label) {
            return Some(vec![page]);
        }
        let (from, to) = label.split_once(is_dash)?;
        let (from, to) = (self.page_of(from)?, self.page_of(to)?);
        (from <= to && to - from < MOST_RANGE).then(|| (from..=to).collect())
    }

    /// Page `page`'s text, normalised.
    fn text(&self, page: usize) -> Rc<str> {
        self.normalised
            .borrow_mut()
            .entry(page)
            .or_insert_with(|| normalise(self.doc.page(page)).into())
            .clone()
    }
}

fn judge(book: &Book, pages: Option<&[usize]>, label: &str, quote: &str) -> State {
    let Some(pages) = pages else {
        return State::NotFound(Reason::UnknownPage);
    };
    let words = normalise(quote);
    if words.is_empty() {
        return State::NotFound(Reason::EmptyQuote);
    }
    let prose = is_prose(&words);
    let checkable = prose || words.len() >= SHORTEST_EXACT;
    if !checkable {
        return State::CheckOnPage(Reason::NotCheckable);
    }
    let mut text_seen = false;
    for &page in pages {
        let text = book.text(page);
        text_seen |= !text.is_empty();
        if on_page(&text, &words, prose) {
            return State::Verified(Verified::new(page, place(book.doc, page, quote)));
        }
    }
    // Beside the page: the page before and after, and the file page of the same number.
    let mut beside: Vec<usize> = pages
        .iter()
        .flat_map(|&page| [page.saturating_sub(1), page + 1])
        .collect();
    if !book.labels.is_empty() {
        beside.extend(label.parse::<usize>());
    }
    beside.retain(|page| (1..=book.doc.pages()).contains(page) && !pages.contains(page));
    beside.sort_unstable();
    beside.dedup();
    for page in beside {
        if on_page(&book.text(page), &words, prose) {
            return State::CheckOnPage(Reason::OtherPage(page));
        }
    }
    for &page in pages {
        for (before, after) in [(page.saturating_sub(1), page), (page, page + 1)] {
            if before == 0 || after > book.doc.pages() {
                continue;
            }
            let joined = format!("{} {}", book.text(before), book.text(after));
            if has_words(&joined, &words) {
                return State::CheckOnPage(Reason::SpansPages);
            }
        }
    }
    if !prose {
        // An equation or a label the page's text layer may hold mangled, or not at all.
        State::CheckOnPage(Reason::NotCheckable)
    } else if text_seen {
        State::NotFound(Reason::Absent)
    } else {
        State::CheckOnPage(Reason::NoText)
    }
}

/// Whether `words` (normalised) are on a page whose normalised text is `text`: exactly, or for prose a near match.
fn on_page(text: &str, words: &str, prose: bool) -> bool {
    has_words(text, words) || (prose && near(text, words))
}

/// Whether `words` are in `text` as whole words.
fn has_words(text: &str, words: &str) -> bool {
    format!(" {text} ").contains(&format!(" {words} "))
}

/// Whether `text` holds a passage at least `NEAR` alike to `words`.
fn near(text: &str, words: &str) -> bool {
    let doc = DocText::new([Some(text)]);
    let anchor = TextAnchor {
        quote: TextQuote {
            exact: words.to_string(),
            prefix: String::new(),
            suffix: String::new(),
        },
        position: TextPosition { page: 1, start: 0 },
    };
    match locate(&anchor, &doc) {
        // The whole span is measured again: a long quote's near match compares only its head and tail, so an invented
        // middle between real ends would otherwise pass.
        Some(located) if matches!(located.found, Found::Near { .. }) => {
            let span = text.as_bytes().get(located.start.1..located.end.1).unwrap_or_default();
            1. - levenshtein(words.as_bytes(), span) as f64 / words.len() as f64 >= NEAR
        }
        Some(_) => true,
        None => false,
    }
}

/// Where `quote`'s words are in file page `page`'s folded text, when they read the same there.
fn place(doc: &DocText, page: usize, quote: &str) -> Option<Range<usize>> {
    let words = fold(quote).split_whitespace().collect::<Vec<_>>().join(" ");
    let one = DocText::new([Some(doc.page(page))]);
    let anchor = TextAnchor {
        quote: TextQuote {
            exact: words,
            prefix: String::new(),
            suffix: String::new(),
        },
        position: TextPosition { page: 1, start: 0 },
    };
    let located = locate(&anchor, &one)?;
    matches!(located.found, Found::Position | Found::Quote).then(|| located.start.1..located.end.1)
}

/// Prose: four or more words of three letters or more.
fn is_prose(words: &str) -> bool {
    words
        .split(' ')
        .filter(|word| word.len() >= 3 && word.chars().all(|c| c.is_ascii_alphabetic()))
        .count()
        >= PROSE_WORDS
}

const SCRIPTS_FROM: &str = "₀₁₂₃₄₅₆₇₈₉ₐₑₒₓₖₗₘₙₚₛₜᵢⱼ₊₋⁰¹²³⁴⁵⁶⁷⁸⁹ᴷᵀ⁺⁻";
const SCRIPTS_TO: &str = "0123456789aeoxklmnpstij+-0123456789KT+-";

/// `text` as quote and page are compared: Unicode sub- and superscripts as plain characters, LaTeX markers and
/// editorial brackets ("add[s]") gone, folded as find folds (lowercase, no accents or ligatures), a word hyphenated at
/// a line's end whole, and every run of anything but letters and digits one space.
pub fn normalise(text: &str) -> String {
    let plain: Vec<char> = text
        .chars()
        .filter(|&c| c != '\u{ad}')
        .map(|c| {
            SCRIPTS_FROM
                .chars()
                .position(|from| from == c)
                .and_then(|at| SCRIPTS_TO.chars().nth(at))
                .unwrap_or(c)
        })
        .collect();
    let mut bare = String::with_capacity(plain.len());
    let mut n = 0;
    while n < plain.len() {
        let c = plain[n];
        let next = plain.get(n + 1).copied();
        if c == '\\' && next.is_some_and(|next| matches!(next, '(' | ')' | '[' | ']')) {
            bare.push(' ');
            n += 2;
        } else if c == '\\' && next.is_some_and(|next| next.is_ascii_alphabetic()) {
            bare.push(' ');
            n += 1;
            while plain.get(n).is_some_and(char::is_ascii_alphabetic) {
                n += 1;
            }
        } else if matches!(c, '_' | '^' | '{' | '}') {
            bare.push(' ');
            n += 1;
        } else {
            bare.push(c);
            n += 1;
        }
    }
    let editorial = without_editorial_brackets(&bare);
    let folded: Vec<char> = fold(&editorial).chars().collect();
    let mut words = String::with_capacity(folded.len());
    let mut joining = false;
    for (n, &c) in folded.iter().enumerate() {
        if c.is_alphanumeric() {
            joining = false;
            words.push(c);
        } else if is_dash(c) && hyphenated(&folded, n) {
            // A word broken at the end of a line ("gener- alize"): the dash and the spaces after it go.
            joining = true;
        } else if joining && c.is_whitespace() {
        } else if !words.ends_with(' ') {
            words.push(' ');
        }
    }
    words.trim().to_string()
}

/// Whether the dash at `at` ends a line's word: a letter before it, then spaces, then a lower case letter.
fn hyphenated(chars: &[char], at: usize) -> bool {
    let after = chars[at + 1..].iter().position(|c| !c.is_whitespace());
    chars[..at].last().is_some_and(|c| c.is_alphabetic())
        && after.is_some_and(|skipped| skipped > 0 && chars[at + 1 + skipped].is_lowercase())
}

/// `text` without a `[` of one to three lower case letters `]`: the brackets an editor puts in a quote.
fn without_editorial_brackets(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::with_capacity(text.len());
    let mut n = 0;
    while n < chars.len() {
        if chars[n] == '[' {
            let letters = chars[n + 1..].iter().take_while(|c| c.is_ascii_lowercase()).count();
            if (1..=3).contains(&letters) && chars.get(n + 1 + letters) == Some(&']') {
                n += letters + 2;
                continue;
            }
        }
        kept.push(chars[n]);
        n += 1;
    }
    kept
}

#[cfg(test)]
#[path = "pdf_citation_check_tests.rs"]
mod tests;
