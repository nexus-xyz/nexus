//! A PDF's notes as the Notes list and an export read them: grouped by chapter, and written as Markdown. Pure: it reads
//! notes (`pdf_notes.rs`), the outline's chapters (`pdf_outline.rs`) and the citation's parts (`pdf_citation.rs`), and
//! touches no view, file or clipboard.
//!
//! The chapters are the outline's top-level entries that go somewhere. A note belongs to the last chapter that starts on
//! or before its page. Notes before the first chapter, and every note of a PDF without an outline, form one group,
//! `UNOUTLINED`. Loose notes on the desk (`Kind::Desk`) form `DESK`, last; a note lifted off its page onto the desk stays
//! with its chapter, as its home is on the page.
//!
//! The Markdown has a title, a `##` heading for each group, and for each note its quote as a blockquote, its words, and
//! its citation on a line of its own, as copy with citation writes it. A note of ink alone is "(drawing)" with its page.

use crate::pdf_citation::{self, Info};
use crate::pdf_notes::{Kind, Note};
use crate::pdf_outline::Entry;

/// PROVISIONAL: the group of notes before the first chapter, and of every note in a PDF with no outline. The other
/// choice is a group for each range of pages (`group` would cut by a page count instead of by chapter).
pub const UNOUTLINED: &str = "Notes";
/// The group of loose notes on the desk, last.
pub const DESK: &str = "On the desk";

/// A chapter: its title, and the file page (from 1) it starts on.
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub page: usize,
}

/// The chapters of an outline's entries: the top-level ones that go somewhere, in page order.
pub fn chapters(entries: &[Entry]) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = entries
        .iter()
        .filter(|entry| entry.depth == 0)
        .filter_map(|entry| {
            Some(Chapter {
                title: entry.title.clone(),
                page: entry.to?.page,
            })
        })
        .collect();
    // Stable: two chapters on one page stay in the outline's order.
    chapters.sort_by_key(|chapter| chapter.page);
    chapters
}

/// A run of notes under one heading.
#[derive(Debug, PartialEq)]
pub struct Group<'a> {
    pub title: String,
    /// The desk's: its notes have no page.
    pub desk: bool,
    pub notes: Vec<&'a Note>,
}

/// `notes`, which come in page order (`Notes::in_page_order`), as groups in that order: a group for each chapter that
/// holds a note, the notes before the first chapter under `UNOUTLINED`, and the desk's last.
pub fn group<'a>(notes: &[&'a Note], chapters: &[Chapter]) -> Vec<Group<'a>> {
    let mut groups: Vec<Group<'a>> = Vec::new();
    let mut desk = Vec::new();
    // The index of the chapter the last group was made for: a new one only when a note falls in another.
    let mut last: Option<Option<usize>> = None;
    for &note in notes {
        let Some(page) = note.page().filter(|_| !matches!(note.kind, Kind::Desk { .. })) else {
            desk.push(note);
            continue;
        };
        let chapter = chapters.partition_point(|chapter| chapter.page <= page).checked_sub(1);
        if last != Some(chapter) {
            last = Some(chapter);
            groups.push(Group {
                title: chapter.map_or(UNOUTLINED, |n| chapters[n].title.as_str()).to_owned(),
                desk: false,
                notes: Vec::new(),
            });
        }
        if let Some(group) = groups.last_mut() {
            group.notes.push(note);
        }
    }
    if !desk.is_empty() {
        groups.push(Group {
            title: DESK.to_owned(),
            desk: true,
            notes: desk,
        });
    }
    groups
}

/// What a note says: the passage it marks, the words typed on it, or that it is a drawing.
#[derive(Debug, Default, PartialEq)]
pub struct Words<'a> {
    pub quote: Option<&'a str>,
    pub words: Option<&'a str>,
    /// Ink and nothing else.
    pub drawing: bool,
}

/// The words of `note`: empty text counts for none.
pub fn words(note: &Note) -> Words<'_> {
    let quote = match &note.kind {
        Kind::Passage(passage) => Some(passage.text.trim()).filter(|text| !text.is_empty()),
        _ => None,
    };
    let words = note
        .card
        .as_ref()
        .map(|card| card.text.trim())
        .filter(|text| !text.is_empty());
    Words {
        quote,
        words,
        drawing: quote.is_none() && words.is_none() && note.points() > 0,
    }
}

/// Where a note comes from: the PDF's information and path (a title, else the file's name), and a page's printed label.
pub struct Source<'a> {
    pub info: &'a Info,
    pub path: &'a str,
    pub printed: &'a dyn Fn(usize) -> Option<String>,
}

impl Source<'_> {
    /// The pages of file page `page` as a citation says them: "p. 56", or "p. 70 of the PDF" with no printed label.
    fn pages(&self, page: usize) -> String {
        let printed = (self.printed)(page);
        pdf_citation::pages((page, printed.as_deref()), (page, printed.as_deref()))
    }

    fn citation(&self, page: usize) -> String {
        let printed = (self.printed)(page);
        pdf_citation::citation(
            self.info,
            self.path,
            (page, printed.as_deref()),
            (page, printed.as_deref()),
        )
    }
}

/// A line of Markdown that would start a heading takes a backslash, so a note's words never split the export.
fn plain(text: &str) -> String {
    text.lines()
        .map(|line| {
            if line.trim_start().starts_with('#') {
                format!("\\{}", line.trim_start())
            } else {
                line.trim_end().to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn quoted(text: &str) -> String {
    text.lines()
        .map(|line| {
            if line.trim().is_empty() {
                ">".to_owned()
            } else {
                format!("> {}", line.trim_end())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// One note's blocks: its quote, its words, its citation; or a drawing with its page.
fn entry(note: &Note, source: &Source) -> Vec<String> {
    let said = words(note);
    let page = note.page().filter(|_| !matches!(note.kind, Kind::Desk { .. }));
    if said.drawing {
        return vec![match page {
            Some(page) => format!("(drawing) {}", source.pages(page)),
            None => "(drawing)".to_owned(),
        }];
    }
    let mut blocks = Vec::new();
    blocks.extend(said.quote.map(quoted));
    blocks.extend(said.words.map(plain));
    if blocks.is_empty() {
        blocks.push("(empty note)".to_owned());
    }
    blocks.extend(page.map(|page| format!("— {}", source.citation(page))));
    blocks
}

/// The notes in `groups` as Markdown: the PDF's title, then each group under a `##` heading.
pub fn markdown(groups: &[Group], source: &Source) -> String {
    let mut blocks = vec![format!("# Notes on {}", pdf_citation::title(source.info, source.path))];
    if groups.iter().all(|group| group.notes.is_empty()) {
        blocks.push("No notes.".to_owned());
    }
    for group in groups.iter().filter(|group| !group.notes.is_empty()) {
        blocks.push(format!("## {}", group.title));
        for (n, note) in group.notes.iter().enumerate() {
            if n > 0 {
                blocks.push("---".to_owned());
            }
            blocks.extend(entry(note, source));
        }
    }
    let mut text = blocks.join("\n\n");
    text.push('\n');
    text
}

/// "5 Loss functions" as a group's label in the list: the number apart from the title, "5 · LOSS FUNCTIONS". A title
/// with no number is only upper case.
pub fn heading(title: &str) -> String {
    let (first, rest) = title.split_once(' ').unwrap_or((title, ""));
    let numbered = first.chars().next().is_some_and(|c| c.is_ascii_digit())
        && first.chars().all(|c| c.is_ascii_digit() || c == '.')
        && !rest.trim().is_empty();
    if numbered {
        format!("{} · {}", first.trim_end_matches('.'), rest.trim().to_uppercase())
    } else {
        title.to_uppercase()
    }
}

#[cfg(test)]
#[path = "pdf_notes_export_tests.rs"]
mod tests;
