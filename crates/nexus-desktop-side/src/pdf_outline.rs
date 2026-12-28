//! The PDF reader's contents: the document's outline (`/Outlines`), read once when it opens, off the UI thread, as its
//! entries in reading order, each with its depth, where it goes (a `Spot`, as links resolve it: `pdf::Destinations`)
//! and whether it opens by default. A cycle, an outline past `MOST` entries or `DEEPEST` levels, and a branch that
//! does not read stop where they start; an entry whose title does not read is left out with what is under it, and the
//! rest stays. A PDF without an outline, or whose outline does not read at all, has none, and reads as before.

use std::collections::HashSet;
use std::ops::Range;

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::dict::keys::{COUNT, FIRST, NEXT, OUTLINES, TITLE};
use hayro::hayro_syntax::object::{Dict, ObjectIdentifier, String as PdfString};
use hayro::hayro_syntax::xref::XRef;

use crate::pdf::Destinations;
use crate::pdf_layout::Spot;

/// Entries kept: a long textbook has a few thousand.
const MOST: usize = 10_000;
/// Levels kept below the top.
const DEEPEST: usize = 24;
/// The longest title read, in bytes.
const TITLE_BYTES: usize = 1024;
/// How far below the reading line, as a share of the page, an entry still counts as reached: a jump to it lands on
/// the line within a rounding.
const SLACK: f32 = 0.002;

/// One entry of the outline: its title, its depth (0 at the top), where it goes, whether it shows its children when
/// the PDF opens, and the index past its last descendant (its children follow it, in order).
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub depth: usize,
    pub to: Option<Spot>,
    pub open: bool,
    pub end: usize,
}

impl Entry {
    fn has_children(&self, at: usize) -> bool {
        self.end > at + 1
    }
}

/// A row of the contents as shown: its entry; for an entry with children, whether they show; and the part of the
/// title that matches the filter, in bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub entry: usize,
    pub open: Option<bool>,
    pub hit: Option<Range<usize>>,
}

#[derive(Debug, Default)]
pub struct Outline(Vec<Entry>);

impl Outline {
    /// Read once, off the UI thread. An outline that does not read leaves the contents empty, never stops the PDF
    /// opening.
    pub fn read(pdf: &Pdf) -> Self {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Self::from_catalog(pdf)))
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    fn from_catalog(pdf: &Pdf) -> Option<Self> {
        let xref = pdf.xref();
        let root = xref.get::<Dict<'_>>(xref.root_id())?.get::<Dict<'_>>(OUTLINES)?;
        let pages = pdf.pages();
        let mut walk = Walk {
            xref,
            destinations: Destinations::of(pages),
            heights: pages.iter().map(|page| page.render_dimensions().1).collect(),
            seen: HashSet::new(),
            entries: Vec::new(),
        };
        walk.children(&root, 0);
        Some(Self(walk.entries))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.0
    }

    /// The section being read at `at`: of the entries that go to the reading line or above it, the last in reading
    /// order, and of those that land on the same line the deepest.
    pub fn current(&self, at: Spot) -> Option<usize> {
        let reached = |to: Spot| to.page < at.page || (to.page == at.page && to.down <= at.down + SLACK);
        let mut best: Option<(usize, Spot)> = None;
        for (n, entry) in self.0.iter().enumerate() {
            let Some(to) = entry.to.filter(|to| reached(*to)) else {
                continue;
            };
            let later = best.is_none_or(|(_, seen)| (to.page, to.down) >= (seen.page, seen.down));
            if later {
                best = Some((n, to));
            }
        }
        best.map(|(n, _)| n)
    }

    /// The rows to show. Without a filter, every entry whose parents are open (`open[n]` for entry `n`). With one,
    /// the entries whose title holds `query` (ignoring case), and their parents, open.
    pub fn rows(&self, open: &[bool], query: &str) -> Vec<Row> {
        let query = query.trim();
        if query.is_empty() {
            let mut rows = Vec::new();
            let mut n = 0;
            while let Some(entry) = self.0.get(n) {
                let parent = entry.has_children(n);
                let shows = parent && open.get(n).copied().unwrap_or(entry.open);
                rows.push(Row {
                    entry: n,
                    open: parent.then_some(shows),
                    hit: None,
                });
                n = if parent && !shows { entry.end } else { n + 1 };
            }
            return rows;
        }
        let hits: Vec<Option<Range<usize>>> = self.0.iter().map(|entry| find(&entry.title, query)).collect();
        // Each match keeps its parents: the entries open around it as the walk reaches it.
        let mut kept = vec![false; self.0.len()];
        let mut parents: Vec<usize> = Vec::new();
        for (n, entry) in self.0.iter().enumerate() {
            while parents.last().is_some_and(|&parent| self.0[parent].end <= n) {
                parents.pop();
            }
            if hits[n].is_some() {
                kept[n] = true;
                for &parent in &parents {
                    kept[parent] = true;
                }
            }
            if entry.has_children(n) {
                parents.push(n);
            }
        }
        self.0
            .iter()
            .enumerate()
            .filter(|(n, _)| kept[*n])
            .map(|(n, entry)| Row {
                entry: n,
                open: entry.has_children(n).then(|| kept[n + 1..entry.end].contains(&true)),
                hit: hits[n].clone(),
            })
            .collect()
    }

    /// The row that stands for entry `entry` in `rows`: its own, else its nearest parent's (when it is folded away).
    pub fn row_of(&self, rows: &[Row], entry: usize) -> Option<usize> {
        rows.iter()
            .rposition(|row| row.entry <= entry && self.0.get(row.entry).is_some_and(|shown| shown.end > entry))
    }
}

/// A walk down the outline, remembering every item it has been to.
struct Walk<'a> {
    xref: &'a XRef,
    destinations: Destinations<'a>,
    heights: Vec<f32>,
    seen: HashSet<ObjectIdentifier>,
    entries: Vec<Entry>,
}

impl<'a> Walk<'a> {
    /// The items under `parent`, from its `/First` along each one's `/Next`, at `depth`.
    fn children(&mut self, parent: &Dict<'a>, depth: usize) {
        if depth >= DEEPEST {
            return;
        }
        let mut next = parent.get_ref(FIRST);
        while let Some(at) = next {
            let id: ObjectIdentifier = at.into();
            if self.entries.len() >= MOST || !self.seen.insert(id) {
                return;
            }
            let Some(item) = self.xref.get::<Dict<'a>>(id) else {
                return;
            };
            next = item.get_ref(NEXT);
            let Some(title) = item
                .get::<PdfString<'_>>(TITLE)
                .and_then(|title| one_line(title.as_bytes()))
            else {
                continue;
            };
            let to = self.destinations.go_to(&item).map(|(page, lands)| {
                let high = self.heights.get(page - 1).copied().unwrap_or(1.).max(1.);
                Spot {
                    page,
                    down: lands.map_or(0., |lands| (lands / high).clamp(0., 1.)),
                }
            });
            let index = self.entries.len();
            self.entries.push(Entry {
                title,
                depth,
                to,
                // A positive count: the item shows its children; negative, they are folded away.
                open: item.get::<i32>(COUNT).is_some_and(|count| count > 0),
                end: index + 1,
            });
            self.children(&item, depth + 1);
            self.entries[index].end = self.entries.len();
        }
    }
}

/// A title on one line, its whitespace collapsed; none when empty or unreadable.
fn one_line(bytes: &[u8]) -> Option<String> {
    let text = super::pdf_labels::text_string(bytes, TITLE_BYTES)?;
    let line = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!line.is_empty()).then_some(line)
}

/// Where `needle` first shows in `text`, ignoring case, in bytes of `text`.
fn find(text: &str, needle: &str) -> Option<Range<usize>> {
    let folded = |c: char| c.to_lowercase();
    let wanted: Vec<char> = needle.chars().flat_map(folded).collect();
    text.char_indices().find_map(|(start, _)| {
        let mut want = wanted.iter();
        for (at, c) in text[start..].char_indices() {
            for lower in folded(c) {
                if want.next() != Some(&lower) {
                    return None;
                }
            }
            if want.len() == 0 {
                return Some(start..start + at + c.len_utf8());
            }
        }
        None
    })
}

#[cfg(test)]
#[path = "pdf_outline_tests.rs"]
mod tests;
