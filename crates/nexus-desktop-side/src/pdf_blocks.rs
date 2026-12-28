//! A block groups nearby lines of similar type. Read columns from left to right between
//! full-width blocks. A margin note follows the text beside it. A drag only takes a note
//! or caption at one of its ends, and must reach it to enter it from the gutter.

use crate::pdf::PageGlyph;
use crate::reader::{self, Mark};

/// PROVISIONAL: a main column spans this share of the widest column.
const MAIN_SHARE: f32 = 0.6;
/// PROVISIONAL: shorter groups such as author lines cannot establish columns.
const COLUMN_LINES: usize = 3;
/// PROVISIONAL: tolerate small overlaps at column edges.
const MARGIN_TOL_EM: f32 = 0.5;
/// PROVISIONAL: keep a nearby hanging section number with the body.
const HANGING_EM: f32 = 1.5;
/// PROVISIONAL: allow a drag to miss the ink by this much.
const ENTER_PAD_EM: f32 = 0.3;
/// PROVISIONAL: minimum area inside a larger block to absorb a script or accent.
const CONTAIN: f32 = 0.8;
/// PROVISIONAL: avoid inferring lines from scattered or vertical text.
const MIN_GLYPHS_PER_RUN: f32 = 1.7;
/// PROVISIONAL: bound work on unusually dense pages.
const MAX_GLYPHS: usize = 20_000;
/// PROVISIONAL: bound pairwise containment checks.
const MAX_CONTAIN: usize = 1500;
/// PROVISIONAL: skip captions between the ends of a drag.
const CAPTIONS_ASIDE: bool = true;

/// A column gutter is wider than the gaps within a line.
pub(crate) const RUN_GAP_EM: f32 = 1.2;
pub(crate) const LINE_GAP_EM: f32 = 0.9;
pub(crate) const SAME_SIZE: f32 = 1.35;

type Rect = [f32; 4];

fn union(a: Rect, b: Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
fn overlap(a: Rect, b: Rect) -> f32 {
    a[2].min(b[2]) - a[0].max(b[0])
}
fn vertical(a: Rect, b: Rect) -> f32 {
    a[3].min(b[3]) - a[1].max(b[1])
}
fn area(r: Rect) -> f32 {
    (r[2] - r[0]) * (r[3] - r[1])
}
fn middle(r: Rect) -> f32 {
    (r[1] + r[3]) * 0.5
}
fn aligned(a: Rect, b: Rect) -> bool {
    overlap(a, b) >= 0.5 * (a[2] - a[0]).min(b[2] - b[0])
}
fn similar(a: f32, b: f32) -> bool {
    (1. / SAME_SIZE..=SAME_SIZE).contains(&(b / a))
}
pub(crate) fn joins(a: Rect, em: f32, b: Rect, size: f32) -> bool {
    similar(em, size) && aligned(a, b) && vertical(a, b) >= -LINE_GAP_EM * em
}

pub(crate) struct LineRun {
    pub(crate) rect: Rect,
    pub(crate) em: f32,
    glyphs: Vec<u32>,
}
impl LineRun {
    fn same_line(&self, r: Rect, em: f32) -> bool {
        let tall = (self.rect[3] - self.rect[1]).min(r[3] - r[1]);
        vertical(self.rect, r) >= 0.6 * tall && overlap(self.rect, r) >= -RUN_GAP_EM * self.em.min(em)
    }
    fn extend(&mut self, r: Rect, em: f32) {
        self.rect = union(self.rect, r);
        self.em = self.em.max(em);
    }
}

pub(crate) fn line_runs(glyphs: &[PageGlyph]) -> Vec<LineRun> {
    let mut pieces: Vec<LineRun> = Vec::new();
    for (i, g) in glyphs.iter().enumerate() {
        let [l, t, r, b] = g.rect;
        if g.text.trim().is_empty() || !g.rect.iter().all(|v| v.is_finite()) || r <= l || b <= t {
            continue;
        }
        let em = if g.em.is_finite() && g.em > 0. { g.em } else { b - t };
        match pieces.last_mut() {
            Some(last) if last.same_line(g.rect, em) => {
                last.extend(g.rect, em);
                last.glyphs.push(i as u32);
            }
            _ => pieces.push(LineRun {
                rect: g.rect,
                em,
                glyphs: vec![i as u32],
            }),
        }
    }
    // A page can draw parts of one line out of order.
    let mut runs: Vec<LineRun> = Vec::new();
    for piece in pieces {
        if let Some(run) = runs.iter_mut().find(|r| r.same_line(piece.rect, piece.em)) {
            run.extend(piece.rect, piece.em);
            run.glyphs.extend(piece.glyphs);
        } else {
            runs.push(piece)
        }
    }
    runs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Body,
    Margin,
    Caption,
}
impl Kind {
    pub fn aside(self) -> bool {
        self != Self::Body
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub rect: Rect,
    pub kind: Kind,
    pub start: u32,
    pub end: u32,
    em: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blocks {
    order: Vec<u32>,
    rank: Vec<u32>,
    blocks: Vec<Block>,
    #[cfg(test)]
    columns: usize,
}

struct Group {
    rect: Rect,
    em: f32,
    lines: Vec<usize>,
    kind: Kind,
}
fn top_left(a: Rect, b: Rect) -> std::cmp::Ordering {
    a[1].total_cmp(&b[1]).then_with(|| a[0].total_cmp(&b[0]))
}

fn root(parents: &mut [usize], mut i: usize) -> usize {
    while parents[i] != i {
        parents[i] = parents[parents[i]];
        i = parents[i];
    }
    i
}

fn groups(runs: &[LineRun]) -> Vec<Group> {
    let mut parents: Vec<_> = (0..runs.len()).collect();
    let mut sorted = parents.clone();
    sorted.sort_unstable_by(|&i, &j| top_left(runs[i].rect, runs[j].rect));
    let reach = LINE_GAP_EM * runs.iter().map(|r| r.em).fold(0., f32::max);
    for (pos, &i) in sorted.iter().enumerate() {
        let a = &runs[i];
        for &j in &sorted[pos + 1..] {
            let b = &runs[j];
            if b.rect[1] > a.rect[3] + reach {
                break;
            }
            if joins(a.rect, a.em, b.rect, b.em) || joins(b.rect, b.em, a.rect, a.em) {
                let other = root(&mut parents, j);
                parents[other] = root(&mut parents, i);
            }
        }
    }
    let mut ids = vec![None; runs.len()];
    let mut groups = Vec::new();
    for i in sorted {
        let r = &runs[i];
        let id = *ids[root(&mut parents, i)].get_or_insert_with(|| {
            groups.push(Group {
                rect: r.rect,
                em: r.em,
                lines: Vec::new(),
                kind: Kind::Body,
            });
            groups.len() - 1
        });
        let group = &mut groups[id];
        group.rect = union(group.rect, r.rect);
        group.lines.push(i);
    }
    for group in &mut groups {
        let longest = group.lines.iter().max_by_key(|&&i| runs[i].glyphs.len()).unwrap();
        group.em = runs[*longest].em;
    }
    if groups.len() <= MAX_CONTAIN {
        merge_contained(&mut groups);
    }
    groups
}

fn merge_contained(groups: &mut Vec<Group>) {
    let mut ids: Vec<_> = (0..groups.len()).collect();
    ids.sort_unstable_by(|&i, &j| area(groups[i].rect).total_cmp(&area(groups[j].rect)));
    for (pos, &i) in ids.iter().enumerate() {
        let a = groups[i].rect;
        let mut best = None;
        let mut threshold = CONTAIN * area(a);
        for &j in &ids[pos + 1..] {
            let b = groups[j].rect;
            let common = overlap(a, b).max(0.) * vertical(a, b).max(0.);
            if common >= threshold && area(b) > area(a) {
                best = Some(j);
                threshold = common;
            }
        }
        if let Some(j) = best {
            let lines = std::mem::take(&mut groups[i].lines);
            groups[j].lines.extend(lines);
            groups[j].rect = union(a, groups[j].rect);
        }
    }
    groups.retain(|g| !g.lines.is_empty());
}

fn run_text(run: &LineRun, glyphs: &[PageGlyph]) -> String {
    let mut text = String::new();
    let mut previous = None;
    for &i in &run.glyphs {
        let g = &glyphs[i as usize];
        if previous.is_some_and(|p| reader::parted(p, g)) {
            text.push(' ');
        }
        text.push_str(&g.text);
        previous = Some(g);
    }
    text
}

fn columns(groups: &[Group], em: f32) -> Vec<Rect> {
    let mut candidates: Vec<_> = groups
        .iter()
        .filter(|g| g.kind == Kind::Body && g.lines.len() >= COLUMN_LINES && similar(em, g.em))
        .map(|g| g.rect)
        .collect();
    candidates.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut cols: Vec<Rect> = Vec::new();
    for r in candidates {
        if let Some(col) = cols.iter_mut().find(|c| aligned(**c, r)) {
            *col = union(*col, r);
        } else {
            cols.push(r);
        }
    }
    let widest = cols.iter().map(|c| c[2] - c[0]).fold(0., f32::max);
    cols.retain(|c| c[2] - c[0] >= MAIN_SHARE * widest);
    cols
}

fn classify(groups: &mut [Group], cols: &[Rect], em: f32) {
    if cols.is_empty() {
        return;
    }
    // A narrow equation symbol can fit entirely inside the overlap tolerance.
    let outside = |r: Rect| {
        cols.iter()
            .all(|&c| overlap(r, c) <= MARGIN_TOL_EM * em && !(c[0]..=c[2]).contains(&((r[0] + r[2]) * 0.5)))
    };
    for i in 0..groups.len() {
        let g = &groups[i];
        if g.kind != Kind::Body || !outside(g.rect) {
            continue;
        }
        let hanging = g.lines.len() == 1
            && groups.iter().any(|h| {
                (0. ..=HANGING_EM * em).contains(&(h.rect[0] - g.rect[2]))
                    && (h.rect[1]..=h.rect[3]).contains(&middle(g.rect))
                    && !outside(h.rect)
            });
        if !hanging {
            groups[i].kind = Kind::Margin;
        }
    }
}

fn column(r: Rect, cols: &[Rect]) -> usize {
    let mut best = 0;
    let mut most = 0.;
    let mut nearest = f32::INFINITY;
    for (i, &c) in cols.iter().enumerate() {
        let width = overlap(r, c);
        let distance = (r[0] + r[2] - c[0] - c[2]).abs();
        if width > most || (most == 0. && distance < nearest) {
            best = i;
            most = width.max(0.);
            nearest = distance;
        }
    }
    best
}

/// A full-width item ends a band. Read each band one column at a time.
fn read_order(groups: &[Group], cols: &[Rect], em: f32) -> Vec<usize> {
    let rect = |i: usize| groups[i].rect;
    let (mut items, mut margins): (Vec<_>, Vec<_>) = (0..groups.len()).partition(|&i| groups[i].kind != Kind::Margin);
    items.sort_by(|&a, &b| top_left(rect(a), rect(b)));
    if cols.len() >= 2 {
        let wide: Vec<_> = items
            .iter()
            .copied()
            .filter(|&i| {
                cols.iter()
                    .filter(|&&c| overlap(rect(i), c) > MARGIN_TOL_EM * em)
                    .nth(1)
                    .is_some()
            })
            .collect();
        items.sort_by_cached_key(|&i| {
            if let Some(k) = wide.iter().position(|&j| i == j) {
                return (k, cols.len());
            }
            let band = wide.iter().filter(|&&j| middle(rect(j)) < middle(rect(i))).count();
            (band, column(rect(i), cols))
        });
    }
    if margins.is_empty() {
        return items;
    }
    margins.sort_by(|&a, &b| top_left(rect(a), rect(b)));
    let mut order = Vec::with_capacity(groups.len());
    let mut after = vec![Vec::new(); items.len()];
    for i in margins {
        let r = rect(i);
        let mut beside = None;
        let mut above = None;
        let (mut best, mut gap, mut bottom) = (0., f32::INFINITY, f32::NEG_INFINITY);
        for (k, &j) in items.iter().enumerate() {
            let b = rect(j);
            let height = vertical(r, b);
            let distance = (-overlap(r, b)).max(0.);
            if height > best || (height > 0. && height == best && distance < gap) {
                beside = Some(k);
                best = height;
                gap = distance;
            }
            if b[3] <= r[1] && b[3] > bottom {
                above = Some(k);
                bottom = b[3];
            }
        }
        if let Some(k) = beside.or(above) {
            after[k].push(i)
        } else {
            order.push(i)
        }
    }
    for (i, notes) in items.into_iter().zip(after) {
        order.push(i);
        order.extend(notes);
    }
    order
}

impl Blocks {
    pub fn of(glyphs: &[PageGlyph]) -> Self {
        let n = glyphs.len();
        if n == 0 || n > MAX_GLYPHS {
            return Self::default();
        }
        let runs = line_runs(glyphs);
        let mut sizes = Vec::with_capacity(n);
        for r in &runs {
            for &i in &r.glyphs {
                let size = glyphs[i as usize].em;
                sizes.push(if size.is_finite() && size > 0. { size } else { r.em });
            }
        }
        let ink = sizes.len();
        if runs.is_empty() || (ink as f32) < MIN_GLYPHS_PER_RUN * runs.len() as f32 {
            return Self::default();
        }
        let em = *sizes.select_nth_unstable_by(ink / 2, f32::total_cmp).1;
        let mut groups = groups(&runs);
        if CAPTIONS_ASIDE {
            for group in &mut groups {
                let first = group
                    .lines
                    .iter()
                    .map(|&i| &runs[i])
                    .min_by(|a, b| top_left(a.rect, b.rect))
                    .unwrap();
                if reader::captions(&run_text(first, glyphs)) {
                    group.kind = Kind::Caption;
                }
            }
        }
        let cols = columns(&groups, em);
        classify(&mut groups, &cols, em);
        let ids = read_order(&groups, &cols, em);
        let mut blocks = Vec::with_capacity(ids.len());
        let mut owner = vec![usize::MAX; n];
        for (k, i) in ids.into_iter().enumerate() {
            let g = &groups[i];
            for &line in &g.lines {
                for &j in &runs[line].glyphs {
                    owner[j as usize] = k;
                }
            }
            blocks.push(Block {
                rect: g.rect,
                em: g.em,
                kind: g.kind,
                start: 0,
                end: 0,
            });
        }
        // Give spaces to the preceding ink, then scatter in draw order within each block.
        let mut previous = *owner.iter().find(|&&k| k != usize::MAX).unwrap();
        for k in &mut owner {
            if *k == usize::MAX {
                *k = previous;
            }
            previous = *k;
            blocks[*k].end += 1;
        }
        let mut offset = 0;
        for b in &mut blocks {
            let count = b.end;
            b.start = offset;
            b.end = offset;
            offset += count;
        }
        let mut order = vec![0; n];
        let mut rank = vec![0; n];
        for (i, k) in owner.into_iter().enumerate() {
            let b = &mut blocks[k];
            order[b.end as usize] = i as u32;
            rank[i] = b.end;
            b.end += 1;
        }
        Self {
            order,
            rank,
            blocks,
            #[cfg(test)]
            columns: cols.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
    #[cfg(test)]
    pub(crate) fn columns(&self) -> usize {
        self.columns
    }
    pub fn rank(&self, glyph: usize) -> Option<usize> {
        self.rank.get(glyph).map(|&v| v as usize)
    }
    pub fn block_of(&self, glyph: usize) -> Option<usize> {
        let pos = *self.rank.get(glyph)?;
        Some(self.blocks.partition_point(|b| b.end <= pos))
    }
    pub fn glyphs_of(&self, block: usize) -> impl Iterator<Item = usize> + '_ {
        let b = self.blocks[block];
        self.order[b.start as usize..b.end as usize].iter().map(|&i| i as usize)
    }

    /// Inclusive draw-order ranges, emitted in reading order. An absent end continues across pages.
    pub fn runs(&self, from: Option<usize>, to: Option<usize>, count: usize) -> Vec<(usize, usize)> {
        if count == 0 {
            return vec![];
        }
        let end = count - 1;
        let a = from.unwrap_or(0).min(end);
        let b = to.unwrap_or(end).min(end);
        if self.rank.len() != count {
            return vec![(a.min(b), a.max(b))];
        }
        let x = from.and_then(|_| self.rank(a)).unwrap_or(0);
        let y = to.and_then(|_| self.rank(b)).unwrap_or(end);
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for block in &self.blocks {
            let range = block.start as usize..block.end as usize;
            if block.kind.aside() && !(from.is_some() && range.contains(&x) || to.is_some() && range.contains(&y)) {
                continue;
            }
            let lo = range.start.max(x.min(y));
            let hi = range.end.min(x.max(y) + 1);
            if lo >= hi {
                continue;
            }
            for &i in &self.order[lo..hi] {
                let i = i as usize;
                match runs.last_mut() {
                    Some((_, last)) if *last + 1 == i => *last = i,
                    _ => runs.push((i, i)),
                }
            }
        }
        runs
    }

    /// Extend a drag without snapping across a gutter to a nearby aside.
    pub fn focus_at(&self, glyphs: &[PageGlyph], anchor: Option<usize>, x: f32, y: f32) -> Option<usize> {
        let nearest = reader::glyph_at(glyphs, x, y)?;
        let inside = |[l, t, r, b]: Rect, pad: f32| x >= l - pad && x <= r + pad && y >= t - pad && y <= b + pad;
        if self.rank.len() != glyphs.len() || inside(glyphs[nearest].rect, 0.) {
            return Some(nearest);
        }
        let target = self
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| inside(b.rect, ENTER_PAD_EM * b.em))
            .min_by(|(_, a), (_, b)| area(a.rect).total_cmp(&area(b.rect)))
            .map(|(i, _)| i);
        let origin = anchor.and_then(|i| self.block_of(i));
        let allowed = |i: usize| target.map_or_else(|| Some(i) == origin || !self.blocks[i].kind.aside(), |k| k == i);
        if self.block_of(nearest).is_some_and(allowed) {
            return Some(nearest);
        }
        let distance = |i: usize| {
            let [l, t, r, b] = glyphs[i].rect;
            (l - x).max(x - r).max(0.) + 4. * (t - y).max(y - b).max(0.)
        };
        self.blocks
            .iter()
            .enumerate()
            .filter(|(i, _)| allowed(*i))
            .flat_map(|(i, _)| self.glyphs_of(i))
            .min_by(|&a, &b| distance(a).total_cmp(&distance(b)).then(a.cmp(&b)))
            .or(Some(nearest))
    }
}

pub fn ordered<'a>(a: Mark, b: Mark, blocks: impl Fn(usize) -> Option<&'a Blocks>) -> (Mark, Mark) {
    if a.page == b.page
        && let Some(page) = blocks(a.page)
        && let (Some(x), Some(y)) = (page.rank(a.glyph), page.rank(b.glyph))
    {
        return if x <= y { (a, b) } else { (b, a) };
    }
    (a.min(b), a.max(b))
}

pub fn runs_on(from: Mark, to: Mark, page: usize, count: usize, blocks: Option<&Blocks>) -> Vec<(usize, usize)> {
    if !(from.page..=to.page).contains(&page) {
        return vec![];
    }
    match blocks {
        Some(b) => b.runs(
            (page == from.page).then_some(from.glyph),
            (page == to.page).then_some(to.glyph),
            count,
        ),
        None => reader::span_on(from, to, page, count).into_iter().collect(),
    }
}

pub(crate) fn runs_text(glyphs: &[PageGlyph], runs: &[(usize, usize)], dropped: &[(usize, usize)]) -> String {
    runs.iter()
        .map(|&(a, b)| reader::text_without(glyphs, a, b, dropped))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn boxes(glyphs: &[PageGlyph], runs: Vec<(usize, usize)>) -> Vec<Rect> {
    runs.into_iter()
        .flat_map(|(a, b)| reader::line_boxes(glyphs, a, b))
        .collect()
}

#[cfg(test)]
#[path = "pdf_blocks_tests.rs"]
pub(crate) mod tests;
