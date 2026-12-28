//! The corpus runner's checks of the page's text: open, text, select, copy, hyphen, find, cite and anchors.

use std::collections::{HashMap, HashSet};

use futures::channel::mpsc::TryRecvError;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::truth::{Block, PageTruth};
use super::{Ctx, Outcome, fail, pass, skip};
use crate::pdf::PageGlyph;
use crate::pdf_anchor::{DocText, Found, Leaf, TextAnchor, locate};
use crate::pdf_citation_check::check;
use crate::pdf_engine::{Done, Engine, Key, PageText, capped_bucket};
use crate::pdf_find::{MOST, PageIndex, fold, query};
use crate::pdf_theme::Theme;
use crate::reader::{self, Mark, Page};

/// The most one page may take to draw, as the reader's own bar says.
const SLOWEST_PAGE_MS: u128 = 5_000;

/// The words of `text` as the checks compare them: folded (no accents, ligatures undone), split at anything that is
/// not a letter or a digit, only those with a letter.
pub(super) fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().any(char::is_alphabetic))
        .map(str::to_owned)
        .collect()
}

/// As `words`, without the one- and two-letter tokens: the pieces of a formula (a subscript, a Greek letter) that
/// poppler and the reader place differently, which say nothing of the prose around them.
pub(super) fn prose(text: &str) -> Vec<String> {
    words(text)
        .into_iter()
        .filter(|word| word.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .collect()
}

/// The share of `theirs`' runs of `n` words that `ours` has too.
fn gram_agreement(theirs: &[String], ours: &[String], n: usize) -> f64 {
    let total = theirs.windows(n).count();
    if total == 0 {
        return 1.;
    }
    let kept: HashSet<&[String]> = ours.windows(n).collect();
    theirs.windows(n).filter(|run| kept.contains(run)).count() as f64 / total as f64
}

fn centre(rect: [f32; 4]) -> (f32, f32) {
    ((rect[0] + rect[2]) / 2., (rect[1] + rect[3]) / 2.)
}

fn inside(rect: [f32; 4], (x, y): (f32, f32), slack: f32) -> bool {
    x >= rect[0] - slack && x <= rect[2] + slack && y >= rect[1] - slack && y <= rect[3] + slack
}

/// The first and last glyph (in the order the page draws them) whose middle is in `rect`.
pub(super) fn glyphs_in(glyphs: &[PageGlyph], rect: [f32; 4]) -> Option<(usize, usize)> {
    let mut found: Option<(usize, usize)> = None;
    for (n, glyph) in glyphs.iter().enumerate() {
        if !glyph.text.trim().is_empty() && inside(rect, centre(glyph.rect), 1.) {
            found = Some(found.map_or((n, n), |(first, _)| (first, n)));
        }
    }
    found
}

/// The texts of pages `from..=to` (from 0) that exist, read by the render thread.
pub(super) fn around(ctx: &Ctx, from: usize, to: usize) -> HashMap<usize, Arc<PageText>> {
    (from..=to.min(ctx.pages().saturating_sub(1)))
        .map(|page| (page, ctx.text(page)))
        .collect()
}

/// A page of `texts` as the selection code wants it.
pub(super) fn page_of<'a>(ctx: &Ctx, texts: &'a HashMap<usize, Arc<PageText>>, page: usize) -> Page<'a> {
    match texts.get(&page) {
        Some(text) => Page {
            blocks: Some(&text.blocks),
            glyphs: &text.glyphs,
            height: ctx.opened.sizes.get(page).map_or(0., |size| size.1),
            ink: &text.ink,
        },
        None => Page::default(),
    }
}

/// What the reader selects and copies for a drag from glyph `a` of page `pa` to glyph `b` of page `pb` (from 0): its
/// own `text_across`, the function behind Copy.
pub(super) fn selection_text(
    ctx: &Ctx,
    texts: &HashMap<usize, Arc<PageText>>,
    a: (usize, usize),
    b: (usize, usize),
) -> String {
    reader::text_across(Mark { page: a.0, glyph: a.1 }, Mark { page: b.0, glyph: b.1 }, |page| {
        page_of(ctx, texts, page)
    })
}

fn pages_text(pages: &[usize]) -> String {
    pages.iter().map(|page| page.to_string()).collect::<Vec<_>>().join(", ")
}

pub(super) fn open(ctx: &Ctx) -> Outcome {
    let n = ctx.pages();
    let pages: Vec<usize> = (0..n).filter(|page| *page < 60 || page % 10 == 0).collect();
    let (mut worst, mut total) = ((0u128, 0usize), 0u128);
    for &page in &pages {
        let size = ctx.opened.sizes[page];
        if !(size.0.is_finite() && size.1.is_finite() && size.0 > 0. && size.1 > 0.) {
            return fail(format!("page {} has the size {size:?}", page + 1));
        }
        let key = Key {
            page,
            bucket: capped_bucket(size, 2.),
            theme: Theme::Light,
        };
        let started = Instant::now();
        if let Err(why) = ctx.draw(&[key], &[], Duration::from_secs(60)) {
            return fail(format!("page {}: {why}", page + 1));
        }
        ctx.text(page);
        let ms = started.elapsed().as_millis();
        total += ms;
        if ms > worst.0 {
            worst = (ms, page + 1);
        }
    }
    let detail = format!(
        "{} of {n} pages parse and draw: slowest {} ms (page {}), {:.1} s together",
        pages.len(),
        worst.0,
        worst.1,
        total as f64 / 1000.
    );
    if worst.0 > SLOWEST_PAGE_MS {
        fail(format!("{detail}; over {SLOWEST_PAGE_MS} ms"))
    } else {
        pass(detail)
    }
}

pub(super) fn text(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let mut scores: Vec<(usize, f64)> = Vec::new();
    for &page in ctx.sample() {
        let Some(truth) = ctx.truth(page) else { continue };
        let theirs = prose(&truth.plain);
        if theirs.len() < 60 {
            continue;
        }
        let ours = prose(ctx.index(page - 1).folded());
        scores.push((page, gram_agreement(&theirs, &ours, 6)));
    }
    if scores.is_empty() {
        return skip("no page with enough text to compare (a scan or slides)");
    }
    let mean = scores.iter().map(|(_, score)| score).sum::<f64>() / scores.len() as f64;
    let low: Vec<usize> = scores
        .iter()
        .filter(|(_, score)| *score < 0.7)
        .map(|(page, _)| *page)
        .collect();
    let worst = scores
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .copied()
        .unwrap_or_default();
    let detail = format!(
        "{} pages: poppler's 6-word runs found in the reader's text {:.0}% on average, worst page {} at {:.0}%",
        scores.len(),
        mean * 100.,
        worst.0,
        worst.1 * 100.
    );
    if mean >= 0.85 && low.len() * 4 <= scores.len() {
        pass(detail)
    } else {
        fail(format!("{detail}; below 70% on pages {}", pages_text(&low)))
    }
}

/// One paragraph to drag over: its page (from 1), poppler's block, and the first and last glyph (from poppler's first
/// and last word) as the reader's glyph list numbers them.
pub(super) struct Trial {
    pub page: usize,
    pub block: Block,
    pub first: usize,
    pub last: usize,
}

/// Whether `other` sits beside `block`: they share part of their height and not their width (a margin note, a column).
fn beside_rect(block: [f32; 4], other: [f32; 4]) -> bool {
    let across = other[3].min(block[3]) - other[1].max(block[1]);
    let high = (other[3] - other[1]).min(block[3] - block[1]);
    across >= 0.3 * high && (other[0] >= block[2] - 2. || other[2] <= block[0] + 2.)
}

/// Whether `block` reads as a paragraph of running text and not a table cell, a list or a figure's label: wide, its lines
/// (the last aside) nearly as wide as it, and fewer than three blocks beside it (a row of cells).
fn paragraph_like(blocks: &[Block], block: &Block) -> bool {
    let width = block.rect[2] - block.rect[0];
    let Some((_, body)) = block.lines.split_last() else {
        return false;
    };
    let full = body
        .iter()
        .filter(|line| line.rect[2] - line.rect[0] >= 0.7 * width)
        .count();
    let neighbours = blocks
        .iter()
        .filter(|other| other.rect != block.rect && other.words().count() >= 3 && beside_rect(block.rect, other.rect))
        .count();
    width >= 150. && full * 10 >= body.len() * 7 && neighbours < 3
}

fn beside(blocks: &[Block], block: &Block) -> bool {
    blocks
        .iter()
        .any(|other| other.rect != block.rect && other.words().count() >= 3 && beside_rect(block.rect, other.rect))
}

/// Paragraphs of the sampled pages: blocks of three lines and 25 words or more, up to three a page, those with another
/// block beside them (a margin note, a column) first.
pub(super) fn trials(ctx: &Ctx, pages: usize) -> Vec<Trial> {
    let mut out = Vec::new();
    for &page in ctx.sample().iter().take(pages) {
        let Some(truth) = ctx.truth(page) else { continue };
        let glyphs = ctx.text(page - 1);
        let mut chosen: Vec<&Block> = truth
            .blocks
            .iter()
            .filter(|block| {
                block.lines.len() >= 3 && block.words().count() >= 25 && paragraph_like(&truth.blocks, block)
            })
            .collect();
        chosen.sort_by_key(|block| !beside(&truth.blocks, block));
        for block in chosen.into_iter().take(3) {
            let (Some(first), Some(last)) = (block.words().next(), block.words().last()) else {
                continue;
            };
            let (Some((from, _)), Some((_, to))) = (
                glyphs_in(&glyphs.glyphs, first.rect),
                glyphs_in(&glyphs.glyphs, last.rect),
            ) else {
                continue;
            };
            out.push(Trial {
                page,
                block: block.clone(),
                first: from,
                last: to,
            });
        }
    }
    out
}

/// A square root's extender glyphs ("ffiffiffi…"), which poppler emits too: a drawn sign, not a word.
fn radical(word: &str) -> bool {
    word.chars().count() >= 4 && word.chars().all(|c| matches!(c, 'f' | 'i'))
}

fn block_words(block: &Block) -> Vec<String> {
    prose(&block.text())
}

pub(super) fn select(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let trials = trials(ctx, 8);
    if trials.is_empty() {
        return skip("no paragraph of three lines on the sampled pages");
    }
    let mut bad: Vec<String> = Vec::new();
    for trial in &trials {
        let texts = around(ctx, trial.page - 1, trial.page - 1);
        let truth = block_words(&trial.block);
        let known: HashSet<&String> = truth.iter().collect();
        let got = prose(&selection_text(
            ctx,
            &texts,
            (trial.page - 1, trial.first),
            (trial.page - 1, trial.last),
        ));
        // Words run together by the reader (or apart by poppler) are the same letters: a word that is a stretch of the
        // paragraph's letters is not foreign.
        let letters: String = truth.concat();
        let known_word = |word: &String| {
            known.contains(word) || radical(word) || (word.chars().count() >= 8 && letters.contains(word.as_str()))
        };
        let foreign: Vec<&String> = got.iter().filter(|word| !known_word(word)).collect();
        // A margin note or another column comes in as a run of words; stray single words are poppler's and the
        // reader's different reading of a formula or a hyphen.
        let (mut run, mut longest) = (0, 0);
        for word in &got {
            run = if known_word(word) { 0 } else { run + 1 };
            longest = longest.max(run);
        }
        let mut why = Vec::new();
        if longest >= 2 || foreign.len() > 2usize.max(got.len() * 3 / 100) {
            why.push(format!(
                "the text holds {} words from outside the paragraph ({})",
                foreign.len(),
                foreign
                    .iter()
                    .take(5)
                    .map(|word| word.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        // What is tinted: no line box may sit on another block.
        let glyphs = &texts[&(trial.page - 1)].glyphs;
        let truth_page = ctx.truth(trial.page);
        if let Some(page) = truth_page.as_deref() {
            // The boxes the canvas tints for this drag (`pdf_blocks`: by block, in reading order).
            let page0 = trial.page - 1;
            let (from, to) = crate::pdf_blocks::ordered(
                Mark {
                    page: page0,
                    glyph: trial.first,
                },
                Mark {
                    page: page0,
                    glyph: trial.last,
                },
                |n| texts.get(&n).map(|text| &text.blocks),
            );
            let runs = crate::pdf_blocks::runs_on(from, to, page0, glyphs.len(), Some(&texts[&page0].blocks));
            let boxes = crate::pdf_blocks::boxes(glyphs, runs);
            let strays: Vec<&Block> = boxes
                .iter()
                .filter_map(|tint| {
                    page.blocks.iter().find(|other| {
                        other.words().count() >= 3
                            && other.rect != trial.block.rect
                            && beside_rect(trial.block.rect, other.rect)
                            && !inside(trial.block.rect, centre(*tint), 2.)
                            && inside(other.rect, centre(*tint), 0.)
                    })
                })
                .collect();
            if let Some(first) = strays.first() {
                let said: String = first.text().chars().take(30).collect();
                why.push(format!(
                    "{} tinted line boxes lie on other blocks (one on {said:?} at ({:.0},{:.0}))",
                    strays.len(),
                    first.rect[0],
                    first.rect[1]
                ));
            }
        }
        if !why.is_empty() {
            bad.push(format!(
                "p.{} block at ({:.0},{:.0}): {}",
                trial.page,
                trial.block.rect[0],
                trial.block.rect[1],
                why.join("; ")
            ));
        }
    }
    if bad.is_empty() {
        pass(format!("{} paragraph drags select only their own block", trials.len()))
    } else {
        fail(format!(
            "{} of {} drags reach into other blocks: {}",
            bad.len(),
            trials.len(),
            bad.iter().take(3).cloned().collect::<Vec<_>>().join(" | ")
        ))
    }
}

/// A line's text with digits kept, folded and its spaces collapsed.
pub(super) fn plain_line(text: &str) -> String {
    fold(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

fn masked(text: &str) -> String {
    let mut out = String::new();
    for c in plain_line(text).chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

/// The running headers and footers of page `page` (from 1) by poppler: lines in the top or bottom tenth that another
/// page within three of it has too, digits aside. Their text, as the page prints it.
fn running_lines(ctx: &Ctx, page: usize) -> Vec<String> {
    let band = |truth: &PageTruth| -> Vec<String> {
        truth
            .lines()
            .filter(|line| {
                let middle = (line.rect[1] + line.rect[3]) / 2.;
                let edge = edge_band(truth.size.1);
                middle < edge || middle > truth.size.1 - edge
            })
            .map(|line| line.text())
            .collect()
    };
    let Some(truth) = ctx.truth(page) else {
        return Vec::new();
    };
    let others: Vec<Vec<String>> = (page.saturating_sub(3).max(1)..=(page + 3).min(ctx.pages()))
        .filter(|other| *other != page)
        .filter_map(|other| ctx.truth(other))
        .map(|truth| band(&truth).iter().map(|line| masked(line)).collect())
        .collect();
    band(&truth)
        .into_iter()
        .filter(|line| {
            let text = plain_line(line);
            let same = others.iter().filter(|page| page.contains(&masked(line))).count();
            same >= 2 && (text.split_whitespace().count() >= 2 || text.len() >= 8)
        })
        .collect()
}

pub(super) fn copy(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let trials = trials(ctx, 6);
    let mut bad: Vec<String> = Vec::new();
    let mut cited = 0;
    for trial in &trials {
        let page = trial.page - 1;
        let texts = around(ctx, page, page);
        let copied = selection_text(ctx, &texts, (page, trial.first), (page, trial.last));
        let truth = block_words(&trial.block);
        let got: HashSet<String> = prose(&copied).into_iter().collect();
        let lost: Vec<&String> = truth.iter().filter(|word| !got.contains(*word)).collect();
        let missing = lost.len();
        if missing > truth.len() / 20 {
            bad.push(format!(
                "p.{}: {missing} of {} words of the paragraph are missing from the copy ({}); the copy starts {:?}",
                trial.page,
                truth.len(),
                lost.iter()
                    .take(8)
                    .map(|word| word.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                copied.chars().take(60).collect::<String>()
            ));
            continue;
        }
        // Copy with citation: the passage, then a line naming the PDF and the page as printed.
        let label = ctx.opened.labels.printed(trial.page);
        let line = crate::pdf_citation::citation(
            &ctx.opened.info,
            &ctx.path.to_string_lossy(),
            (trial.page, label),
            (trial.page, label),
        );
        let with = crate::pdf_citation::cited(&copied, &line);
        let wants = label.map_or_else(
            || format!("p. {} of the PDF", trial.page),
            |label| format!("p. {label}"),
        );
        if !(with.starts_with(&copied) && with.ends_with(&wants)) {
            bad.push(format!(
                "p.{}: the citation line is {line:?}, not ending {wants:?}",
                trial.page
            ));
        } else {
            cited += 1;
        }
    }
    // A copy over a page break leaves out the running headers and footers.
    let (mut pairs, mut kept_lines) = (0, Vec::new());
    for &page in ctx.sample() {
        if pairs >= 4 || page >= ctx.pages() {
            continue;
        }
        let mut lines = running_lines(ctx, page);
        lines.extend(running_lines(ctx, page + 1));
        lines.retain(|line| plain_line(line).len() >= 8);
        if lines.is_empty() {
            continue;
        }
        pairs += 1;
        let texts = around(ctx, page.saturating_sub(3), page + 3);
        let last = texts[&page].glyphs.len().saturating_sub(1);
        if texts[&(page - 1)].glyphs.is_empty() || texts[&page].glyphs.is_empty() {
            continue;
        }
        let copied = plain_line(&selection_text(ctx, &texts, (page - 1, 0), (page, last)));
        for line in lines {
            if copied.contains(&plain_line(&line)) {
                kept_lines.push(format!("pp.{}-{}: the copy keeps {line:?}", page, page + 1));
            }
        }
    }
    bad.extend(kept_lines);
    let running = if pairs == 0 {
        "no running headers or footers to drop".to_owned()
    } else {
        format!("{pairs} page breaks drop their running lines")
    };
    if trials.is_empty() && pairs == 0 {
        return skip("no paragraph of three lines and no running header on the sampled pages");
    }
    if bad.is_empty() {
        pass(format!(
            "{} paragraph copies whole, {cited} with citation; {running}",
            trials.len()
        ))
    } else {
        fail(bad.iter().take(3).cloned().collect::<Vec<_>>().join(" | "))
    }
}

fn is_hyphen(c: char) -> bool {
    matches!(c, '-' | '\u{2010}' | '\u{ad}')
}

/// A hyphenated line break poppler shows: the word's stem before the hyphen and the next line's first word, both letters
/// and digits only.
struct Broken {
    stem: String,
    tail: String,
}

fn broken_after(first: &str, next: &str) -> Option<Broken> {
    let stem = first.strip_suffix(is_hyphen)?;
    if !stem.ends_with(char::is_alphabetic) || stem.chars().count() < 3 || stem.chars().any(is_hyphen) {
        return None;
    }
    if !next.starts_with(char::is_lowercase) {
        return None;
    }
    let tail: String = next.chars().take_while(|c| c.is_alphanumeric()).collect();
    // A suspended hyphen ("Luft- und Raumfahrt", "pre- and post-war") is a list, not a broken word.
    if matches!(
        tail.as_str(),
        "und" | "and" | "or" | "oder" | "et" | "ou" | "y" | "o" | "e" | "en" | "bzw" | "sowie" | "nor"
    ) {
        return None;
    }
    (tail.chars().count() >= 2).then(|| Broken {
        stem: stem.to_owned(),
        tail,
    })
}

/// The pages (from 1) whose text, by poppler, ends on a hyphen after a letter (a page number line aside): read in chunks
/// of 80 pages, one poppler call each, so a whole book is scanned for its hyphenated page breaks.
fn page_end_hyphens(ctx: &Ctx) -> Vec<usize> {
    let n = ctx.pages();
    let mut found = Vec::new();
    let started = Instant::now();
    for first in (1..n).step_by(80) {
        if started.elapsed() > Duration::from_secs(60) {
            break;
        }
        let Some(pages) = super::truth::read_plain(&ctx.path, first, (first + 79).min(n)) else {
            break;
        };
        for (at, text) in pages.iter().enumerate() {
            let last = text.lines().map(str::trim).rev().find(|line| {
                !line.is_empty()
                    && !(line.len() <= 5
                        && line.chars().all(|c| c.is_ascii_alphanumeric())
                        && line.chars().any(|c| c.is_ascii_digit()))
            });
            let mut back = last.unwrap_or_default().chars().rev();
            if back.next().is_some_and(is_hyphen) && back.next().is_some_and(char::is_alphabetic) {
                found.push(first + at);
            }
        }
    }
    found
}

/// How far from a page's top or bottom edge a running header, footer or page number may sit: a tenth of the page, and
/// no more than 90 points, so a very tall page (a magazine spread of 9000 points) does not call its body an edge.
pub(super) fn edge_band(height: f32) -> f32 {
    (height * 0.1).min(90.)
}

/// A page's body lines in reading order: poppler's lines outside the top and bottom of the page.
fn body_lines(truth: &PageTruth) -> Vec<&super::truth::Line> {
    let edge = edge_band(truth.size.1);
    truth
        .lines()
        .filter(|line| {
            let middle = (line.rect[1] + line.rect[3]) / 2.;
            middle > edge && middle < truth.size.1 - edge && !line.words.is_empty()
        })
        .collect()
}

/// Whether `next` continues `line` down one column: it starts below it with its left edge within 25 points of its own.
/// Poppler puts the lines of two columns in one block when they read as one, and a pair across the gutter is no break.
fn same_column(line: &super::truth::Line, next: &super::truth::Line) -> bool {
    next.rect[1] > line.rect[1] && (next.rect[0] - line.rect[0]).abs() <= 25.
}

pub(super) fn hyphen(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    // Hyphenated line breaks inside a column on the sampled pages: the page's find text must have the word whole.
    let (mut seen, mut whole, mut compound, mut missing) = (0, 0, 0, Vec::new());
    let mut copy_kept = 0;
    for &page in ctx.sample() {
        let Some(truth) = ctx.truth(page) else { continue };
        let index = ctx.index(page - 1);
        let texts = around(ctx, page - 1, page - 1);
        for block in &truth.blocks {
            for pair in block.lines.windows(2) {
                let (Some(last), Some(next)) = (pair[0].words.last(), pair[1].words.first()) else {
                    continue;
                };
                let Some(cut) = broken_after(&last.text, &next.text) else {
                    continue;
                };
                if !same_column(&pair[0], &pair[1]) {
                    continue;
                }
                seen += 1;
                let joined = fold(&format!("{}{}", cut.stem, cut.tail));
                let kept = fold(&format!("{}-{}", cut.stem, cut.tail));
                if index.folded().contains(&joined) && !index.find(page - 1, &joined, MOST).is_empty() {
                    whole += 1;
                } else if index.folded().contains(&kept) {
                    compound += 1;
                } else if missing.len() < 3 {
                    missing.push(format!("p.{page} {:?}+{:?}", cut.stem, cut.tail));
                }
                // What a copy over the break gives (informational: a copy inside a page keeps what is printed).
                if let (Some((from, _)), Some((_, to))) = (
                    glyphs_in(&texts[&(page - 1)].glyphs, last.rect),
                    glyphs_in(&texts[&(page - 1)].glyphs, next.rect),
                ) {
                    let copied = words(&selection_text(ctx, &texts, (page - 1, from), (page - 1, to)));
                    if copied.contains(&fold(&format!("{}{}", cut.stem, cut.tail))) {
                        copy_kept += 1;
                    }
                }
            }
        }
    }
    // Breaks at a page's end: the pages joined for find (`DocText`) and a copy over the break.
    let (mut over, mut over_find, mut over_copy, mut over_bad) = (0, 0, 0, Vec::new());
    let scan_started = Instant::now();
    for page in page_end_hyphens(ctx) {
        if over >= 6 || scan_started.elapsed() > Duration::from_secs(60) {
            break;
        }
        let (Some(now), Some(next)) = (ctx.truth(page), ctx.truth(page + 1)) else {
            continue;
        };
        let (now_lines, next_lines) = (body_lines(&now), body_lines(&next));
        // The lowest body line of the page that ends on a hyphen, and the highest body line of the next page.
        let end = now_lines
            .iter()
            .filter(|line| line.words.last().is_some_and(|word| word.text.ends_with(is_hyphen)))
            .max_by(|a, b| a.rect[3].total_cmp(&b.rect[3]));
        let start = next_lines.iter().min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        let (Some(end), Some(start)) = (end, start) else {
            continue;
        };
        let (Some(last), Some(first)) = (end.words.last(), start.words.first()) else {
            continue;
        };
        let Some(cut) = broken_after(&last.text, &first.text) else {
            continue;
        };
        // The word goes on from the foot of this page to the head of the next (the right column's end to the left
        // column's start in two columns): a magazine layout whose next page starts elsewhere is no break.
        let (foot, head) = (now.size.1 - end.rect[3], start.rect[1]);
        if foot > now.size.1 * 0.3 || head > next.size.1 * 0.3 {
            continue;
        }
        over += 1;
        let joined = fold(&format!("{}{}", cut.stem, cut.tail));
        let doc = doc_of(ctx, &[page, page + 1]);
        if doc.whole().contains(&joined) {
            over_find += 1;
        } else if over_bad.len() < 2 {
            over_bad.push(format!(
                "pp.{page}-{} find has {:?}+{:?} apart",
                page + 1,
                cut.stem,
                cut.tail
            ));
        }
        let texts = around(ctx, page.saturating_sub(3), page + 3);
        if let (Some((from, _)), Some((_, to))) = (
            glyphs_in(&texts[&(page - 1)].glyphs, last.rect),
            glyphs_in(&texts[&page].glyphs, first.rect),
        ) {
            let copied = words(&selection_text(ctx, &texts, (page - 1, from), (page, to)));
            if copied.contains(&joined) {
                over_copy += 1;
            } else if over_bad.len() < 3 {
                over_bad.push(format!(
                    "pp.{page}-{} copy keeps {:?} and {:?} apart",
                    page + 1,
                    cut.stem,
                    cut.tail
                ));
            }
        }
    }
    if seen + over == 0 {
        return skip("no hyphenated line or page break on the sampled pages");
    }
    let detail = format!(
        "line breaks: {whole} of {seen} words whole in find ({compound} real compounds kept, {copy_kept} whole in an in-page copy, which is informational); \
         page breaks: {over_find} of {over} whole in find, {over_copy} of {over} in copy"
    );
    let unjoined = seen - whole - compound;
    if unjoined * 20 > seen || over_find < over || over_copy < over {
        fail(format!(
            "{detail}; {}",
            missing.into_iter().chain(over_bad).collect::<Vec<_>>().join(", ")
        ))
    } else {
        pass(detail)
    }
}

pub(super) fn find(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let (mut asked, mut boxes, mut boxes_ok, mut off) = (0, 0, 0, 0);
    let mut bad: Vec<String> = Vec::new();
    for &page in ctx.sample() {
        let Some(truth) = ctx.truth(page) else { continue };
        let index = ctx.index(page - 1);
        let glyphs = ctx.text(page - 1);
        let mut candidates: Vec<String> = Vec::new();
        for block in &truth.blocks {
            for word in block.words() {
                let plain = fold(&word.text);
                if (5..=12).contains(&plain.chars().count())
                    && plain.chars().all(|c| c.is_alphabetic() && c.is_lowercase())
                    && !candidates.contains(&plain)
                {
                    candidates.push(plain);
                }
            }
        }
        if candidates.is_empty() {
            continue;
        }
        let whole = fold(&truth.plain).split_whitespace().collect::<Vec<_>>().join(" ");
        for at in [candidates.len() / 4, candidates.len() / 2, candidates.len() * 3 / 4] {
            let word = &candidates[at.min(candidates.len() - 1)];
            let Some(query) = query(word) else { continue };
            asked += 1;
            let wanted = whole.matches(&query).count();
            let hits = index.find(page - 1, &query, MOST);
            if hits.len().abs_diff(wanted) > 1usize.max(wanted / 10) {
                off += 1;
                if bad.len() < 4 {
                    bad.push(format!(
                        "p.{page} {word:?}: {} hits, poppler counts {wanted}",
                        hits.len()
                    ));
                }
            }
            for hit in hits.iter().take(3) {
                let Some(glyph) = glyphs.glyphs.get(hit.first) else {
                    continue;
                };
                boxes += 1;
                let middle = centre(glyph.rect);
                let on_word = truth
                    .blocks
                    .iter()
                    .flat_map(|block| block.words())
                    .any(|word| fold(&word.text).contains(&query) && inside(word.rect, middle, 3.));
                if on_word && fold(&hit.found).contains(&query) {
                    boxes_ok += 1;
                } else if bad.len() < 4 {
                    bad.push(format!("p.{page} {word:?}: a hit box is not on the word"));
                }
            }
        }
    }
    if asked == 0 {
        return skip("no word of five letters or more on the sampled pages");
    }
    let detail = format!(
        "{asked} words searched, {} counts agree with poppler's; {boxes_ok} of {boxes} hit boxes sit on the word",
        asked - off
    );
    if off == 0 && boxes_ok * 10 >= boxes * 9 {
        pass(detail)
    } else {
        fail(format!("{detail}; {}", bad.join(" | ")))
    }
}

/// The sentences of poppler's text of one page that are plain prose: 60 to 200 characters, eight words, mostly letters,
/// no quote marks or brackets to confuse the marker.
fn sentences(plain: &str) -> Vec<String> {
    let flat = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.split(". ")
        .map(str::trim)
        .filter(|sentence| (60..=200).contains(&sentence.chars().count()))
        .filter(|sentence| sentence.split_whitespace().count() >= 8)
        // Inline math is not prose: no relations, braces, scripts or operators, and no letter beside a digit ("B1").
        .filter(|sentence| {
            !sentence.contains([
                '"', '\u{201c}', '\u{201d}', '[', ']', '\\', '=', '{', '}', '<', '>', '^', '_', '|', '~', '+', '*',
                '/', '\u{2211}', '\u{222b}', '\u{2208}', '\u{2264}', '\u{2265}', '\u{2200}', '\u{2203}', '\u{2248}',
                '\u{2192}',
            ])
        })
        .filter(|sentence| {
            !sentence
                .split_whitespace()
                .any(|word| word.chars().any(|c| c.is_ascii_digit()) && word.chars().any(char::is_alphabetic))
        })
        .filter(|sentence| {
            let letters = sentence.chars().filter(|c| c.is_alphabetic() || *c == ' ').count();
            letters * 100 >= sentence.chars().count() * 92
        })
        .filter(|sentence| sentence.starts_with(char::is_uppercase))
        .map(str::to_owned)
        .collect()
}

/// A document of the pages in `have` (from 1) with their text, as the reader joins it.
fn doc_of(ctx: &Ctx, have: &[usize]) -> DocText {
    let held: Vec<Option<Arc<PageIndex>>> = (1..=ctx.pages())
        .map(|page| have.contains(&page).then(|| ctx.index(page - 1)))
        .collect();
    DocText::joined(held.iter().map(|index| match index {
        Some(index) => Leaf {
            text: Some(index.folded()),
            lead: index.lead(),
        },
        None => Leaf::default(),
    }))
}

pub(super) fn cite(ctx: &Ctx) -> Outcome {
    if !ctx.poppler {
        return skip("pdftotext is not installed");
    }
    let n = ctx.pages();
    let mut have: Vec<usize> = Vec::new();
    for &page in ctx.sample() {
        have.extend([page.saturating_sub(1).max(1), page, (page + 1).min(n)]);
    }
    have.sort_unstable();
    have.dedup();
    let doc = doc_of(ctx, &have);
    let label = |page: usize| {
        ctx.opened
            .labels
            .printed(page)
            .map_or_else(|| page.to_string(), str::to_owned)
    };
    let (mut tried, mut verified, mut shifted_tried, mut shifted_verified) = (0, 0, 0, 0);
    let mut bad: Vec<String> = Vec::new();
    for &page in ctx.sample() {
        let Some(truth) = ctx.truth(page) else { continue };
        let all = sentences(&truth.plain);
        if all.is_empty() {
            continue;
        }
        let picked = [all.first(), all.get(all.len() / 2), all.last()];
        let mut done: Vec<&String> = Vec::new();
        for sentence in picked.into_iter().flatten() {
            if done.contains(&sentence) {
                continue;
            }
            done.push(sentence);
            // A printed label that is no page's first (a repeated one) cannot name this page.
            if ctx.opened.labels.resolve(&label(page)) != Some(page) {
                continue;
            }
            tried += 1;
            let answer = format!("[p.{}: \"{sentence}\"]", label(page));
            let found = check(&answer, &doc, &ctx.opened.labels);
            match found.first().map(|citation| &citation.state) {
                Some(state) if state.verified().is_some_and(|v| v.file_page() == page) => verified += 1,
                other if bad.len() < 3 => {
                    let start: String = sentence.chars().take(40).collect();
                    bad.push(format!("p.{page} {start:?}: {other:?}"));
                }
                _ => {}
            }
            // The same words cited a page away never verify (unless that page really has them too).
            for other in [page + 1, page.saturating_sub(1)] {
                if other < 1 || other > n || other == page || ctx.opened.labels.resolve(&label(other)) != Some(other) {
                    continue;
                }
                // Near the same words on that page too (a repeated line, a templated sentence): a near match is right.
                let on_other = ctx
                    .truth(other)
                    .is_some_and(|t| gram_agreement(&words(sentence), &words(&t.plain), 3) >= 0.6);
                if on_other {
                    continue;
                }
                shifted_tried += 1;
                let answer = format!("[p.{}: \"{sentence}\"]", label(other));
                let found = check(&answer, &doc, &ctx.opened.labels);
                if found
                    .first()
                    .is_some_and(|citation| citation.state.verified().is_some())
                {
                    shifted_verified += 1;
                    bad.push(format!("p.{page} cited as p.{other} verified"));
                }
            }
        }
    }
    if tried == 0 {
        return skip("no plain prose sentence on the sampled pages");
    }
    let detail = format!(
        "{verified} of {tried} sampled sentences verify on their page; {shifted_verified} of {shifted_tried} cited a page away verify"
    );
    if verified * 10 >= tried * 9 && shifted_verified == 0 {
        pass(detail)
    } else {
        fail(format!("{detail}; {}", bad.join(" | ")))
    }
}

/// The folded text of pages `pages` (from 0) as a second opening of the PDF reads them: a render thread of its own.
fn read_again(ctx: &Ctx, pages: &[usize]) -> Result<HashMap<usize, Arc<PageIndex>>, String> {
    let bytes = Arc::new(std::fs::read(&ctx.path).map_err(|error| error.to_string())?);
    let (mut engine, _, mut answered) = Engine::open(bytes)?;
    for &page in pages {
        engine.text(page);
    }
    let mut got: HashMap<usize, Arc<PageIndex>> = HashMap::new();
    let end = Instant::now() + Duration::from_secs(180);
    while got.len() < pages.len() {
        match answered.try_recv() {
            Ok(Done::Text(page, text)) => {
                got.insert(page, Arc::new(PageIndex::of(&text.glyphs)));
            }
            Ok(_) => {}
            Err(TryRecvError::Closed) => return Err("the render thread stopped".into()),
            Err(TryRecvError::Empty) => {
                if Instant::now() > end {
                    return Err("the second opening did not read its pages".into());
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }
    Ok(got)
}

pub(super) fn anchors(ctx: &Ctx) -> Outcome {
    let n = ctx.pages();
    let pages: Vec<usize> = ctx.sample().iter().copied().take(6).collect();
    if pages.is_empty() {
        return skip("no page with enough text");
    }
    let mut have: Vec<usize> = pages
        .iter()
        .flat_map(|page| [page.saturating_sub(1).max(1), *page, (*page + 1).min(n)])
        .collect();
    have.sort_unstable();
    have.dedup();
    let doc = doc_of(ctx, &have);
    // Passages: about 70 bytes of folded text at a fifth, a half and four fifths of each page.
    let mut made: Vec<(usize, TextAnchor)> = Vec::new();
    for &page in &pages {
        let text = doc.page(page).to_owned();
        for share in [2, 5, 8] {
            let mut from = text.len() * share / 10;
            while from < text.len() && !(text.is_char_boundary(from) && text[..from].ends_with(' ')) {
                from += 1;
            }
            let mut to = (from + 70).min(text.len());
            while to < text.len() && !(text.is_char_boundary(to) && text[to..].starts_with(' ')) {
                to += 1;
            }
            if to > from + 20 {
                if let Some(anchor) = doc.anchor((page, from), (page, to)) {
                    made.push((page, anchor));
                }
            }
        }
    }
    let saved: Vec<(usize, String)> = made
        .iter()
        .filter_map(|(page, anchor)| Some((*page, serde_json::to_string(anchor).ok()?)))
        .collect();
    if saved.len() != made.len() || saved.is_empty() {
        return fail("an anchor did not serialise");
    }
    let wanted: Vec<usize> = have.iter().map(|page| page - 1).collect();
    let again = match read_again(ctx, &wanted) {
        Ok(again) => again,
        Err(why) => return fail(format!("reopening: {why}")),
    };
    let held: Vec<Option<Arc<PageIndex>>> = (0..n).map(|page| again.get(&page).cloned()).collect();
    let reopened = DocText::joined(held.iter().map(|index| match index {
        Some(index) => Leaf {
            text: Some(index.folded()),
            lead: index.lead(),
        },
        None => Leaf::default(),
    }));
    let mut bad: Vec<String> = Vec::new();
    for (page, json) in &saved {
        let Ok(anchor) = serde_json::from_str::<TextAnchor>(json) else {
            bad.push(format!("p.{page}: the anchor does not read back"));
            continue;
        };
        let Some(found) = locate(&anchor, &reopened) else {
            bad.push(format!("p.{page}: not found again"));
            continue;
        };
        let words = reopened
            .page(found.start.0)
            .get(found.start.1..found.end.1)
            .unwrap_or_default();
        if found.found != Found::Position || words != anchor.quote.exact {
            bad.push(format!("p.{page}: found as {:?}, {words:?}", found.found));
        }
        let glyphs = again
            .get(&(found.start.0 - 1))
            .and_then(|index| index.glyphs_in(found.start.1..found.end.1));
        if glyphs.is_none() {
            bad.push(format!("p.{page}: no glyphs under the passage"));
        }
        // Moved: the position is wrong, the words still find it.
        let mut moved = anchor.clone();
        moved.position.start += 9;
        match locate(&moved, &reopened) {
            Some(at) if reopened.page(at.start.0).get(at.start.1..at.end.1) == Some(anchor.quote.exact.as_str()) => {}
            _ => bad.push(format!("p.{page}: not found by its words after its position moved")),
        }
    }
    if bad.is_empty() {
        pass(format!(
            "{} passages on {} pages found again after reopening, also when moved",
            saved.len(),
            pages.len()
        ))
    } else {
        fail(format!(
            "{} of {}: {}",
            bad.len(),
            saved.len(),
            bad.iter().take(3).cloned().collect::<Vec<_>>().join(" | ")
        ))
    }
}
