//! The PDF reader's find: each page's text as one line to search (`PageIndex`), made on the render thread while it has
//! nothing to draw (`pdf_engine.rs`), and the matches of what is typed over the pages indexed so far (`Matches`).
//!
//! A page reads in block order (`pdf_blocks.rs`), one column at a time. A margin note follows its paragraph.
//! As in a selection, insert a space where words or lines part, and keep a word hyphenated
//! at a line's end whole ("gener-" and "alize", "generalize"). Both the page and the query fold to lowercase without
//! accents or ligatures, with spaces collapsed, so "Loss  Function" finds "loss function" broken over two lines. A
//! match stays on one page. Matches keep page order as pages come in any order; past `MOST` the count reads "5,000+".

use std::ops::Range;
use std::sync::Arc;

use super::pdf::PageGlyph;
use super::pdf_anchor::Lead;
use super::pdf_blocks::Blocks;
use super::reader;

mod codec;
#[path = "pdf_draw_anchor.rs"]
mod draw_anchor;
#[path = "pdf_text_order.rs"]
mod order;
pub(crate) use draw_anchor::{draw_pages, locate_saved};
pub(crate) use order::span_boxes;

/// Shorter queries find nothing: one letter matches nearly every line.
pub const SHORTEST: usize = 2;
/// Matches kept, in page order; past this the count reads "5,000+".
pub const MOST: usize = 5_000;
/// Characters kept on each side of a match for the results list.
pub const CONTEXT: usize = 40;

/// `text` as the find compares it: lowercase, without accents (`i18n::fold`), ligatures and curly quotes undone.
pub fn fold(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{fb00}' => plain.push_str("ff"),
            '\u{fb01}' => plain.push_str("fi"),
            '\u{fb02}' => plain.push_str("fl"),
            '\u{fb03}' => plain.push_str("ffi"),
            '\u{fb04}' => plain.push_str("ffl"),
            '\u{fb05}' | '\u{fb06}' => plain.push_str("st"),
            '\u{2018}' | '\u{2019}' => plain.push('\''),
            '\u{201c}' | '\u{201d}' => plain.push('"'),
            c => plain.push(c),
        }
    }
    crate::ui::i18n::fold(&plain)
}

/// What is typed as the find looks for it, folded with its spaces collapsed; None while it is shorter than `SHORTEST`.
pub fn query(typed: &str) -> Option<String> {
    let folded = fold(typed).split_whitespace().collect::<Vec<_>>().join(" ");
    (folded.chars().count() >= SHORTEST).then_some(folded)
}

/// One page's text, to search. Text only: the glyph boxes stay with the pages drawn.
#[derive(Debug, Default)]
pub struct PageIndex {
    /// The page's text in reading order, as a selection of all of it copies.
    text: String,
    /// The same, folded.
    folded: String,
    order: order::ReadingOrder,
    /// Where each glyph starts in `folded` and `text`, by reading position.
    starts: Vec<(u32, u32)>,
    /// What the page says of a word the page before broke (`reader::resumes`): its first body line's first word, folded,
    /// and whether it is the page's first text.
    lead: Held,
}

/// `pdf_anchor::Lead` as a page index keeps it.
#[derive(Debug, Default)]
enum Held {
    Word(String, bool),
    New,
    #[default]
    Nothing,
}

/// A block break separates words. Only body text can continue a word across blocks.
fn boundary(blocks: &Blocks, a: usize, b: usize) -> (bool, bool) {
    match (blocks.block_of(a), blocks.block_of(b)) {
        (Some(x), Some(y)) if x != y => {
            let items = blocks.blocks();
            (true, !items[x].kind.aside() && !items[y].kind.aside())
        }
        _ => (false, true),
    }
}

impl PageIndex {
    /// Index the page whose glyphs are `glyphs`, in reading order. Pages are indexed from their text alone,
    /// in any drawing unit, so a passage anchors the same wherever the page was read.
    pub fn of(glyphs: &[PageGlyph]) -> Self {
        Self::build(glyphs, Some(Blocks::of(glyphs)))
    }

    // Earlier passage anchors used drawing order and only the spacing between adjacent glyphs.
    fn build(glyphs: &[PageGlyph], blocks: Option<Blocks>) -> Self {
        let mut index = Self::default();
        index.lead = match reader::resumes(
            reader::Page {
                glyphs,
                ..Default::default()
            },
            &[],
        ) {
            reader::Resume::Word(from, to) => {
                let word: String = glyphs[from..=to].iter().map(|glyph| glyph.text.as_str()).collect();
                Held::Word(fold(&word), from == 0)
            }
            reader::Resume::New => Held::New,
            reader::Resume::Nothing => Held::Nothing,
        };
        let order = blocks
            .as_ref()
            .map(|b| order::ReadingOrder::of(glyphs.len(), b))
            .unwrap_or_default();
        let mut previous = None;
        for n in order.glyphs(glyphs.len()) {
            let glyph = &glyphs[n];
            if let Some(b) = previous {
                let before = &glyphs[b];
                let (apart, joinable) = blocks.as_ref().map_or((false, true), |blocks| boundary(blocks, b, n));
                if (apart || reader::new_line(before, glyph))
                    && joinable
                    && index.broken_word()
                    && glyph.text.starts_with(char::is_lowercase)
                {
                    index.text.pop();
                    index.folded.pop();
                } else if apart || reader::parted(before, glyph) {
                    index.space();
                }
            }
            previous = Some(n);
            index.starts.push((index.folded.len() as u32, index.text.len() as u32));
            for (n, part) in glyph.text.split(char::is_whitespace).enumerate() {
                if n > 0 {
                    index.space();
                }
                index.text.push_str(part);
                index.folded.push_str(&fold(part));
            }
        }
        index.order = order;
        index
    }

    fn space(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with(' ') {
            self.text.push(' ');
            self.folded.push(' ');
        }
    }

    /// Whether the text ends on a hyphen after a letter: a word broken at the line's end, if the next line goes on in
    /// lower case.
    fn broken_word(&self) -> bool {
        reader::broken(&self.text) && self.folded.ends_with(['-', '\u{2010}', '\u{ad}'])
    }

    /// What the page says of a word the page before broke at its end: where it goes on, if here. See
    /// `DocText::joined`.
    pub fn lead(&self) -> Lead<'_> {
        match &self.lead {
            Held::Word(word, first) => Lead::Word(word, *first),
            Held::New => Lead::New,
            Held::Nothing => Lead::Nothing,
        }
    }

    /// Whether the page has text to search: a scan has none.
    pub fn has_text(&self) -> bool {
        !self.folded.trim().is_empty()
    }

    /// The page's text as find compares it: what a note's passage anchors to (`pdf_anchor.rs`).
    pub fn folded(&self) -> &str {
        &self.folded
    }

    /// Where glyph `glyph` starts in the folded text; past the last glyph, the text's end. A selection's ends turn
    /// into an anchor's bytes this way.
    pub fn folded_start(&self, glyph: usize) -> usize {
        self.starts
            .get(self.order.position(glyph))
            .map_or(self.folded.len(), |start| start.0 as usize)
    }

    /// The next reading position includes any space after the glyph.
    pub fn folded_end(&self, glyph: usize) -> usize {
        self.starts
            .get(self.order.position(glyph).saturating_add(1))
            .map_or(self.folded.len(), |s| s.0 as usize)
    }

    /// The folded bytes between either pair of ends in reading order, excluding trailing spaces.
    pub fn folded_range(&self, a: usize, b: usize) -> Range<usize> {
        let Some(last) = self.starts.len().checked_sub(1) else {
            return 0..0;
        };
        let (a, b) = (a.min(last), b.min(last));
        let (first, last) = if self.order.position(a) <= self.order.position(b) {
            (a, b)
        } else {
            (b, a)
        };
        let start = self.folded_start(first);
        let end = self.folded_end(last);
        start..start + self.folded[start..end].trim_end_matches(' ').len()
    }

    /// The glyphs at the reading-order ends of the bytes `range` of the folded text, as a match's: a passage found again
    /// turns into glyphs to tint this way. None for an empty range or a page without glyphs.
    pub fn glyphs_in(&self, range: Range<usize>) -> Option<(usize, usize)> {
        if range.is_empty() || self.starts.is_empty() {
            return None;
        }
        let first = self
            .starts
            .partition_point(|start| start.0 as usize <= range.start)
            .saturating_sub(1);
        let last = self
            .starts
            .partition_point(|start| (start.0 as usize) < range.end)
            .saturating_sub(1)
            .max(first);
        Some((self.order.glyph(first), self.order.glyph(last)))
    }

    /// About how many bytes it keeps.
    pub fn bytes(&self) -> usize {
        self.order.bytes()
            + self.text.capacity()
            + self.folded.capacity()
            + self.starts.capacity() * std::mem::size_of::<(u32, u32)>()
    }

    /// The matches of `query` (folded, from `query`) on this page, page `page` (from 0), at most `most`.
    pub fn find(&self, page: usize, query: &str, most: usize) -> Vec<Hit> {
        if query.is_empty() {
            return Vec::new();
        }
        self.folded
            .match_indices(query)
            .take(most)
            .map(|(at, found)| {
                let end = at + found.len();
                // The glyph each end falls in: the last one starting at or before it.
                let first = self
                    .starts
                    .partition_point(|start| start.0 as usize <= at)
                    .saturating_sub(1);
                let last = self
                    .starts
                    .partition_point(|start| (start.0 as usize) < end)
                    .saturating_sub(1)
                    .max(first);
                let from = self.starts[first].1 as usize;
                let to = self
                    .starts
                    .get(last + 1)
                    .map_or(self.text.len(), |next| next.1 as usize);
                let found = self.text[from..to].trim_end();
                Hit {
                    page,
                    first: self.order.glyph(first),
                    last: self.order.glyph(last),
                    before: tail(&self.text[..from], CONTEXT),
                    found: found.to_owned(),
                    after: head(&self.text[from + found.len()..], CONTEXT),
                }
            })
            .collect()
    }
}

/// The last `most` characters of `text`, from a word's start when cut, after "…". The space before the match stays.
fn tail(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.trim_start().to_owned();
    }
    let kept: String = text.chars().skip(count - most).collect();
    let word = kept.find(' ').map_or(kept.as_str(), |space| &kept[space..]);
    format!("…{}", word.trim_start())
}

/// The first `most` characters of `text`, to a word's end when cut, then "…". The space after the match stays.
fn head(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.trim_end().to_owned();
    }
    let kept: String = text.chars().take(most).collect();
    let word = kept
        .rfind(' ')
        .filter(|space| *space > 0)
        .map_or(kept.as_str(), |space| &kept[..space]);
    format!("{}…", word.trim_end())
}

/// A match: its page (from 0), its ends in reading order and the surrounding words. Either end may draw first.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub first: usize,
    pub last: usize,
    pub before: String,
    pub found: String,
    pub after: String,
}

impl Hit {
    /// Its line in the results list, with at most `before` characters ahead of the match, and where the match is in it.
    pub fn snippet(&self, before: usize) -> (String, Range<usize>) {
        let ahead = if self.before.chars().count() > before {
            tail(self.before.trim_start_matches('…'), before.saturating_sub(1))
        } else {
            self.before.clone()
        };
        let start = ahead.len();
        (
            format!("{ahead}{}{}", self.found, self.after),
            start..start + self.found.len(),
        )
    }
}

/// The matches of one query over the pages searched so far, in page order, and the one shown.
#[derive(Debug)]
pub struct Matches {
    /// Shared with the results list while it draws.
    hits: Arc<Vec<Hit>>,
    /// More matched than `MOST`: the hits kept are the first `MOST`.
    more: bool,
    /// Each page, whether it has been searched.
    searched: Vec<bool>,
    /// The page (from 0) the search starts from: the first match shown is the first on it or after it.
    from: usize,
    current: Option<usize>,
}

impl Matches {
    fn new(pages: usize, from: usize) -> Self {
        Self {
            hits: Arc::default(),
            more: false,
            searched: vec![false; pages],
            from: from.min(pages.saturating_sub(1)),
            current: None,
        }
    }

    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    pub fn shared(&self) -> Arc<Vec<Hit>> {
        self.hits.clone()
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn current_hit(&self) -> Option<&Hit> {
        self.hits.get(self.current?)
    }

    /// Whether every page has been searched.
    pub fn complete(&self) -> bool {
        self.searched.iter().all(|searched| *searched)
    }

    /// The matches on page `page`, and the place of the first among all.
    pub fn on_page(&self, page: usize) -> (usize, &[Hit]) {
        let start = self.hits.partition_point(|hit| hit.page < page);
        let end = self.hits.partition_point(|hit| hit.page <= page);
        (start, &self.hits[start..end])
    }

    /// Add page `page`'s matches. Answers whether this settled the match to show first.
    fn add(&mut self, page: usize, hits: Vec<Hit>) -> bool {
        if self.searched.get(page).is_none_or(|searched| *searched) {
            return false;
        }
        self.searched[page] = true;
        let past = self.more && self.hits.last().is_some_and(|last| page > last.page);
        if !hits.is_empty() && !past {
            let at = self.hits.partition_point(|hit| hit.page < page);
            if let Some(current) = self.current.as_mut()
                && *current >= at
            {
                *current += hits.len();
            }
            let kept = Arc::make_mut(&mut self.hits);
            kept.splice(at..at, hits);
            if kept.len() > MOST {
                kept.truncate(MOST);
                self.more = true;
                self.current = self.current.map(|current| current.min(MOST - 1));
            }
        }
        if self.current.is_some() {
            return false;
        }
        self.current = self.first();
        self.current.is_some()
    }

    /// The first match on page `from` or after it, once every page from there to it is searched; with none after it,
    /// the first of all, once every page up to it is searched too.
    fn first(&self) -> Option<usize> {
        let after = self.hits.partition_point(|hit| hit.page < self.from);
        if let Some(hit) = self.hits.get(after) {
            return self.searched[self.from..=hit.page].iter().all(|s| *s).then_some(after);
        }
        if !self.searched[self.from..].iter().all(|s| *s) {
            return None;
        }
        let hit = self.hits.first()?;
        self.searched[..=hit.page].iter().all(|s| *s).then_some(0)
    }

    /// Go to the next match (`by` 1) or the previous one (-1), round at the ends. With none shown yet, the first one
    /// shown, or the one before it.
    pub fn step(&mut self, by: isize) -> Option<&Hit> {
        if self.hits.is_empty() {
            return None;
        }
        let count = self.hits.len();
        let next = match self.current {
            Some(current) => crate::ui::find_bar::step(current, count, by),
            None => {
                let after = self.hits.partition_point(|hit| hit.page < self.from) % count;
                if by < 0 {
                    crate::ui::find_bar::step(after, count, -1)
                } else {
                    after
                }
            }
        };
        self.current = Some(next);
        self.hits.get(next)
    }

    /// Show match `at`.
    pub fn select(&mut self, at: usize) -> Option<&Hit> {
        let hit = self.hits.get(at)?;
        self.current = Some(at);
        Some(hit)
    }

    /// "12 of 41", "41" before one is shown, "5,000+" past the most kept, with "…" while pages are still to be
    /// searched; "No results" once all are, and "…" while none has matched yet.
    pub fn label(&self) -> String {
        let going = if self.complete() { "" } else { "…" };
        if self.hits.is_empty() {
            return if going.is_empty() {
                "No results".into()
            } else {
                going.into()
            };
        }
        let total = format!(
            "{}{}",
            crate::ui::format::count(self.hits.len() as u64),
            if self.more { "+" } else { "" }
        );
        match self.current {
            Some(current) => format!("{} of {total}{going}", crate::ui::format::count(current as u64 + 1)),
            None => format!("{total}{going}"),
        }
    }
}

/// Pages already indexed when a query starts, to search off the UI thread. Its answer counts only while no other query
/// has started since (`Find::searched`).
pub struct Batch {
    generation: u64,
    query: String,
    pages: Vec<(usize, Arc<PageIndex>)>,
}

impl Batch {
    /// Search every page, in page order, keeping at most one match past `MOST` in all.
    pub fn run(&self) -> (u64, Vec<(usize, Vec<Hit>)>) {
        let mut room = MOST + 1;
        let found = self
            .pages
            .iter()
            .map(|(page, index)| {
                let hits = index.find(*page, &self.query, room);
                room -= hits.len();
                (*page, hits)
            })
            .collect();
        (self.generation, found)
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }
}

/// The index of an open PDF, kept while it is open, and the matches of the query being searched.
#[derive(Debug, Default)]
pub struct Find {
    pages: Vec<Option<Arc<PageIndex>>>,
    indexed: usize,
    /// Counts up with each query, so a search started for an earlier one answers to nothing.
    generation: u64,
    query: Option<String>,
    matches: Option<Matches>,
}

impl Find {
    /// The find of a PDF of `pages` pages, none indexed yet.
    pub fn new(pages: usize) -> Self {
        Self {
            pages: vec![None; pages],
            ..Default::default()
        }
    }

    pub fn pages(&self) -> usize {
        self.pages.len()
    }

    /// Page `page` (from 0) has been indexed: keep it, and search it for the query being searched. Answers whether
    /// this settled the match to show first.
    pub fn indexed(&mut self, page: usize, index: Arc<PageIndex>) -> bool {
        let Some(slot) = self.pages.get_mut(page).filter(|slot| slot.is_none()) else {
            return false;
        };
        self.indexed += 1;
        let hits = self.query.as_ref().map(|query| index.find(page, query, MOST + 1));
        *slot = Some(index);
        match (&mut self.matches, hits) {
            (Some(matches), Some(hits)) => matches.add(page, hits),
            _ => false,
        }
    }

    /// Page `page`'s index (from 0), once it has been indexed: a note's passage is found again over it.
    pub fn index(&self, page: usize) -> Option<&Arc<PageIndex>> {
        self.pages.get(page)?.as_ref()
    }

    /// How many pages have been indexed.
    pub fn indexed_pages(&self) -> usize {
        self.indexed
    }

    /// Whether every page has been indexed.
    pub fn complete(&self) -> bool {
        !self.pages.is_empty() && self.indexed == self.pages.len()
    }

    /// Whether the PDF has no text to search, once every page is indexed: a scan.
    pub fn no_text(&self) -> bool {
        self.complete() && self.pages.iter().flatten().all(|page| !page.has_text())
    }

    /// Search for `typed` from page `from` (from 0), forgetting the last query's matches. Answers the pages indexed so
    /// far, to search off the UI thread; pages indexed from now on are searched as they come. Nothing for a query
    /// shorter than `SHORTEST`.
    pub fn start(&mut self, typed: &str, from: usize) -> Option<Batch> {
        self.generation += 1;
        self.query = query(typed);
        self.matches = self.query.as_ref().map(|_| Matches::new(self.pages.len(), from));
        let query = self.query.clone()?;
        let pages = self
            .pages
            .iter()
            .enumerate()
            .filter_map(|(page, index)| Some((page, index.clone()?)))
            .collect();
        Some(Batch {
            generation: self.generation,
            query,
            pages,
        })
    }

    /// A batch's matches came back. None when another query started since: they are dropped. Else whether they
    /// settled the match to show first.
    pub fn searched(&mut self, generation: u64, found: Vec<(usize, Vec<Hit>)>) -> Option<bool> {
        if generation != self.generation {
            return None;
        }
        let matches = self.matches.as_mut()?;
        let mut settled = false;
        for (page, hits) in found {
            settled |= matches.add(page, hits);
        }
        Some(settled)
    }

    /// Stop searching and forget the matches; the index stays.
    pub fn clear(&mut self) {
        self.generation += 1;
        self.query = None;
        self.matches = None;
    }

    pub fn matches(&self) -> Option<&Matches> {
        self.matches.as_ref()
    }

    pub fn matches_mut(&mut self) -> Option<&mut Matches> {
        self.matches.as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of glyphs, one per character, 10 px wide and 12 px to the em, each line 20 px below the last. A space
    /// leaves a gap.
    fn page(lines: &[&str]) -> Vec<PageGlyph> {
        lines
            .iter()
            .enumerate()
            .flat_map(|(row, text)| {
                let top = row as f32 * 20.;
                text.chars()
                    .enumerate()
                    .filter(|(_, c)| *c != ' ')
                    .map(move |(n, c)| {
                        let x = n as f32 * 10.;
                        PageGlyph {
                            text: c.to_string(),
                            rect: [x, top, x + 10., top + 12.],
                            em: 12.,
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn index(lines: &[&str]) -> PageIndex {
        PageIndex::of(&page(lines))
    }

    fn found(index: &PageIndex, typed: &str) -> Vec<String> {
        index
            .find(0, &query(typed).unwrap(), MOST)
            .into_iter()
            .map(|hit| hit.found)
            .collect()
    }

    #[test]
    fn a_query_finds_its_words_in_any_case_without_accents_and_across_a_line_break() {
        let page = index(&["The Loss function is", "a loss", "function of the café's ﬁt"]);
        assert_eq!(found(&page, "loss FUNCTION"), ["Loss function", "loss function"]);
        assert_eq!(found(&page, "  loss \n function "), ["Loss function", "loss function"]);
        assert_eq!(found(&page, "cafe’s"), ["café's"]);
        assert_eq!(found(&page, "fit"), ["ﬁt"], "a ligature reads as its letters");
    }

    #[test]
    fn a_word_hyphenated_at_a_lines_end_is_found_whole_and_a_name_after_a_hyphen_is_not_joined() {
        let page = index(&["deep models gener-", "alize well"]);
        let hits = page.find(0, &query("generalize").unwrap(), MOST);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].found, "generalize");
        // From the "g" of "gener-" (glyph 10) to the "e" of "alize" (glyph 20), the hyphen between.
        assert_eq!((hits[0].first, hits[0].last), (10, 20));
        let name = index(&["pre-", "Bayesian"]);
        assert!(found(&name, "prebayesian").is_empty());
        assert_eq!(found(&name, "pre- bayesian"), ["pre- Bayesian"]);
    }

    #[test]
    fn a_match_gives_its_glyphs_and_the_words_around_it() {
        let page = index(&["a quick brown fox"]);
        let hits = page.find(4, &query("brown").unwrap(), MOST);
        assert_eq!(hits.len(), 1);
        let hit = &hits[0];
        assert_eq!((hit.page, hit.first, hit.last), (4, 6, 10));
        assert_eq!((hit.before.as_str(), hit.after.as_str()), ("a quick ", " fox"));
        assert_eq!(hit.snippet(40), ("a quick brown fox".to_string(), 8..13));
        let long = "word ".repeat(20);
        let page = index(&[&format!("{long}target {long}")]);
        let hit = &page.find(0, &query("target").unwrap(), MOST)[0];
        assert!(hit.before.starts_with('…') && hit.after.ends_with('…'));
        assert!(hit.before.chars().count() <= CONTEXT + 1);
        let (line, at) = hit.snippet(12);
        assert_eq!(&line[at.clone()], "target");
        assert_eq!(&line[..at.start], "…word word ");
    }

    #[test]
    fn a_query_of_one_letter_finds_nothing() {
        assert_eq!(query(" a "), None);
        assert_eq!(query("ab").as_deref(), Some("ab"));
        let mut find = Find::new(1);
        find.indexed(0, Arc::new(index(&["a b a"])));
        assert!(find.start("a", 0).is_none());
        assert!(find.matches().is_none(), "no count, no tint");
    }

    /// A find over `pages`, each page's lines, none indexed yet.
    fn pages(texts: &[&[&str]]) -> (Find, Vec<Arc<PageIndex>>) {
        let indexes = texts.iter().map(|lines| Arc::new(index(lines))).collect();
        (Find::new(texts.len()), indexes)
    }

    #[test]
    fn matches_come_in_page_order_as_pages_are_indexed_in_any_order_and_the_first_shown_waits_for_the_pages_before_it()
    {
        let (mut find, indexes) = pages(&[&["loss one"], &["none"], &["loss two"], &["loss three", "and loss"]]);
        // Searching from page 2 (from 0: 1) before any page is indexed.
        assert!(find.start("loss", 1).unwrap().is_empty());
        assert_eq!(find.matches().unwrap().label(), "…");
        // Page 3 first: a match after the start, but page 2 is not searched yet, so none is shown.
        assert!(!find.indexed(3, indexes[3].clone()));
        assert_eq!(find.matches().unwrap().label(), "2…");
        // Page 2 settles it: the first match on or after page 2 is page 3's.
        assert!(!find.indexed(1, indexes[1].clone()));
        assert!(find.indexed(2, indexes[2].clone()));
        assert_eq!(find.matches().unwrap().current_hit().unwrap().page, 2);
        assert_eq!(find.matches().unwrap().label(), "1 of 3…");
        // Page 1 comes last, before it in page order: the one shown keeps its place.
        assert!(!find.indexed(0, indexes[0].clone()));
        let matches = find.matches().unwrap();
        let order: Vec<usize> = matches.hits().iter().map(|hit| hit.page).collect();
        assert_eq!(order, [0, 2, 3, 3]);
        assert_eq!(matches.current_hit().unwrap().page, 2);
        assert_eq!(matches.label(), "2 of 4");
        assert!(find.complete());
    }

    #[test]
    fn with_no_match_after_the_start_the_first_shown_is_the_first_of_all() {
        let (mut find, indexes) = pages(&[&["loss"], &["none"], &["none"]]);
        find.start("loss", 1);
        find.indexed(1, indexes[1].clone());
        assert!(!find.indexed(0, indexes[0].clone()), "page 3 might still match");
        assert!(find.indexed(2, indexes[2].clone()));
        assert_eq!(find.matches().unwrap().current(), Some(0));
    }

    #[test]
    fn next_and_previous_go_round_at_the_ends() {
        let (mut find, indexes) = pages(&[&["loss loss"], &["loss"]]);
        for (page, index) in indexes.into_iter().enumerate() {
            find.indexed(page, index);
        }
        let batch = find.start("loss", 0).unwrap();
        let (generation, hits) = batch.run();
        assert_eq!(find.searched(generation, hits), Some(true));
        let matches = find.matches_mut().unwrap();
        assert_eq!(matches.label(), "1 of 3");
        assert_eq!(matches.step(-1).map(|hit| hit.page), Some(1));
        assert_eq!(matches.label(), "3 of 3");
        assert_eq!(matches.step(1).map(|hit| (hit.page, hit.first)), Some((0, 0)));
        assert_eq!(matches.step(1).map(|hit| (hit.page, hit.first)), Some((0, 4)));
        assert_eq!(matches.select(2).map(|hit| hit.page), Some(1));
        assert_eq!(matches.label(), "3 of 3");
    }

    #[test]
    fn a_search_for_an_earlier_query_is_dropped() {
        let (mut find, indexes) = pages(&[&["loss function"]]);
        find.indexed(0, indexes[0].clone());
        let stale = find.start("loss", 0).unwrap();
        let fresh = find.start("function", 0).unwrap();
        let (generation, hits) = stale.run();
        assert_eq!(
            find.searched(generation, hits),
            None,
            "the stale answer counts for nothing"
        );
        assert_eq!(find.matches().unwrap().label(), "…");
        let (generation, hits) = fresh.run();
        assert_eq!(find.searched(generation, hits), Some(true));
        assert_eq!(find.matches().unwrap().current_hit().unwrap().found, "function");
        // Closed, a search still on its way counts for nothing either.
        let late = find.start("loss", 0).unwrap();
        find.clear();
        let (generation, hits) = late.run();
        assert_eq!(find.searched(generation, hits), None);
        assert!(find.matches().is_none());
    }

    #[test]
    fn no_match_says_no_results_and_a_pdf_without_text_says_so_once_indexed() {
        let (mut find, indexes) = pages(&[&["loss"], &[]]);
        find.indexed(0, indexes[0].clone());
        let (generation, hits) = find.start("zzzz", 0).unwrap().run();
        find.searched(generation, hits);
        assert_eq!(find.matches().unwrap().label(), "…", "page 2 is still to come");
        find.indexed(1, indexes[1].clone());
        assert_eq!(find.matches().unwrap().label(), "No results");
        assert!(!find.no_text());
        let (mut scan, blank) = pages(&[&[], &[]]);
        assert!(!scan.no_text(), "not before every page is indexed");
        for (page, index) in blank.into_iter().enumerate() {
            scan.indexed(page, index);
        }
        assert!(scan.no_text());
    }

    #[test]
    fn a_very_common_word_keeps_the_first_matches_in_page_order_and_counts_them_with_a_plus() {
        // 30 pages of 200 matches each: 6,000 in all, indexed from the last page back.
        let line = vec!["ab"; 200].join(" ");
        let lines = [line.as_str()];
        let texts: Vec<&[&str]> = vec![&lines; 30];
        let (mut find, indexes) = pages(&texts);
        find.start("ab", 0);
        for page in (0..30).rev() {
            find.indexed(page, indexes[page].clone());
        }
        let matches = find.matches().unwrap();
        assert_eq!(matches.hits().len(), MOST);
        assert_eq!(
            matches.hits().last().unwrap().page,
            24,
            "the first 5,000: pages 1 to 25"
        );
        assert_eq!(matches.label(), "1 of 5,000+");
        // A batch keeps no more than it needs either.
        let batch = find.start("ab", 0).unwrap();
        let (generation, hits) = batch.run();
        assert_eq!(hits.iter().map(|(_, hits)| hits.len()).sum::<usize>(), MOST + 1);
        find.searched(generation, hits);
        assert_eq!(find.matches().unwrap().label(), "1 of 5,000+");
    }
}

#[cfg(test)]
#[path = "pdf_find_order_tests.rs"]
pub(crate) mod order_tests;
